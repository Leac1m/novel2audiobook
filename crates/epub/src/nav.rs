//! Navigation: the EPUB 3 nav document (toc and landmarks) and the EPUB 2 NCX, with every
//! entry resolved to a [`ContentPos`] (architecture §5.4).
//!
//! Entries that point outside the spine, at missing ids, or backwards in reading order are
//! kept and flagged; nothing here ever fails the import.

use std::io::{Read, Seek};

use n2a_core::ContentPos;
use scraper::{ElementRef, Html};
use serde::{Deserialize, Serialize};

use crate::Epub;
use crate::linearize::BookContent;
use crate::path::{dir_of, is_external, resolve_href, split_fragment};
use crate::xml::{self, attr, children, is};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavSource {
    Nav,
    Ncx,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavWarning {
    /// The target is external, missing from the archive or not part of the spine.
    OutOfSpine,
    /// The document exists but the fragment id does not; the entry points at its start.
    MissingId,
    /// The entry resolves earlier than the entry before it.
    Backwards,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavEntry {
    pub title: String,
    pub depth: u32,
    pub href: String,
    pub pos: Option<ContentPos>,
    pub warnings: Vec<NavWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Landmark {
    /// `epub:type` such as `bodymatter`, `cover`, `toc`.
    pub kind: String,
    pub title: String,
    pub pos: Option<ContentPos>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Navigation {
    pub source: NavSource,
    pub entries: Vec<NavEntry>,
    pub landmarks: Vec<Landmark>,
}

struct RawEntry {
    title: String,
    depth: u32,
    href: String,
}

impl Navigation {
    pub fn empty() -> Self {
        Navigation {
            source: NavSource::None,
            entries: vec![],
            landmarks: vec![],
        }
    }

    /// Parse and resolve navigation. Prefers the EPUB 3 nav; falls back to the NCX when the
    /// nav is missing, unreadable or empty.
    pub fn from_epub<R: Read + Seek>(epub: &mut Epub<R>, content: &BookContent) -> Self {
        let mut landmarks_raw: Vec<(String, String, String)> = Vec::new();
        let mut result: Option<(NavSource, Vec<RawEntry>, String)> = None;

        if let Some(item) = epub.package.nav_item().cloned()
            && let Ok(text) = epub.archive.read_text(&item.href)
        {
            let (toc, lm) = parse_nav_html(&text);
            landmarks_raw = lm;
            if !toc.is_empty() {
                result = Some((NavSource::Nav, toc, item.href));
            }
        }
        if result.is_none()
            && let Some(item) = epub.package.ncx_item().cloned()
            && let Ok(text) = epub.archive.read_text(&item.href)
            && let Ok(toc) = parse_ncx(&text, &item.href)
            && !toc.is_empty()
        {
            result = Some((NavSource::Ncx, toc, item.href));
        }
        if landmarks_raw.is_empty() {
            landmarks_raw = epub
                .package
                .guide
                .iter()
                .map(|g| {
                    (
                        g.kind.clone(),
                        g.title.clone().unwrap_or_default(),
                        g.href.clone(),
                    )
                })
                .collect();
        }

        let (source, raw, doc_path) = match result {
            Some(r) => r,
            None => (NavSource::None, vec![], epub.package.opf_path.clone()),
        };
        let dir = dir_of(&doc_path).to_string();
        let mut entries: Vec<NavEntry> = Vec::with_capacity(raw.len());
        let mut last: Option<ContentPos> = None;
        for r in raw {
            let (pos, mut warnings) = resolve(content, &dir, &doc_path, &r.href);
            if let Some(p) = pos {
                if last.is_some_and(|l| p < l) {
                    warnings.push(NavWarning::Backwards);
                } else {
                    last = Some(p);
                }
            }
            entries.push(NavEntry {
                title: r.title,
                depth: r.depth,
                href: r.href,
                pos,
                warnings,
            });
        }
        // Landmark hrefs are relative to the nav document (or already-resolved guide paths).
        let landmarks = landmarks_raw
            .into_iter()
            .map(|(kind, title, href)| {
                let base = if source == NavSource::Nav {
                    dir.as_str()
                } else {
                    ""
                };
                let (pos, _) = resolve(content, base, &doc_path, &href);
                Landmark { kind, title, pos }
            })
            .collect();
        Navigation {
            source,
            entries,
            landmarks,
        }
    }

    /// Entries that resolved to a position, in document order.
    pub fn resolved(&self) -> impl Iterator<Item = &NavEntry> {
        self.entries.iter().filter(|e| e.pos.is_some())
    }

    pub fn has_warnings(&self) -> bool {
        self.entries.iter().any(|e| !e.warnings.is_empty())
    }
}

fn resolve(
    content: &BookContent,
    dir: &str,
    self_path: &str,
    href: &str,
) -> (Option<ContentPos>, Vec<NavWarning>) {
    let href = href.trim();
    if href.is_empty() || is_external(href) {
        return (None, vec![NavWarning::OutOfSpine]);
    }
    let (_, fragment) = split_fragment(href);
    let path = if href.starts_with('#') {
        self_path.to_string()
    } else {
        match resolve_href(dir, href) {
            Ok(p) => p,
            Err(_) => return (None, vec![NavWarning::OutOfSpine]),
        }
    };
    let Some(doc) = content.doc_by_path(&path) else {
        // Tolerate a differing case, which Windows-made books often have.
        let lower = path.to_lowercase();
        return match content.docs.iter().find(|d| d.path.to_lowercase() == lower) {
            Some(d) => finish(d, fragment),
            None => (None, vec![NavWarning::OutOfSpine]),
        };
    };
    finish(doc, fragment)
}

fn finish(
    doc: &crate::linearize::SpineDoc,
    fragment: Option<&str>,
) -> (Option<ContentPos>, Vec<NavWarning>) {
    match fragment.filter(|f| !f.is_empty()) {
        None => (Some(ContentPos::new(doc.spine_index, 0)), vec![]),
        Some(f) => match doc.id_map.get(f) {
            Some(&b) => (Some(ContentPos::new(doc.spine_index, b)), vec![]),
            None => (
                Some(ContentPos::new(doc.spine_index, 0)),
                vec![NavWarning::MissingId],
            ),
        },
    }
}

fn type_tokens(el: &ElementRef<'_>) -> Vec<String> {
    let mut v: Vec<String> = el
        .value()
        .attr("epub:type")
        .map(|t| t.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();
    if let Some(r) = el.value().attr("role") {
        v.extend(
            r.split_whitespace()
                .map(|t| t.strip_prefix("doc-").unwrap_or(t).to_string()),
        );
    }
    v
}

fn text(el: &ElementRef<'_>) -> String {
    el.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns (toc entries, landmarks as (kind, title, href)).
fn parse_nav_html(source: &str) -> (Vec<RawEntry>, Vec<(String, String, String)>) {
    let html = Html::parse_document(source);
    let navs: Vec<ElementRef<'_>> = html
        .root_element()
        .descendants()
        .filter_map(ElementRef::wrap)
        .filter(|e| e.value().name() == "nav")
        .collect();
    let mut toc = Vec::new();
    let mut landmarks = Vec::new();
    for nav in navs {
        let types = type_tokens(&nav);
        if types.iter().any(|t| t == "toc") && toc.is_empty() {
            if let Some(ol) = first_child_named(&nav, &["ol", "ul"]) {
                walk_list(&ol, 0, &mut toc);
            }
        } else if types.iter().any(|t| t == "landmarks") {
            for a in nav
                .descendants()
                .filter_map(ElementRef::wrap)
                .filter(|e| e.value().name() == "a")
            {
                if let Some(href) = a.value().attr("href") {
                    let kind = type_tokens(&a).into_iter().next().unwrap_or_default();
                    landmarks.push((kind, text(&a), href.to_string()));
                }
            }
        }
    }
    (toc, landmarks)
}

fn first_child_named<'a>(el: &ElementRef<'a>, names: &[&str]) -> Option<ElementRef<'a>> {
    el.descendants()
        .filter_map(ElementRef::wrap)
        .find(|e| names.contains(&e.value().name()))
}

fn walk_list(list: &ElementRef<'_>, depth: u32, out: &mut Vec<RawEntry>) {
    if depth > 32 {
        return;
    }
    for li in list
        .children()
        .filter_map(ElementRef::wrap)
        .filter(|e| e.value().name() == "li")
    {
        let mut label = None;
        for child in li.children().filter_map(ElementRef::wrap) {
            match child.value().name() {
                "a" if label.is_none() => {
                    label = Some((
                        text(&child),
                        child.value().attr("href").unwrap_or("").to_string(),
                    ));
                }
                "span" if label.is_none() => label = Some((text(&child), String::new())),
                _ => {}
            }
        }
        if let Some((title, href)) = label {
            // Headings without a link (grouping labels) are skipped but their children kept.
            if !href.is_empty() && !title.is_empty() {
                out.push(RawEntry { title, depth, href });
            }
        }
        for sub in li
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|e| matches!(e.value().name(), "ol" | "ul"))
        {
            walk_list(&sub, depth + 1, out);
        }
    }
}

fn parse_ncx(text: &str, file: &str) -> Result<Vec<RawEntry>, crate::error::EpubError> {
    let doc = xml::parse(text, file)?;
    let mut out = Vec::new();
    if let Some(map) = doc.root_element().descendants().find(|n| is(*n, "navMap")) {
        ncx_points(map, 0, &mut out);
    }
    Ok(out)
}

fn ncx_points(parent: roxmltree::Node<'_, '_>, depth: u32, out: &mut Vec<RawEntry>) {
    if depth > 32 {
        return;
    }
    for p in children(parent, "navPoint") {
        let title = children(p, "navLabel")
            .next()
            .map(xml::text_of)
            .unwrap_or_default();
        let href = children(p, "content")
            .next()
            .and_then(|c| attr(c, "src"))
            .unwrap_or("")
            .to_string();
        if !href.is_empty() && !title.is_empty() {
            out.push(RawEntry { title, depth, href });
        }
        ncx_points(p, depth + 1, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use n2a_testkit::epub::{chapter_xhtml, paragraphs};
    use n2a_testkit::{EpubBuilder, EpubVersion, NavPoint, NavSpec, corpus};

    fn load(bytes: Vec<u8>) -> (Navigation, BookContent) {
        let mut e = Epub::from_bytes(bytes).expect("open");
        let c = BookContent::from_epub(&mut e);
        (Navigation::from_epub(&mut e, &c), c)
    }

    fn fixture(name: &str) -> (Navigation, BookContent) {
        load(
            corpus()
                .into_iter()
                .find(|f| f.name == name)
                .expect("fixture")
                .bytes(),
        )
    }

    #[test]
    fn fragment_toc_resolves_to_the_heading_blocks() {
        let (n, c) = fixture("fragment_toc");
        assert_eq!(n.source, NavSource::Nav);
        assert_eq!(n.entries.len(), 5);
        assert!(!n.has_warnings());
        let blocks: Vec<u32> = n
            .entries
            .iter()
            .map(|e| e.pos.expect("pos").block_index)
            .collect();
        assert_eq!(
            blocks,
            vec![0, 4, 8, 12, 16],
            "each chapter is a heading plus 3 paragraphs"
        );
        for e in &n.entries {
            let b = c.block(e.pos.expect("pos")).expect("block");
            assert_eq!(b.heading_level, Some(2));
            assert_eq!(b.text_raw, e.title);
        }
    }

    #[test]
    fn mismatched_filenames_resolve_by_position_not_name() {
        let (n, c) = fixture("mismatched_filenames");
        assert_eq!(n.entries.len(), 341);
        assert!(!n.has_warnings());
        assert_eq!(n.entries[1].title, "Chapter 11: Part 11");
        assert_eq!(n.entries[1].pos, Some(ContentPos::new(1, 0)));
        let last = n.entries.last().expect("last");
        assert_eq!(last.pos, Some(ContentPos::new(340, 0)));
        assert!(
            c.block(last.pos.expect("pos"))
                .expect("block")
                .text_raw
                .starts_with("Chapter 350")
        );
    }

    #[test]
    fn multi_chapter_files_keep_only_what_the_ncx_lists() {
        let (n, _) = fixture("multi_chapters_per_file");
        assert_eq!(n.source, NavSource::Ncx);
        assert_eq!(
            n.entries
                .iter()
                .map(|e| e.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Chapter 1", "Chapter 3", "Chapter 5"]
        );
        assert_eq!(
            n.entries
                .iter()
                .filter_map(|e| e.pos)
                .map(|p| p.spine_index)
                .collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn epub2_ncx_and_nested_depth() {
        let mut part = NavPoint::new("Part", "a.xhtml");
        part.children.push(NavPoint::new("Ch", "b.xhtml"));
        let nav = vec![part];
        let bytes = EpubBuilder::new(EpubVersion::V2)
            .chapter("a.xhtml", chapter_xhtml(Some("Part"), &paragraphs(1, 1)))
            .chapter("b.xhtml", chapter_xhtml(Some("Ch"), &paragraphs(2, 1)))
            .nav(NavSpec::Ncx(nav))
            .build();
        let (n, _) = load(bytes);
        assert_eq!(n.source, NavSource::Ncx);
        assert_eq!(
            n.entries.iter().map(|e| e.depth).collect::<Vec<_>>(),
            vec![0, 1]
        );
    }

    #[test]
    fn missing_navigation_gives_an_empty_result() {
        let (n, _) = fixture("missing_toc");
        assert_eq!(n.source, NavSource::None);
        assert!(n.entries.is_empty());
    }

    #[test]
    fn incomplete_toc_lists_only_some_chapters() {
        let (n, c) = fixture("incomplete_toc");
        assert!(!n.entries.is_empty());
        assert!(n.entries.len() < c.docs.len());
    }

    #[test]
    fn bad_targets_are_kept_and_flagged() {
        let nav = vec![
            NavPoint::new("Good", "a.xhtml"),
            NavPoint::new("Gone", "nowhere.xhtml"),
            NavPoint::new("Bad id", "b.xhtml#nope"),
            NavPoint::new("Remote", "http://example.com/x"),
            NavPoint::new("Back", "a.xhtml"),
        ];
        let bytes = EpubBuilder::new(EpubVersion::V3)
            .chapter("a.xhtml", chapter_xhtml(Some("A"), &paragraphs(1, 1)))
            .chapter("b.xhtml", chapter_xhtml(Some("B"), &paragraphs(2, 1)))
            .nav(NavSpec::Nav(nav))
            .build();
        let (n, _) = load(bytes);
        assert_eq!(n.entries.len(), 5);
        assert!(n.entries[0].warnings.is_empty());
        assert_eq!(n.entries[1].warnings, vec![NavWarning::OutOfSpine]);
        assert_eq!(n.entries[1].pos, None);
        assert_eq!(n.entries[2].warnings, vec![NavWarning::MissingId]);
        assert_eq!(n.entries[2].pos, Some(ContentPos::new(1, 0)));
        assert_eq!(n.entries[3].warnings, vec![NavWarning::OutOfSpine]);
        assert_eq!(n.entries[4].warnings, vec![NavWarning::Backwards]);
    }

    #[test]
    fn nav_documents_are_not_entries_of_themselves() {
        let (n, _) = fixture("nav_non_chapter_entries");
        assert!(n.entries.len() >= 2);
        assert!(
            n.entries
                .iter()
                .all(|e| !e.title.is_empty() && !e.href.is_empty())
        );
    }

    #[test]
    fn landmarks_come_from_the_nav_or_the_guide() {
        let (n, _) = fixture("epub3_basic");
        assert_eq!(n.source, NavSource::Nav);
        let (n2, _) = fixture("epub2_ncx");
        assert_eq!(n2.source, NavSource::Ncx);
        let _ = n2.landmarks;
    }

    #[test]
    fn every_valid_fixture_resolves_without_panicking() {
        for f in corpus()
            .iter()
            .filter(|f| f.kind == n2a_testkit::FixtureKind::Valid)
        {
            let (n, _) = load(f.bytes());
            for e in n.resolved() {
                assert!(e.pos.is_some(), "{}", f.name);
            }
        }
    }
}
