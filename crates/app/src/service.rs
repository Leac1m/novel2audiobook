//! The use-case facade: what the desktop commands and the CLI call. Every method returns DTOs
//! and `AppErrorDto`, never crate-internal types.

use std::sync::Arc;

use n2a_core::{ContentPos, ContentRange, ErrorCode};
use n2a_epub::{PrepareOptions, prepare_text};
use n2a_store::Store;

use crate::dto::*;
use crate::events::{AppEvent, EventSink};
use crate::library::{Edit, Library};

pub struct AppService {
    library: Library,
    sink: Arc<dyn EventSink>,
    engine: n2a_jobs::Engine,
    tasks: crate::api::Tasks,
}

type Res<T> = Result<T, AppErrorDto>;

pub(crate) fn store_err(e: n2a_store::StoreError) -> AppErrorDto {
    AppErrorDto::from(crate::library::LibraryError::from(e))
}

fn pos(p: &PosDto) -> ContentPos {
    ContentPos::new(p.spine_index, p.block_index)
}

impl AppService {
    pub fn new(store: Store, sink: Arc<dyn EventSink>) -> Self {
        Self::with_library(Library::new(store), sink)
    }

    pub fn open_default(sink: Arc<dyn EventSink>) -> Res<Self> {
        Ok(Self::with_library(
            Library::open_default().map_err(AppErrorDto::from)?,
            sink,
        ))
    }

    /// Starts the job engine, which first recovers jobs an earlier run left behind.
    fn with_library(library: Library, sink: Arc<dyn EventSink>) -> Self {
        let store = library.shared_store();
        let engine =
            crate::convert::start_engine(store, Arc::new(crate::api::JobEvents(sink.clone())));
        Self {
            library,
            sink,
            engine,
            tasks: crate::api::Tasks::default(),
        }
    }

    pub(crate) fn engine(&self) -> &n2a_jobs::Engine {
        &self.engine
    }

    pub(crate) fn tasks(&self) -> &crate::api::Tasks {
        &self.tasks
    }

    pub(crate) fn event_sink(&self) -> &Arc<dyn EventSink> {
        &self.sink
    }

    pub(crate) fn store_ref(&self) -> &Store {
        self.library.store()
    }

    /// Stop the worker (used on quit); a running chapter is abandoned, not half-written.
    pub fn shutdown(&self) {
        self.engine.shutdown();
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    fn store(&self) -> &Store {
        self.library.store()
    }

    fn book_dto(&self, b: &n2a_store::Book) -> BookDto {
        let cover = b.cover_ext.as_deref().map(|e| {
            self.library
                .store()
                .dirs()
                .cover(b.id, e)
                .to_string_lossy()
                .into_owned()
        });
        BookDto::from_book(b, cover)
    }

    pub fn list_books(&self) -> Res<Vec<BookDto>> {
        let books = self
            .library
            .store()
            .list_books()
            .map_err(|e| AppErrorDto::from(crate::library::LibraryError::from(e)))?;
        Ok(books.iter().map(|b| self.book_dto(b)).collect())
    }

    pub fn get_book(&self, id: &str) -> Res<BookDto> {
        let id = parse_book(id)?;
        let b = self
            .library
            .store()
            .require_book(id)
            .map_err(|e| AppErrorDto::from(crate::library::LibraryError::from(e)))?;
        Ok(self.book_dto(&b))
    }

    pub fn import_epub(
        &self,
        path: &std::path::Path,
        allow_duplicate: bool,
    ) -> Res<ImportResultDto> {
        let out = self
            .library
            .import_epub_with(path, allow_duplicate)
            .map_err(AppErrorDto::from)?;
        if !out.already_present {
            self.sink.emit(AppEvent::LibraryChanged);
        }
        Ok(ImportResultDto {
            book: self.book_dto(&out.book),
            already_present: out.already_present,
        })
    }

    /// The folder audiobooks are saved under by default, if the user has chosen one.
    pub fn output_root(&self) -> Res<Option<String>> {
        let v: Option<String> = self
            .store()
            .get_setting(n2a_store::setting_keys::OUTPUT_ROOT)
            .map_err(store_err)?;
        Ok(v)
    }

    pub fn set_output_root(&self, path: Option<&str>) -> Res<()> {
        match path {
            Some(p) => self
                .store()
                .set_setting(n2a_store::setting_keys::OUTPUT_ROOT, &p.to_string())
                .map_err(store_err)?,
            None => {
                self.store()
                    .delete_setting(n2a_store::setting_keys::OUTPUT_ROOT)
                    .map_err(store_err)?;
            }
        }
        Ok(())
    }

    /// A per-book folder that overrides the default (`None` goes back to the default).
    pub fn set_book_output_root(&self, id: &str, path: Option<&str>) -> Res<BookDto> {
        let id = parse_book(id)?;
        self.store()
            .set_book_output_root(id, path.map(std::path::Path::new))
            .map_err(store_err)?;
        self.sink.emit(AppEvent::LibraryChanged);
        self.get_book(&id.to_string())
    }

    pub fn data_dir(&self) -> String {
        self.store().dirs().data().to_string_lossy().into_owned()
    }

    pub fn remove_book(&self, id: &str) -> Res<()> {
        let id = parse_book(id)?;
        self.library
            .store()
            .delete_book(id)
            .map_err(|e| AppErrorDto::from(crate::library::LibraryError::from(e)).with_book(id))?;
        self.sink.emit(AppEvent::LibraryChanged);
        Ok(())
    }

    pub fn get_chapter_map(&self, book_id: &str) -> Res<ChapterMapDto> {
        let id = parse_book(book_id)?;
        let o = self
            .library
            .open_book(id)
            .map_err(|e| AppErrorDto::from(e).with_book(id))?;
        let mut dto = chapter_map_dto(&o.map, o.notes);
        for s in &mut dto.sections {
            if let Ok(sid) = parse_section(&s.id) {
                s.chars = crate::convert::section_chars(&o.content, &o.map, sid, false) as u32;
            }
        }
        Ok(dto)
    }

    pub fn edit_chapter_map(&self, book_id: &str, edit: ChapterEditDto) -> Res<ChapterMapDto> {
        let id = parse_book(book_id)?;
        let e = match edit {
            ChapterEditDto::SetTitle { section_id, title } => {
                Edit::SetTitle(parse_section(&section_id)?, title)
            }
            ChapterEditDto::SetNumber { section_id, number } => {
                Edit::SetNumber(parse_section(&section_id)?, number)
            }
            ChapterEditDto::SetKind { section_id, kind } => {
                Edit::SetKind(parse_section(&section_id)?, kind.into())
            }
            ChapterEditDto::ClearOverride { section_id, field } => {
                Edit::ClearOverride(parse_section(&section_id)?, field.into())
            }
            ChapterEditDto::Split { section_id, at } => {
                Edit::Split(parse_section(&section_id)?, pos(&at))
            }
            ChapterEditDto::Merge { first, second } => {
                Edit::Merge(parse_section(&first)?, parse_section(&second)?)
            }
            ChapterEditDto::MoveBoundary { section_id, to } => {
                Edit::MoveBoundary(parse_section(&section_id)?, pos(&to))
            }
            ChapterEditDto::Reorder { section_ids } => Edit::Reorder(
                section_ids
                    .iter()
                    .map(|s| parse_section(s))
                    .collect::<Res<_>>()?,
            ),
        };
        let map = self
            .library
            .edit(id, e)
            .map_err(|e| AppErrorDto::from(e).with_book(id))?;
        self.sink.emit(AppEvent::ChaptersChanged {
            book_id: id.to_string(),
        });
        let _ = map;
        self.get_chapter_map(book_id)
    }

    pub fn apply_selection(&self, book_id: &str, op: SelectionOpDto) -> Res<ChapterMapDto> {
        let id = parse_book(book_id)?;
        let map = self
            .library
            .edit(id, Edit::Select(op.to_op()?))
            .map_err(|e| AppErrorDto::from(e).with_book(id))?;
        self.sink.emit(AppEvent::ChaptersChanged {
            book_id: id.to_string(),
        });
        let _ = map;
        self.get_chapter_map(book_id)
    }

    /// Discards the user's edits and selection; the UI must have asked for confirmation.
    pub fn redetect_chapters(&self, book_id: &str) -> Res<ChapterMapDto> {
        let id = parse_book(book_id)?;
        let map = self
            .library
            .redetect(id)
            .map_err(|e| AppErrorDto::from(e).with_book(id))?;
        self.sink.emit(AppEvent::ChaptersChanged {
            book_id: id.to_string(),
        });
        let _ = map;
        self.get_chapter_map(book_id)
    }

    /// The text a section will be read as: the same code path the TTS engine uses.
    pub fn preview_section(
        &self,
        book_id: &str,
        section_id: &str,
        announce_title: bool,
    ) -> Res<PreparedTextDto> {
        let id = parse_book(book_id)?;
        let sid = parse_section(section_id)?;
        let o = self
            .library
            .open_book(id)
            .map_err(|e| AppErrorDto::from(e).with_book(id))?;
        let s = o.map.section(sid).ok_or_else(|| {
            let mut e = AppErrorDto::new(
                ErrorCode::SectionNotFound,
                "That section no longer exists.",
                None,
            )
            .with_book(id);
            e.section_id = Some(section_id.to_string());
            e
        })?;
        let t = prepare_text(
            &o.content,
            ContentRange::new(s.range.start, s.range.end),
            s.title(),
            PrepareOptions { announce_title },
        );
        Ok(PreparedTextDto::from(&t))
    }

    /// The preview with the source position of every paragraph.
    pub fn preview_with_anchors(
        &self,
        book_id: &str,
        section_id: &str,
        announce_title: bool,
    ) -> Res<SectionPreviewDto> {
        let text = self.preview_section(book_id, section_id, announce_title)?;
        let id = parse_book(book_id)?;
        let sid = parse_section(section_id)?;
        let o = self
            .library
            .open_book(id)
            .map_err(|e| AppErrorDto::from(e).with_book(id))?;
        let s = o.map.section(sid).ok_or_else(|| {
            AppErrorDto::new(
                ErrorCode::SectionNotFound,
                "That section no longer exists.",
                None,
            )
        })?;
        // Paragraphs are the section's non-empty text blocks, minus any leading heading
        // that repeated the title, so align from the end.
        let blocks: Vec<(ContentPos, String)> = o
            .content
            .blocks_in(ContentRange::new(s.range.start, s.range.end))
            .filter(|(_, b)| b.kind == n2a_epub::BlockKind::Text)
            .map(|(p, b)| (p, n2a_epub::clean_text(&b.text_raw)))
            .filter(|(_, t)| !t.is_empty())
            .collect();
        let n_par = text
            .items
            .iter()
            .filter(|i| matches!(i, TextItemDto::Paragraph(_)))
            .count();
        let tail = &blocks[blocks.len().saturating_sub(n_par)..];
        let mut it = tail.iter();
        let anchors = text
            .items
            .iter()
            .map(|i| match i {
                TextItemDto::Paragraph(t) => it.next().and_then(|(p, bt)| {
                    (bt == t).then_some(PosDto {
                        spine_index: p.spine_index,
                        block_index: p.block_index,
                    })
                }),
                _ => None,
            })
            .collect();
        let previous = o
            .map
            .in_reading_order()
            .into_iter()
            .take_while(|x| x.id != sid)
            .last()
            .map(|x| x.id.to_string());
        Ok(SectionPreviewDto {
            text,
            anchors,
            previous_section_id: previous,
            title: s.title().to_string(),
        })
    }

    /// Placeholder for areas that arrive in later tasks.
    pub fn not_implemented<T>(&self, what: &str) -> Res<T> {
        Err(AppErrorDto::not_implemented(what))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingSink;
    use n2a_store::AppDirs;
    use n2a_testkit::corpus;

    fn svc() -> (tempfile::TempDir, AppService, Arc<RecordingSink>) {
        let t = tempfile::tempdir().expect("dir");
        let sink = Arc::new(RecordingSink::default());
        let s = AppService::new(
            Store::open(AppDirs::at(t.path().join("data"))).expect("store"),
            sink.clone(),
        );
        (t, s, sink)
    }

    fn file(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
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
    fn list_import_and_chapter_commands_round_trip() {
        let (t, s, sink) = svc();
        assert!(s.list_books().expect("list").is_empty());
        let r = s
            .import_epub(&file(t.path(), "front_back_matter"), false)
            .expect("import");
        assert!(!r.already_present);
        assert_eq!(s.list_books().expect("list").len(), 1);
        let map = s.get_chapter_map(&r.book.id).expect("map");
        assert_eq!(map.sections.len(), 9);
        let ch1 = map
            .sections
            .iter()
            .find(|x| x.title == "Chapter 1")
            .expect("ch1")
            .id
            .clone();
        let m = s
            .edit_chapter_map(
                &r.book.id,
                ChapterEditDto::SetTitle {
                    section_id: ch1.clone(),
                    title: "Start".into(),
                },
            )
            .expect("edit");
        assert!(m.user_modified && m.sections.iter().any(|x| x.title == "Start" && x.edited));
        let m = s
            .apply_selection(&r.book.id, SelectionOpDto::None)
            .expect("select");
        assert_eq!(m.selection_summary, "No sections selected");
        let text = s.preview_section(&r.book.id, &ch1, true).expect("preview");
        assert!(matches!(text.items.first(), Some(TextItemDto::Title(t)) if t == "Start"));
        let events = sink.0.lock().expect("lock").clone();
        assert_eq!(events[0], AppEvent::LibraryChanged);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AppEvent::ChaptersChanged { .. }))
        );
        s.remove_book(&r.book.id).expect("remove");
        assert!(s.list_books().expect("list").is_empty());
    }

    #[test]
    fn previews_carry_a_source_position_for_every_paragraph() {
        let (t, s, _) = svc();
        let r = s
            .import_epub(&file(t.path(), "epub3_basic"), false)
            .expect("import");
        let m = s.get_chapter_map(&r.book.id).expect("map");
        let p = s
            .preview_with_anchors(&r.book.id, &m.sections[1].id, true)
            .expect("preview");
        assert_eq!(p.anchors.len(), p.text.items.len());
        assert_eq!(
            p.previous_section_id.as_deref(),
            Some(m.sections[0].id.as_str())
        );
        for (item, a) in p.text.items.iter().zip(&p.anchors) {
            assert_eq!(matches!(item, TextItemDto::Paragraph(_)), a.is_some());
        }
        // Splitting at a paragraph's anchor makes a new section that starts there.
        let at = p.anchors.iter().flatten().nth(1).expect("anchor").clone();
        let m2 = s
            .edit_chapter_map(
                &r.book.id,
                ChapterEditDto::Split {
                    section_id: m.sections[1].id.clone(),
                    at,
                },
            )
            .expect("split");
        assert_eq!(m2.sections.len(), m.sections.len() + 1);
    }

    #[test]
    fn errors_carry_stable_codes_and_friendly_messages() {
        let (t, s, _) = svc();
        let e = s
            .import_epub(&file(t.path(), "not_a_zip"), false)
            .expect_err("must fail");
        assert_eq!(e.code, "EPUB_INVALID_ARCHIVE");
        assert!(e.message.contains("not a valid EPUB"));
        assert!(e.detail.is_some());
        let e = s
            .import_epub(&file(t.path(), "path_traversal"), false)
            .expect_err("must fail");
        assert_eq!(e.code, "EPUB_UNSAFE_PATH");
        assert_eq!(
            s.get_book("not-an-id").expect_err("bad id").code,
            "BOOK_NOT_FOUND"
        );
        assert_eq!(
            s.get_chapter_map(&n2a_core::BookId::new().to_string())
                .expect_err("missing")
                .code,
            "BOOK_NOT_FOUND"
        );
        assert_eq!(
            s.not_implemented::<()>("Voices").expect_err("stub").code,
            "NOT_IMPLEMENTED"
        );
    }

    #[test]
    fn bad_edits_report_codes_and_leave_the_map_alone() {
        let (t, s, _) = svc();
        let r = s
            .import_epub(&file(t.path(), "epub3_basic"), false)
            .expect("import");
        let map = s.get_chapter_map(&r.book.id).expect("map");
        let id = map.sections[0].id.clone();
        let e = s
            .edit_chapter_map(
                &r.book.id,
                ChapterEditDto::SetTitle {
                    section_id: id,
                    title: " ".into(),
                },
            )
            .expect_err("empty");
        assert_eq!(e.code, "CHAPTER_EDIT_INVALID");
        assert_eq!(e.book_id.as_deref(), Some(r.book.id.as_str()));
        assert_eq!(s.get_chapter_map(&r.book.id).expect("map"), map);
        let e = s
            .preview_section(&r.book.id, &n2a_core::SectionId::new().to_string(), true)
            .expect_err("missing section");
        assert_eq!(e.code, "SECTION_NOT_FOUND");
    }
}

#[cfg(test)]
mod library_tests {
    use super::*;
    use crate::events::NullSink;
    use n2a_store::AppDirs;
    use n2a_testkit::corpus;

    #[test]
    fn duplicate_import_can_be_a_copy_and_output_roots_persist() {
        let t = tempfile::tempdir().expect("dir");
        let s = AppService::new(
            Store::open(AppDirs::at(t.path().join("data"))).expect("store"),
            Arc::new(NullSink),
        );
        let p = t.path().join("a.epub");
        std::fs::write(
            &p,
            corpus()
                .into_iter()
                .find(|f| f.name == "epub3_basic")
                .expect("fixture")
                .bytes(),
        )
        .expect("write");
        let first = s.import_epub(&p, false).expect("import");
        let again = s.import_epub(&p, false).expect("again");
        assert!(again.already_present && again.book.id == first.book.id);
        let copy = s.import_epub(&p, true).expect("copy");
        assert!(!copy.already_present && copy.book.id != first.book.id);
        assert_eq!(s.list_books().expect("list").len(), 2);

        assert_eq!(s.output_root().expect("get"), None);
        s.set_output_root(Some("/books/out")).expect("set");
        assert_eq!(s.output_root().expect("get").as_deref(), Some("/books/out"));
        let b = s
            .set_book_output_root(&first.book.id, Some("/elsewhere"))
            .expect("book root");
        assert_eq!(b.output_root.as_deref(), Some("/elsewhere"));
        assert_eq!(
            s.set_book_output_root(&first.book.id, None)
                .expect("clear")
                .output_root,
            None
        );
        s.set_output_root(None).expect("clear");
        assert_eq!(s.output_root().expect("get"), None);
    }
}
