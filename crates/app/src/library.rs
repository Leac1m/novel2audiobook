//! The library service: import a book, keep its chapter map, apply user edits and persist
//! after each one. `library.db` is the source of truth; `project.json` is rewritten as a
//! snapshot after every change.

use std::path::Path;

use n2a_core::{
    BookId, ChapterMap, ContentPos, ContentRange, EditError, OverrideField, SectionId, SectionKind,
    SectionWarning, SelectionOp, ValidationError,
};
use n2a_epub::{
    BlockKind, BookContent, Epub, EpubError, LINEARIZER_VERSION, Navigation, detect, fingerprint,
};
use n2a_store::{Book, Store, StoreError};

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("{0}")]
    Store(#[from] StoreError),
    #[error("{0}")]
    Epub(#[from] EpubError),
    #[error("{0}")]
    Edit(#[from] EditError),
    #[error("{0}")]
    Invalid(#[from] ValidationError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, LibraryError>;

/// A user change to the chapter map.
#[derive(Debug, Clone)]
pub enum Edit {
    SetTitle(SectionId, String),
    SetNumber(SectionId, String),
    SetKind(SectionId, SectionKind),
    ClearOverride(SectionId, OverrideField),
    /// Split the section so a new one starts at this block.
    Split(SectionId, ContentPos),
    Merge(SectionId, SectionId),
    MoveBoundary(SectionId, ContentPos),
    Reorder(Vec<SectionId>),
    Select(SelectionOp),
}

#[derive(Debug)]
pub struct ImportOutcome {
    pub book: Book,
    /// True when a book with identical content was already in the library (nothing was copied).
    pub already_present: bool,
}

pub struct OpenedBook {
    pub book: Book,
    pub content: BookContent,
    pub map: ChapterMap,
    /// Plain-language notes, such as boundaries that had to be re-found.
    pub notes: Vec<String>,
}

pub struct Library {
    store: std::sync::Arc<Store>,
}

fn first_text_fingerprint(content: &BookContent, pos: ContentPos) -> String {
    let Some(doc) = content.doc(pos.spine_index) else {
        return String::new();
    };
    doc.blocks
        .iter()
        .skip(pos.block_index as usize)
        .find(|b| b.kind == BlockKind::Text)
        .map(|b| fingerprint(&b.text_raw))
        .unwrap_or_default()
}

impl Library {
    pub fn new(store: Store) -> Self {
        Self {
            store: std::sync::Arc::new(store),
        }
    }

    /// Use a store that other parts of the app (the job engine) also hold.
    pub fn from_shared(store: std::sync::Arc<Store>) -> Self {
        Self { store }
    }

    pub fn shared_store(&self) -> std::sync::Arc<Store> {
        self.store.clone()
    }

    /// Open the library in the default data directory (`N2A_DATA_DIR` overrides it).
    pub fn open_default() -> Result<Self> {
        let dirs = n2a_store::AppDirs::resolve()?;
        Ok(Self::new(Store::open(dirs)?))
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Find a book by its id, or by a unique prefix of it.
    pub fn find_book(&self, text: &str) -> Result<Option<Book>> {
        let mut hits: Vec<Book> = self
            .store
            .list_books()?
            .into_iter()
            .filter(|b| b.id.to_string().starts_with(text))
            .collect();
        if hits.is_empty() {
            // Not an id: accept a title (or part of one) when it names exactly one book.
            let needle = text.to_lowercase();
            hits = self
                .store
                .list_books()?
                .into_iter()
                .filter(|b| b.title.to_lowercase().contains(&needle))
                .collect();
        }
        Ok(if hits.len() == 1 { hits.pop() } else { None })
    }

    /// Import an EPUB: validate and parse it, copy it into the library, detect chapters and
    /// save everything. Importing the same file twice returns the existing book.
    pub fn import_epub(&self, path: &Path) -> Result<ImportOutcome> {
        self.import_epub_with(path, false)
    }

    /// Like `import_epub`; with `allow_duplicate` a book with identical content is imported
    /// again as a separate copy (the user chose "Import as copy").
    pub fn import_epub_with(&self, path: &Path, allow_duplicate: bool) -> Result<ImportOutcome> {
        let (sha, _) = n2a_store::hash_file(path)?;
        if !allow_duplicate
            && let Some(existing) = self.store.find_books_by_sha256(&sha)?.into_iter().next()
        {
            return Ok(ImportOutcome {
                book: existing,
                already_present: true,
            });
        }
        let mut epub = Epub::from_path(path)?;
        let content = BookContent::from_epub(&mut epub);
        let nav = Navigation::from_epub(&mut epub, &content);
        let id = BookId::new();
        let detection = detect(id, &content, &nav)?;
        let m = &epub.package.metadata;
        let filename = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let stem = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into());
        let book = Book {
            id,
            title: m.title.clone().unwrap_or(stem),
            authors: m.authors(),
            language: m.language.clone(),
            metadata: serde_json::json!({
                "publisher": m.publisher,
                "date": m.date,
                "identifiers": m.identifiers,
                "series": m.series.as_ref().map(|s| serde_json::json!({"name": s.name, "index": s.index})),
            }),
            source_sha256: sha,
            source_filename: filename,
            epub_version: epub.package.version.as_str().to_string(),
            cover_ext: None,
            output_root: None,
            tts_profile: None,
            imported_at: n2a_store::now_unix(),
        };
        self.store.insert_book(&book)?;
        let result = (|| -> Result<()> {
            self.store.store_source_epub(id, path)?;
            if let Some(c) = epub.cover() {
                self.store.store_cover(id, c.kind.ext(), &c.bytes)?;
            }
            self.store.save_chapter_map(&detection.map)?;
            self.snapshot(id)?;
            Ok(())
        })();
        if let Err(e) = result {
            // Do not leave a half-imported book behind.
            let _ = self.store.delete_book(id);
            return Err(e);
        }
        Ok(ImportOutcome {
            book: self.store.require_book(id)?,
            already_present: false,
        })
    }

    fn snapshot(&self, id: BookId) -> Result<()> {
        let dir = self.store.dirs().project_dir(id);
        self.store.write_project_snapshot(id, &dir)?;
        Ok(())
    }

    fn load_content(
        &self,
        id: BookId,
    ) -> Result<(BookContent, Epub<std::io::BufReader<std::fs::File>>)> {
        let mut epub = Epub::from_path(&self.store.dirs().source_epub(id))?;
        Ok((BookContent::from_epub(&mut epub), epub))
    }

    /// Open a book for work. Detects chapters if there is no map yet, and re-finds boundaries
    /// when the stored map was made by an older linearizer.
    pub fn open_book(&self, id: BookId) -> Result<OpenedBook> {
        let book = self.store.require_book(id)?;
        let (content, mut epub) = self.load_content(id)?;
        let mut notes = Vec::new();
        let map = match self.store.load_chapter_map(id)? {
            None => {
                let nav = Navigation::from_epub(&mut epub, &content);
                let m = detect(id, &content, &nav)?.map;
                self.store.save_chapter_map(&m)?;
                m
            }
            Some(m) if m.linearizer_version != LINEARIZER_VERSION => {
                let (m, n) = match reresolve(&m, &content) {
                    Some(r) => r,
                    None => {
                        let nav = Navigation::from_epub(&mut epub, &content);
                        let fresh = detect(id, &content, &nav)?.map;
                        (fresh, vec!["The chapter boundaries could not be carried over to the newer reader, so the chapters were detected again. Your earlier edits were not kept.".to_string()])
                    }
                };
                notes.extend(n);
                self.store.save_chapter_map(&m)?;
                self.snapshot(id)?;
                m
            }
            Some(m) => m,
        };
        Ok(OpenedBook {
            book,
            content,
            map,
            notes,
        })
    }

    /// Apply one edit, validate, persist, and return the new map.
    pub fn edit(&self, id: BookId, edit: Edit) -> Result<ChapterMap> {
        let opened = self.open_book(id)?;
        let (map, content) = (opened.map, opened.content);
        let next = match edit {
            Edit::SetTitle(s, t) => map.set_title(s, &t)?,
            Edit::SetNumber(s, t) => map.set_number(s, &t)?,
            Edit::SetKind(s, k) => map.set_kind(s, k)?,
            Edit::ClearOverride(s, f) => map.clear_override(s, f)?,
            Edit::Split(s, pos) => map.split_at(
                s,
                pos,
                SectionId::new(),
                &first_text_fingerprint(&content, pos),
            )?,
            Edit::Merge(a, b) => map.merge(a, b)?,
            Edit::MoveBoundary(s, pos) => {
                map.move_boundary(s, pos, &first_text_fingerprint(&content, pos))?
            }
            Edit::Reorder(ids) => map.reorder(&ids)?,
            Edit::Select(op) => map.apply_selection(&op)?,
        };
        self.store.save_chapter_map(&next)?;
        self.snapshot(id)?;
        Ok(next)
    }

    /// Detect chapters again, discarding every edit and the selection. The caller must have
    /// asked the user to confirm.
    pub fn redetect(&self, id: BookId) -> Result<ChapterMap> {
        let (content, mut epub) = self.load_content(id)?;
        let nav = Navigation::from_epub(&mut epub, &content);
        let map = detect(id, &content, &nav)?.map;
        self.store.save_chapter_map(&map)?;
        self.snapshot(id)?;
        Ok(map)
    }
}

/// Carry a stored map over to newly linearized content by matching each section's start
/// fingerprint. Returns `None` when the result would not be a valid map.
pub fn reresolve(old: &ChapterMap, content: &BookContent) -> Option<(ChapterMap, Vec<String>)> {
    let mut notes = Vec::new();
    let mut next = old.clone();
    let reading: Vec<usize> = {
        let mut v: Vec<usize> = (0..old.sections.len()).collect();
        v.sort_by_key(|&i| old.sections[i].range.start);
        v
    };
    let mut starts: Vec<ContentPos> = Vec::with_capacity(reading.len());
    let mut floor = ContentPos::new(0, 0);
    for &i in &reading {
        let s = &old.sections[i];
        let found = find_start(content, s.range.start, &s.start_fingerprint, floor);
        let pos = match found {
            Some(p) => p,
            None => {
                notes.push(format!(
                    "The start of \"{}\" could not be found again; it was kept at its old place.",
                    s.title()
                ));
                s.range.start
            }
        };
        let pos = if pos < floor { floor } else { pos };
        starts.push(pos);
        floor = ContentPos::new(pos.spine_index, pos.block_index + 1);
    }
    for (k, &i) in reading.iter().enumerate() {
        let stop = starts.get(k + 1).copied().unwrap_or_else(|| content.end());
        let sec = &mut next.sections[i];
        sec.range = ContentRange::new(starts[k], stop);
        sec.warnings
            .retain(|w| *w != SectionWarning::UnresolvedBoundary);
        if notes
            .iter()
            .any(|n| n.contains(&format!("\"{}\"", sec.title())))
        {
            sec.warnings.push(SectionWarning::UnresolvedBoundary);
        }
    }
    next.linearizer_version = LINEARIZER_VERSION;
    next.validate().ok()?;
    Some((next, notes))
}

/// The block whose fingerprint matches, nearest to `old` and not before `floor`.
fn find_start(
    content: &BookContent,
    old: ContentPos,
    fp: &str,
    floor: ContentPos,
) -> Option<ContentPos> {
    if fp.is_empty() {
        return content
            .doc(old.spine_index)
            .map(|_| old)
            .filter(|p| *p >= floor);
    }
    let mut best: Option<(u64, ContentPos)> = None;
    for (pos, b) in content.positions() {
        if pos < floor || b.kind != BlockKind::Text || fingerprint(&b.text_raw) != fp {
            continue;
        }
        let dist = if pos.spine_index == old.spine_index {
            u64::from(pos.block_index.abs_diff(old.block_index))
        } else {
            1_000_000
                + u64::from(pos.spine_index.abs_diff(old.spine_index)) * 10_000
                + u64::from(pos.block_index)
        };
        if best.is_none_or(|(d, _)| dist < d) {
            best = Some((dist, pos));
        }
    }
    best.map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use n2a_epub::{Block, BlockKind};
    use n2a_store::AppDirs;
    use n2a_testkit::corpus;

    fn lib(dir: &Path) -> Library {
        Library::new(Store::open(AppDirs::at(dir.join("data"))).expect("store"))
    }

    fn epub_file(dir: &Path, name: &str) -> std::path::PathBuf {
        let p = dir.join(format!("{name}.epub"));
        std::fs::write(
            &p,
            corpus()
                .into_iter()
                .find(|f| f.name == name)
                .expect("fixture")
                .bytes(),
        )
        .expect("write");
        p
    }

    #[test]
    fn import_stores_the_book_cover_map_and_snapshot() {
        let t = tempfile::tempdir().expect("dir");
        let l = lib(t.path());
        let out = l
            .import_epub(&epub_file(t.path(), "epub3_basic"))
            .expect("import");
        assert!(!out.already_present);
        assert_eq!(out.book.title, "Basic Book");
        assert_eq!(out.book.cover_ext.as_deref(), Some("png"));
        let map = l
            .store()
            .load_chapter_map(out.book.id)
            .expect("load")
            .expect("map");
        assert_eq!(map.sections.len(), 3);
        assert!(
            l.store()
                .dirs()
                .project_dir(out.book.id)
                .join("project.json")
                .exists()
        );
        let again = l
            .import_epub(&epub_file(t.path(), "epub3_basic"))
            .expect("again");
        assert!(again.already_present);
        assert_eq!(again.book.id, out.book.id);
        assert_eq!(l.store().list_books().expect("list").len(), 1);
    }

    #[test]
    fn broken_epubs_leave_nothing_behind() {
        let t = tempfile::tempdir().expect("dir");
        let l = lib(t.path());
        assert!(l.import_epub(&epub_file(t.path(), "not_a_zip")).is_err());
        assert!(
            l.import_epub(&epub_file(t.path(), "path_traversal"))
                .is_err()
        );
        assert!(l.store().list_books().expect("list").is_empty());
    }

    #[test]
    fn edits_survive_a_restart() {
        let t = tempfile::tempdir().expect("dir");
        let id;
        let after;
        {
            let l = lib(t.path());
            id = l
                .import_epub(&epub_file(t.path(), "front_back_matter"))
                .expect("import")
                .book
                .id;
            let ids: Vec<SectionId> = l
                .open_book(id)
                .expect("open")
                .map
                .in_output_order()
                .iter()
                .map(|s| s.id)
                .collect();
            l.edit(id, Edit::SetTitle(ids[4], "The Real Start".into()))
                .expect("title");
            l.edit(id, Edit::SetNumber(ids[4], "Twelve".into()))
                .expect("number");
            l.edit(id, Edit::SetKind(ids[2], SectionKind::Chapter))
                .expect("kind");
            l.edit(id, Edit::Merge(ids[5], ids[6])).expect("merge");
            let m = l
                .edit(
                    id,
                    Edit::Select(SelectionOp::Range {
                        from_order: 3,
                        to_order: 5,
                    }),
                )
                .expect("select");
            let mut order: Vec<SectionId> = m.in_output_order().iter().map(|s| s.id).collect();
            order.swap(0, 1);
            after = l.edit(id, Edit::Reorder(order)).expect("reorder");
            assert!(after.user_modified);
        }
        let l = lib(t.path());
        let reopened = l.open_book(id).expect("reopen").map;
        assert_eq!(reopened, after);
        let s = reopened.in_reading_order()[4].clone();
        assert_eq!(
            (s.title(), s.number().map(|n| n.label.as_str())),
            ("The Real Start", Some("Twelve"))
        );
        assert_eq!(reopened.in_reading_order()[2].kind(), SectionKind::Chapter);
        assert_eq!(reopened.sections.len(), 8, "the merge removed one section");
        assert_eq!(reopened.in_output_order()[0].range.start.spine_index, 1);
    }

    #[test]
    fn split_and_move_boundary_use_real_fingerprints() {
        let t = tempfile::tempdir().expect("dir");
        let l = lib(t.path());
        let id = l
            .import_epub(&epub_file(t.path(), "chapter_spanning_files"))
            .expect("import")
            .book
            .id;
        let map = l.open_book(id).expect("open").map;
        let second = map.in_reading_order()[1].clone();
        let split = l
            .edit(id, Edit::Split(second.id, ContentPos::new(2, 0)))
            .expect("split");
        assert_eq!(split.sections.len(), 4);
        let new = split
            .sections
            .iter()
            .find(|s| s.range.start == ContentPos::new(2, 0))
            .expect("new");
        assert!(!new.start_fingerprint.is_empty());
        assert!(
            l.edit(id, Edit::Split(second.id, ContentPos::new(9, 9)))
                .is_err(),
            "outside the section"
        );
        let moved = l
            .edit(id, Edit::MoveBoundary(new.id, ContentPos::new(3, 0)))
            .expect("move");
        assert_eq!(
            moved
                .sections
                .iter()
                .find(|s| s.id == new.id)
                .map(|s| s.range.start),
            Some(ContentPos::new(3, 0))
        );
        let persisted = l.store().load_chapter_map(id).expect("load").expect("map");
        assert_eq!(persisted, moved);
    }

    #[test]
    fn invalid_edits_change_nothing() {
        let t = tempfile::tempdir().expect("dir");
        let l = lib(t.path());
        let id = l
            .import_epub(&epub_file(t.path(), "epub3_basic"))
            .expect("import")
            .book
            .id;
        let before = l.open_book(id).expect("open").map;
        let first = before.sections[0].id;
        assert!(l.edit(id, Edit::SetTitle(first, "   ".into())).is_err());
        assert!(
            l.edit(id, Edit::SetTitle(SectionId::new(), "x".into()))
                .is_err()
        );
        assert_eq!(
            l.store().load_chapter_map(id).expect("load").expect("map"),
            before
        );
    }

    #[test]
    fn redetect_discards_edits() {
        let t = tempfile::tempdir().expect("dir");
        let l = lib(t.path());
        let id = l
            .import_epub(&epub_file(t.path(), "epub3_basic"))
            .expect("import")
            .book
            .id;
        let first = l.open_book(id).expect("open").map.sections[0].id;
        l.edit(id, Edit::SetTitle(first, "Mine".into()))
            .expect("edit");
        let fresh = l.redetect(id).expect("redetect");
        assert!(!fresh.user_modified);
        assert!(fresh.sections.iter().all(|s| s.overrides.is_empty()));
        assert_eq!(l.open_book(id).expect("open").map, fresh);
    }

    #[test]
    fn an_older_linearizer_version_triggers_re_resolution() {
        let t = tempfile::tempdir().expect("dir");
        let l = lib(t.path());
        let id = l
            .import_epub(&epub_file(t.path(), "fragment_toc"))
            .expect("import")
            .book
            .id;
        let first = l.open_book(id).expect("open").map.sections[0].id;
        l.edit(id, Edit::SetTitle(first, "Edited".into()))
            .expect("edit");
        let mut m = l.store().load_chapter_map(id).expect("load").expect("map");
        m.linearizer_version = 0;
        l.store().save_chapter_map(&m).expect("save");
        let opened = l.open_book(id).expect("open");
        assert_eq!(opened.map.linearizer_version, LINEARIZER_VERSION);
        assert!(opened.notes.is_empty(), "{:?}", opened.notes);
        assert_eq!(
            opened
                .map
                .sections
                .iter()
                .find(|s| s.id == first)
                .map(|s| s.title()),
            Some("Edited")
        );
        assert!(opened.map.user_modified);
    }

    fn shifted(content: &BookContent, spine: u32, extra: usize) -> BookContent {
        let mut c = content.clone();
        let doc = c
            .docs
            .iter_mut()
            .find(|d| d.spine_index == spine)
            .expect("doc");
        for _ in 0..extra {
            doc.blocks.insert(
                0,
                Block {
                    kind: BlockKind::Text,
                    tag: "p".into(),
                    heading_level: None,
                    classes: vec![],
                    epub_type: vec![],
                    text_raw: "inserted".into(),
                    ids: vec![],
                },
            );
        }
        c
    }

    #[test]
    fn re_resolution_follows_moved_blocks_and_flags_lost_ones() {
        let t = tempfile::tempdir().expect("dir");
        let l = lib(t.path());
        let id = l
            .import_epub(&epub_file(t.path(), "fragment_toc"))
            .expect("import")
            .book
            .id;
        let opened = l.open_book(id).expect("open");
        // Two extra blocks appear at the top of the only document: every start moves by two.
        let (m, notes) = reresolve(&opened.map, &shifted(&opened.content, 0, 2)).expect("valid");
        assert!(notes.is_empty(), "{notes:?}");
        let starts: Vec<u32> = m
            .in_reading_order()
            .iter()
            .map(|s| s.range.start.block_index)
            .collect();
        assert_eq!(starts, vec![2, 6, 10, 14, 18]);
        // A section whose start text vanished is kept in place and flagged.
        let mut broken = opened.map.clone();
        broken.sections[2].start_fingerprint = fingerprint("text that is nowhere in the book");
        let (m2, notes2) = reresolve(&broken, &opened.content).expect("valid");
        assert_eq!(notes2.len(), 1);
        assert!(
            m2.sections[2]
                .warnings
                .contains(&SectionWarning::UnresolvedBoundary)
        );
        assert_eq!(m2.sections[2].range.start, broken.sections[2].range.start);
    }
}
