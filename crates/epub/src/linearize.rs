//! The linearizer: turns each spine document into an ordered list of paragraph-level
//! **blocks** and an id → block map (architecture §5.3, ADR-004).
//!
//! Every boundary in the app is a [`ContentPos`] into this structure, so the rules here are
//! versioned: bump [`LINEARIZER_VERSION`] whenever block output changes.

use std::collections::HashMap;
use std::io::{Read, Seek};

use n2a_core::{ContentPos, ContentRange};
use scraper::{ElementRef, Html, node::Node};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::Epub;
use crate::path::{is_external, resolve_href, split_fragment};

/// Version of the block-production rules. Stored with every chapter map.
pub const LINEARIZER_VERSION: u32 = 1;

/// Elements nested deeper than this are flattened instead of recursed into, so hostile
/// markup cannot overflow the stack.
const MAX_DEPTH: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Text,
    /// A scene break: `<hr>` or a block holding only a break glyph run.
    SceneBreak,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub kind: BlockKind,
    pub tag: String,
    pub heading_level: Option<u8>,
    pub classes: Vec<String>,
    /// `epub:type` tokens, plus `role="doc-*"` values without the prefix.
    pub epub_type: Vec<String>,
    /// The block's text with leading and trailing whitespace trimmed; otherwise untouched.
    pub text_raw: String,
    /// Element ids that resolve to this block.
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpineDoc {
    pub spine_index: u32,
    /// Archive path of the document.
    pub path: String,
    pub linear: bool,
    /// The HTML `<title>`, if any.
    pub title: Option<String>,
    pub blocks: Vec<Block>,
    /// Element id → block index where that element's text starts. An index equal to
    /// `blocks.len()` means "at the end of the document".
    pub id_map: HashMap<String, u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookContent {
    pub linearizer_version: u32,
    pub docs: Vec<SpineDoc>,
    /// Documents that could not be read (the book still imports).
    pub warnings: Vec<String>,
}

impl BookContent {
    /// Linearize every spine item of an opened EPUB.
    pub fn from_epub<R: Read + Seek>(epub: &mut Epub<R>) -> Self {
        let mut docs = Vec::new();
        let mut warnings = Vec::new();
        let spine: Vec<_> = epub.package.spine.clone();
        for (i, item) in spine.iter().enumerate() {
            let Some(m) = epub.package.item(&item.idref).cloned() else {
                continue;
            };
            let mut doc = SpineDoc {
                spine_index: i as u32,
                path: m.href.clone(),
                linear: item.linear,
                title: None,
                blocks: vec![],
                id_map: HashMap::new(),
            };
            if m.is_xhtml() || m.media_type.is_empty() || m.media_type == "text/xml" {
                match epub.archive.read(&m.href) {
                    Ok(bytes) => {
                        let parsed = linearize_html(&crate::archive::decode_text(&bytes));
                        doc.title = parsed.title;
                        doc.blocks = parsed.blocks;
                        doc.id_map = parsed.id_map;
                    }
                    Err(e) => warnings.push(format!("{} could not be read: {e}", m.href)),
                }
            }
            docs.push(doc);
        }
        BookContent {
            linearizer_version: LINEARIZER_VERSION,
            docs,
            warnings,
        }
    }

    pub fn doc(&self, spine_index: u32) -> Option<&SpineDoc> {
        self.docs.iter().find(|d| d.spine_index == spine_index)
    }

    pub fn doc_by_path(&self, path: &str) -> Option<&SpineDoc> {
        self.docs.iter().find(|d| d.path == path)
    }

    pub fn block(&self, pos: ContentPos) -> Option<&Block> {
        self.doc(pos.spine_index)?
            .blocks
            .get(pos.block_index as usize)
    }

    /// Position where the content of `path` (optionally at `fragment`) starts. A fragment that
    /// does not exist resolves to the start of the document (`None` if the document is not in
    /// the spine).
    pub fn resolve(&self, path: &str, fragment: Option<&str>) -> Option<ContentPos> {
        let doc = self.doc_by_path(path)?;
        let block = fragment
            .and_then(|f| doc.id_map.get(f))
            .copied()
            .unwrap_or(0);
        Some(ContentPos::new(doc.spine_index, block))
    }

    /// Resolve a raw href found in `from_path` (nav entries, links): decode, resolve against
    /// the document's directory, split the fragment.
    pub fn resolve_href(&self, from_dir: &str, href: &str) -> Option<ContentPos> {
        if is_external(href) {
            return None;
        }
        let (_, fragment) = split_fragment(href);
        let path = if href.trim_start().starts_with('#') {
            return None;
        } else {
            resolve_href(from_dir, href).ok()?
        };
        self.resolve(&path, fragment)
    }

    /// The position just after the last block of the book.
    pub fn end(&self) -> ContentPos {
        self.docs
            .last()
            .map(|d| ContentPos::new(d.spine_index, d.blocks.len() as u32))
            .unwrap_or(ContentPos::new(0, 0))
    }

    /// Total number of blocks.
    pub fn block_count(&self) -> usize {
        self.docs.iter().map(|d| d.blocks.len()).sum()
    }

    /// Blocks inside `range` in reading order, with their positions.
    pub fn blocks_in(&self, range: ContentRange) -> impl Iterator<Item = (ContentPos, &Block)> {
        self.docs
            .iter()
            .flat_map(|d| {
                d.blocks
                    .iter()
                    .enumerate()
                    .map(move |(i, b)| (ContentPos::new(d.spine_index, i as u32), b))
            })
            .filter(move |(p, _)| range.contains(*p))
    }

    /// All block positions in reading order (for scanning).
    pub fn positions(&self) -> impl Iterator<Item = (ContentPos, &Block)> {
        self.blocks_in(ContentRange::new(ContentPos::new(0, 0), self.end()))
    }
}

/// Result of linearizing one document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Linearized {
    pub title: Option<String>,
    pub blocks: Vec<Block>,
    pub id_map: HashMap<String, u32>,
}

/// Fingerprint of a block: SHA-256 (first 16 bytes, hex) of its first 64 normalised characters
/// (NFC, whitespace collapsed, lower-cased). Used to re-find a boundary after the linearizer
/// rules change.
pub fn fingerprint(text_raw: &str) -> String {
    let normalised: String = text_raw
        .nfc()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let head: String = normalised.chars().take(64).collect();
    let digest = Sha256::digest(head.as_bytes());
    hex::encode(&digest[..16])
}

const BLOCK_TAGS: [&str; 17] = [
    "p",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "li",
    "blockquote",
    "pre",
    "dt",
    "dd",
    "figcaption",
    "td",
    "th",
    "caption",
    "summary",
];
const CONTAINER_TAGS: [&str; 24] = [
    "body", "div", "section", "article", "main", "header", "footer", "figure", "ul", "ol", "dl",
    "table", "thead", "tbody", "tfoot", "tr", "details", "address", "fieldset", "form", "center",
    "hgroup", "html", "aside",
];
const SKIP_TAGS: [&str; 13] = [
    "head", "script", "style", "template", "svg", "nav", "rt", "rp", "noscript", "iframe",
    "object", "audio", "video",
];

fn tokens(el: &ElementRef<'_>, attr: &str) -> Vec<String> {
    el.value()
        .attr(attr)
        .map(|v| v.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

fn epub_types(el: &ElementRef<'_>) -> Vec<String> {
    let mut v = tokens(el, "epub:type");
    for r in tokens(el, "role") {
        let r = r.strip_prefix("doc-").map(str::to_string).unwrap_or(r);
        if !v.contains(&r) {
            v.push(r);
        }
    }
    v
}

fn is_hidden(el: &ElementRef<'_>) -> bool {
    if el.value().attr("hidden").is_some() {
        return true;
    }
    el.value().attr("style").is_some_and(|s| {
        let s: String = s
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        s.contains("display:none") || s.contains("visibility:hidden")
    })
}

fn is_skipped(el: &ElementRef<'_>) -> bool {
    let name = el.value().name();
    if SKIP_TAGS.contains(&name) || is_hidden(el) {
        return true;
    }
    let t = epub_types(el);
    if t.iter().any(|x| x == "pagebreak") {
        return true;
    }
    name == "aside"
        && t.iter().any(|x| {
            matches!(
                x.as_str(),
                "footnote" | "endnote" | "rearnote" | "footnotes" | "endnotes"
            )
        })
}

/// Footnote markers: `<a epub:type="noteref">` and links directly inside `<sup>`.
fn is_removed_inline(el: &ElementRef<'_>) -> bool {
    if el.value().name() != "a" {
        return false;
    }
    if epub_types(el).iter().any(|t| t == "noteref") {
        return true;
    }
    el.parent()
        .and_then(ElementRef::wrap)
        .is_some_and(|p| p.value().name() == "sup")
}

/// Text made only of scene-break glyphs (`* * *`, `***`, `◇◇◇`, `#`, `~`, `---` …).
pub fn is_scene_break_text(text: &str) -> bool {
    let glyphs: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if glyphs.is_empty() {
        return false;
    }
    let any_of = |set: &str| glyphs.iter().all(|c| set.contains(*c));
    any_of("*◇◆#~•※⁂❖✦✧❦☙❧⁕") || (glyphs.len() >= 3 && any_of("-—–_=."))
}

struct Run {
    tag: String,
    heading_level: Option<u8>,
    classes: Vec<String>,
    epub_type: Vec<String>,
    text: String,
}

impl Run {
    fn for_element(el: &ElementRef<'_>) -> Self {
        let name = el.value().name();
        let level = match name.as_bytes() {
            [b'h', d @ b'1'..=b'6'] => Some(d - b'0'),
            _ => None,
        };
        Run {
            tag: name.to_string(),
            heading_level: level,
            classes: el.value().classes().map(str::to_string).collect(),
            epub_type: epub_types(el),
            text: String::new(),
        }
    }
}

#[derive(Default)]
struct Walker {
    blocks: Vec<Block>,
    id_map: HashMap<String, u32>,
    /// Ids in the order they were first seen, so block id lists are deterministic.
    id_order: Vec<String>,
}

impl Walker {
    fn note_id(&mut self, el: &ElementRef<'_>) {
        if let Some(id) = el
            .value()
            .attr("id")
            .map(str::trim)
            .filter(|i| !i.is_empty())
            && !self.id_map.contains_key(id)
        {
            self.id_map.insert(id.to_string(), self.blocks.len() as u32);
            self.id_order.push(id.to_string());
        }
    }

    fn flush(&mut self, run: &mut Run) {
        let text = run.text.trim().to_string();
        run.text.clear();
        if text.is_empty() {
            return;
        }
        let kind = if is_scene_break_text(&text) {
            BlockKind::SceneBreak
        } else {
            BlockKind::Text
        };
        self.blocks.push(Block {
            kind,
            tag: run.tag.clone(),
            heading_level: run.heading_level,
            classes: run.classes.clone(),
            epub_type: run.epub_type.clone(),
            text_raw: text,
            ids: vec![],
        });
    }

    fn children(&mut self, el: &ElementRef<'_>, run: &mut Run, depth: usize) {
        for child in el.children() {
            match child.value() {
                Node::Text(t) => run.text.push_str(t),
                Node::Element(_) => {
                    if let Some(c) = ElementRef::wrap(child) {
                        self.element(&c, run, depth + 1);
                    }
                }
                _ => {}
            }
        }
    }

    fn element(&mut self, el: &ElementRef<'_>, run: &mut Run, depth: usize) {
        let name = el.value().name();
        if is_skipped(el) {
            return;
        }
        if is_removed_inline(el) {
            self.note_id(el);
            return;
        }
        if name == "br" {
            run.text.push('\n');
            return;
        }
        if name == "hr" {
            self.flush(run);
            self.note_id(el);
            self.blocks.push(Block {
                kind: BlockKind::SceneBreak,
                tag: "hr".into(),
                heading_level: None,
                classes: el.value().classes().map(str::to_string).collect(),
                epub_type: epub_types(el),
                text_raw: String::new(),
                ids: vec![],
            });
            return;
        }
        let is_block = BLOCK_TAGS.contains(&name) || CONTAINER_TAGS.contains(&name);
        if !is_block {
            // Inline element: its text continues the current run.
            self.note_id(el);
            if depth >= MAX_DEPTH {
                run.text.extend(el.text());
            } else {
                self.children(el, run, depth);
            }
            return;
        }
        self.flush(run);
        self.note_id(el);
        let mut inner = Run::for_element(el);
        if depth >= MAX_DEPTH {
            // Too deep to recurse safely: take the remaining text as one run.
            inner.text.extend(el.text());
        } else {
            self.children(el, &mut inner, depth);
        }
        self.flush(&mut inner);
    }
}

/// Linearize one (X)HTML document.
pub fn linearize_html(source: &str) -> Linearized {
    let html = Html::parse_document(source);
    let title = html
        .root_element()
        .descendants()
        .filter_map(ElementRef::wrap)
        .find(|e| e.value().name() == "title")
        .map(|t| {
            t.text()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|t| !t.is_empty());
    let mut w = Walker::default();
    let body = html
        .root_element()
        .descendants()
        .filter_map(ElementRef::wrap)
        .find(|e| e.value().name() == "body");
    if let Some(body) = body {
        let mut run = Run::for_element(&body);
        w.note_id(&body);
        w.children(&body, &mut run, 0);
        w.flush(&mut run);
    }
    // Attach ids to the blocks they resolve to.
    for id in &w.id_order {
        if let Some(&idx) = w.id_map.get(id)
            && let Some(b) = w.blocks.get_mut(idx as usize)
        {
            b.ids.push(id.clone());
        }
    }
    Linearized {
        title,
        blocks: w.blocks,
        id_map: w.id_map,
    }
}

/// A compact, reviewable text rendering of a document's blocks (used by snapshot tests and
/// the `n2a inspect` command).
pub fn render_blocks(doc: &SpineDoc) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# {} (spine {}{})",
        doc.path,
        doc.spine_index,
        if doc.linear { "" } else { ", non-linear" }
    );
    for (i, b) in doc.blocks.iter().enumerate() {
        let tag = match b.heading_level {
            Some(l) => format!("h{l}"),
            None => b.tag.clone(),
        };
        let mut extra = String::new();
        if !b.classes.is_empty() {
            let _ = write!(extra, " .{}", b.classes.join("."));
        }
        if !b.epub_type.is_empty() {
            let _ = write!(extra, " type={}", b.epub_type.join(","));
        }
        if !b.ids.is_empty() {
            let _ = write!(extra, " #{}", b.ids.join(",#"));
        }
        let text: String = if b.kind == BlockKind::SceneBreak {
            "<scene break>".to_string()
        } else {
            let t = b.text_raw.replace('\n', "\\n");
            if t.chars().count() > 60 {
                format!("{}…", t.chars().take(60).collect::<String>())
            } else {
                t
            }
        };
        let _ = writeln!(out, "[{i}] {tag}{extra}: {text}");
    }
    let end: Vec<_> = doc
        .id_map
        .iter()
        .filter(|&(_, &i)| i as usize >= doc.blocks.len())
        .map(|(k, _)| k.as_str())
        .collect();
    if !end.is_empty() {
        let mut end = end;
        end.sort_unstable();
        let _ = writeln!(out, "(ids at end: {})", end.join(", "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lin(body: &str) -> Linearized {
        linearize_html(&format!(
            "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>T  itle</title></head><body>{body}</body></html>"
        ))
    }

    fn texts(l: &Linearized) -> Vec<&str> {
        l.blocks.iter().map(|b| b.text_raw.as_str()).collect()
    }

    #[test]
    fn paragraphs_and_headings_become_blocks_in_order() {
        let l = lin(
            "<h2 class='ch' id='c1'>Chapter 1</h2><p>First.</p>\n<p class='a b'>Second <em>word</em> here.</p>",
        );
        assert_eq!(texts(&l), vec!["Chapter 1", "First.", "Second word here."]);
        assert_eq!(l.blocks[0].heading_level, Some(2));
        assert_eq!(l.blocks[0].classes, vec!["ch"]);
        assert_eq!(l.blocks[0].ids, vec!["c1"]);
        assert_eq!(l.blocks[2].classes, vec!["a", "b"]);
        assert_eq!(l.title.as_deref(), Some("T itle"));
    }

    #[test]
    fn nested_blocks_do_not_duplicate_text() {
        let l = lin(
            "<blockquote><p>Quoted one.</p><p>Quoted two.</p></blockquote><ul><li>Item <b>A</b><ul><li>Nested</li></ul></li><li><p>Item B</p></li></ul>",
        );
        assert_eq!(
            texts(&l),
            vec!["Quoted one.", "Quoted two.", "Item A", "Nested", "Item B"]
        );
    }

    #[test]
    fn divs_and_sections_emit_blocks_only_for_direct_text() {
        let l = lin(
            "<div><div>Direct text</div><div><p>In a paragraph</p></div></div><section>Loose text <p>then para</p> and tail</section>",
        );
        assert_eq!(
            texts(&l),
            vec![
                "Direct text",
                "In a paragraph",
                "Loose text",
                "then para",
                "and tail"
            ]
        );
        assert_eq!(l.blocks[0].tag, "div");
        assert_eq!(
            l.blocks[4].tag, "section",
            "the tail after a nested block is its own block"
        );
    }

    #[test]
    fn body_level_text_is_kept() {
        assert_eq!(
            texts(&lin("Bare text<p>Para</p>more bare")),
            vec!["Bare text", "Para", "more bare"]
        );
    }

    #[test]
    fn line_breaks_stay_inside_the_block() {
        let l = lin("<p>Line one<br/>Line two<br />Line three</p>");
        assert_eq!(l.blocks.len(), 1);
        assert_eq!(l.blocks[0].text_raw, "Line one\nLine two\nLine three");
    }

    #[test]
    fn hr_and_glyph_runs_are_scene_breaks() {
        let l = lin(
            "<p>Before</p><hr/><p>* * *</p><p>***</p><p>◇◇◇</p><p>#</p><p>~</p><p>---</p><p>After</p>",
        );
        let kinds: Vec<_> = l.blocks.iter().map(|b| b.kind).collect();
        assert_eq!(kinds[0], BlockKind::Text);
        assert!(
            kinds[1..7].iter().all(|k| *k == BlockKind::SceneBreak),
            "{kinds:?}"
        );
        assert_eq!(l.blocks[1].tag, "hr");
        assert_eq!(kinds[8 - 1], BlockKind::SceneBreak, "three dashes");
        assert_eq!(kinds[8], BlockKind::Text);
    }

    #[test]
    fn dashes_and_dots_need_three_to_count_as_a_break() {
        assert!(!is_scene_break_text("--"));
        assert!(!is_scene_break_text("."));
        assert!(is_scene_break_text("- - -"));
        assert!(is_scene_break_text("* *"));
        assert!(!is_scene_break_text("* hello *"));
        assert!(!is_scene_break_text(""));
        assert!(!is_scene_break_text("§"));
    }

    #[test]
    fn skipped_subtrees_produce_nothing() {
        let l = lin(concat!(
            "<p>Keep</p><script>var x = 1;</script><style>p{}</style><nav><ol><li>Nav entry</li></ol></nav>",
            "<aside epub:type='footnote'><p>A footnote</p></aside><aside><p>A sidebar</p></aside>",
            "<p hidden>Hidden</p><p style='display: none'>Also hidden</p><p style='color:red; visibility:hidden'>Invisible</p>",
            "<span epub:type='pagebreak' title='12'>12</span><p>Ruby <ruby>漢<rp>(</rp><rt>kan</rt><rp>)</rp></ruby> text</p>",
            "<svg><text>svg text</text></svg><template><p>tpl</p></template><noscript>no js</noscript>",
        ));
        assert_eq!(texts(&l), vec!["Keep", "A sidebar", "Ruby 漢 text"]);
    }

    #[test]
    fn role_attributes_work_like_epub_type() {
        let l = lin(
            "<aside role='doc-endnote'>gone</aside><p>Kept<a role='doc-noteref' href='#n'>1</a></p><div role='doc-pagebreak'>5</div>",
        );
        assert_eq!(texts(&l), vec!["Kept"]);
        let l = lin("<section role='doc-chapter'><p>X</p></section>");
        assert_eq!(
            l.blocks[0].epub_type,
            Vec::<String>::new(),
            "the paragraph itself has no type"
        );
    }

    #[test]
    fn footnote_markers_are_removed_from_text() {
        let l = lin(
            "<p>He left.<a epub:type='noteref' href='#n1'>[1]</a> She stayed.<sup><a href='#n2'>2</a></sup> Done.<sup>x</sup></p>",
        );
        assert_eq!(texts(&l), vec!["He left. She stayed. Done.x"]);
    }

    #[test]
    fn images_add_no_text_and_empty_blocks_are_dropped() {
        let l = lin(
            "<p><img src='a.png' alt='an image'/></p><p>   </p><p>&nbsp;</p><div></div><p>Text</p>",
        );
        assert_eq!(
            texts(&l),
            vec!["Text"],
            "an NBSP-only paragraph still trims to empty"
        );
    }

    #[test]
    fn ids_map_to_the_block_where_the_text_starts() {
        let l = lin(
            "<p>Intro</p><a id='anchor'></a><h2 id='h'>Heading <span id='inner'>part</span></h2><div id='wrap'><p>First in wrap</p><p id='second'>Second</p></div><span id='tail'></span>",
        );
        assert_eq!(
            texts(&l),
            vec!["Intro", "Heading part", "First in wrap", "Second"]
        );
        let at = |id: &str| l.id_map.get(id).copied();
        assert_eq!(
            at("anchor"),
            Some(1),
            "an empty anchor points at the next block"
        );
        assert_eq!((at("h"), at("inner")), (Some(1), Some(1)));
        assert_eq!((at("wrap"), at("second")), (Some(2), Some(3)));
        assert_eq!(
            at("tail"),
            Some(4),
            "an id at the very end points past the last block"
        );
        assert_eq!(l.blocks[1].ids, vec!["anchor", "h", "inner"]);
        assert_eq!(l.blocks[3].ids, vec!["second"]);
    }

    #[test]
    fn duplicate_ids_keep_the_first() {
        let l = lin("<p id='x'>One</p><p id='x'>Two</p>");
        assert_eq!(l.id_map.get("x"), Some(&0));
    }

    #[test]
    fn ids_on_skipped_elements_are_ignored_but_removed_markers_keep_theirs() {
        let l = lin(
            "<p>A<a id='ref1' epub:type='noteref'>1</a></p><aside id='fn' epub:type='footnote'>note</aside><p id='after'>B</p>",
        );
        assert!(l.id_map.contains_key("ref1"));
        assert!(!l.id_map.contains_key("fn"));
        assert_eq!(l.id_map.get("after"), Some(&1));
    }

    #[test]
    fn malformed_markup_is_parsed_without_panicking() {
        let l = linearize_html("<html><body><p>Unclosed <b>bold<p>Overlap</b></i>&bogus; <</body>");
        assert_eq!(l.blocks.len(), 2);
        assert!(linearize_html("").blocks.is_empty());
        assert!(
            linearize_html("\u{0}\u{1}<p>\u{0}x</p>")
                .blocks
                .iter()
                .all(|b| !b.text_raw.is_empty())
        );
        assert_eq!(linearize_html("just text, no tags").blocks.len(), 1);
    }

    #[test]
    fn very_deep_nesting_does_not_overflow_the_stack() {
        let depth = 20_000;
        let html = format!(
            "{}deep text{}",
            "<div>".repeat(depth),
            "</div>".repeat(depth)
        );
        let l = linearize_html(&html);
        assert!(l.blocks.iter().any(|b| b.text_raw.contains("deep text")));
        let spans = format!(
            "<p>{}x{}</p>",
            "<span>".repeat(depth),
            "</span>".repeat(depth)
        );
        assert!(
            linearize_html(&spans)
                .blocks
                .iter()
                .any(|b| b.text_raw.contains('x'))
        );
    }

    #[test]
    fn entities_are_decoded() {
        let l = lin("<p>caf&#233; &amp; cr&#232;me &mdash; &quot;q&quot;&nbsp;x</p>");
        assert_eq!(l.blocks[0].text_raw, "café & crème — \"q\"\u{a0}x");
    }

    #[test]
    fn fingerprints_ignore_case_whitespace_and_composition_but_not_words() {
        let a = fingerprint("Chapter  One\n The Start");
        assert_eq!(a, fingerprint("chapter one the start"));
        assert_eq!(fingerprint("Cafe\u{301}"), fingerprint("Caf\u{e9}"));
        assert_ne!(a, fingerprint("Chapter Two The Start"));
        assert_eq!(a.len(), 32);
        let long = "x".repeat(200);
        assert_eq!(
            fingerprint(&long),
            fingerprint(&format!("{}y", "x".repeat(100))),
            "only the first 64 characters count"
        );
    }

    #[test]
    fn rendering_is_stable_and_readable() {
        let l = lin(
            "<h1 id='t' class='title'>The Book</h1><hr/><p>Text with a very long line that goes on and on and on until it passes the sixty character limit.</p>",
        );
        let doc = SpineDoc {
            spine_index: 0,
            path: "OEBPS/a.xhtml".into(),
            linear: true,
            title: None,
            blocks: l.blocks,
            id_map: l.id_map,
        };
        let out = render_blocks(&doc);
        assert!(out.starts_with("# OEBPS/a.xhtml (spine 0)\n[0] h1 .title #t: The Book\n[1] hr: <scene break>\n[2] p: Text with a very long line"));
        assert!(out.contains('…'));
    }

    #[test]
    fn every_valid_corpus_fixture_linearizes_with_blocks() {
        use n2a_testkit::{FixtureKind, corpus};
        for f in corpus().iter().filter(|f| f.kind == FixtureKind::Valid) {
            let mut e =
                crate::Epub::from_bytes(f.bytes()).unwrap_or_else(|er| panic!("{}: {er}", f.name));
            let c = BookContent::from_epub(&mut e);
            assert_eq!(c.docs.len(), e.package.spine.len(), "{}", f.name);
            if f.name != "empty_document" {
                assert!(c.block_count() > 0, "{}", f.name);
            }
        }
    }
}
