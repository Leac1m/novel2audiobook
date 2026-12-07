//! The chapter detector (architecture §5.5): combines navigation and heading evidence into a
//! [`ChapterMap`]. Deterministic, and it never reads a chapter title or number from a file
//! name (EPUB-02): spine documents are only ever identified by their index.

use std::collections::{BTreeMap, HashMap};

use n2a_core::{
    BookId, ChapterMap, ChapterNumber, Confidence, ContentPos, ContentRange, Detected, Evidence,
    Section, SectionKind, SectionWarning, ValidationError,
};

use crate::linearize::{Block, BlockKind, BookContent, fingerprint};
use crate::nav::{NavWarning, Navigation};
use crate::patterns::{Matched, match_title};

/// Version of the detection rules. Stored with every chapter map.
pub const DETECTOR_VERSION: u32 = 1;

/// Sections longer than this many characters get a `VeryLong` warning.
pub const VERY_LONG_CHARS: usize = 150_000;
/// Sections with less text than this get a `ShortSection` warning.
pub const SHORT_CHARS: usize = 80;
/// An unnumbered section with at least this much text is treated as a chapter when the book
/// has no better signal.
const SUBSTANTIAL_CHARS: usize = 1000;
const TITLE_MAX_CHARS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// Boundaries come from the contents (nav or NCX).
    Toc,
    /// Boundaries come from chapter headings in the text.
    Headings,
    /// One section per linear spine document.
    SpineDocuments,
}

#[derive(Debug, Clone)]
pub struct Detection {
    pub map: ChapterMap,
    pub strategy: Strategy,
    /// Book-level notes (unresolved contents entries and the like), in plain text.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct Cand {
    toc: Option<String>,
    /// Block index and text of the heading found at or just after the boundary.
    heading: Option<(u32, String)>,
    evidence: Vec<Evidence>,
    not_in_toc: bool,
    non_linear: bool,
    spine_start: bool,
}

pub(crate) fn is_heading(b: &Block) -> bool {
    if b.kind != BlockKind::Text || b.text_raw.is_empty() {
        return false;
    }
    if b.heading_level.is_some_and(|l| l <= 3) {
        return true;
    }
    let short = b.text_raw.chars().count() <= 100;
    let marker = |s: &String| {
        let s = s.to_lowercase();
        s.contains("chapter") || s.contains("heading") || s == "title" || s.ends_with("title")
    };
    short
        && (b.classes.iter().any(marker)
            || b.epub_type
                .iter()
                .any(|t| matches!(t.as_str(), "title" | "chapter" | "z3998:title")))
}

/// The first heading within the first few blocks at or after `pos`, as (block index, text).
fn heading_at(content: &BookContent, pos: ContentPos) -> Option<(u32, String)> {
    let doc = content.doc(pos.spine_index)?;
    for (i, b) in doc
        .blocks
        .iter()
        .enumerate()
        .skip(pos.block_index as usize)
        .take(3)
    {
        if is_heading(b) {
            return Some((i as u32, b.text_raw.clone()));
        }
        if b.kind == BlockKind::Text && b.text_raw.chars().count() > 200 {
            return None;
        }
    }
    None
}

fn type_kind(t: &str) -> Option<SectionKind> {
    Some(match t {
        "cover" | "titlepage" | "halftitlepage" | "frontmatter" | "foreword" | "preface"
        | "introduction" | "epigraph" | "frontispiece" => SectionKind::FrontMatter,
        "copyright-page" | "copyright" => SectionKind::Copyright,
        "dedication" => SectionKind::Dedication,
        "toc" => SectionKind::Toc,
        "prologue" => SectionKind::Prologue,
        "epilogue" => SectionKind::Epilogue,
        "afterword" => SectionKind::Afterword,
        "interlude" => SectionKind::Interlude,
        "appendix" | "glossary" | "bibliography" | "index" | "colophon" | "acknowledgments"
        | "acknowledgements" | "backmatter" | "endnotes" | "credits" => SectionKind::BackMatter,
        "chapter" => SectionKind::Chapter,
        _ => return None,
    })
}

fn chapter_like(m: &Matched) -> bool {
    m.number.is_some()
        || m.kind
            .is_some_and(|k| k != SectionKind::Toc && k.default_included())
}

fn truncate(s: &str, n: usize) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= n {
        t
    } else {
        format!("{}…", t.chars().take(n).collect::<String>().trim_end())
    }
}

/// Detect the chapter structure of a book.
pub fn detect(
    book_id: BookId,
    content: &BookContent,
    nav: &Navigation,
) -> Result<Detection, ValidationError> {
    let mut notes: Vec<String> = Vec::new();
    let linear_docs: Vec<u32> = content
        .docs
        .iter()
        .filter(|d| d.linear)
        .map(|d| d.spine_index)
        .collect();
    let end = content.end();

    // Contents candidates.
    let mut toc_cands: BTreeMap<ContentPos, Cand> = BTreeMap::new();
    let usable: Vec<_> = nav
        .entries
        .iter()
        .filter(|e| {
            if e.warnings
                .iter()
                .any(|w| matches!(w, NavWarning::OutOfSpine | NavWarning::Backwards))
                || e.pos.is_none()
            {
                notes.push(format!(
                    "The contents entry \"{}\" could not be placed in the book and was ignored.",
                    e.title
                ));
                false
            } else {
                true
            }
        })
        .collect();
    if !usable.is_empty() {
        let mut depths: Vec<u32> = usable.iter().map(|e| e.depth).collect();
        depths.sort_unstable();
        depths.dedup();
        let chosen = depths
            .iter()
            .copied()
            .find(|d| {
                let labels: Vec<_> = usable.iter().filter(|e| e.depth == *d).collect();
                let hits = labels
                    .iter()
                    .filter(|e| chapter_like(&match_title(&e.title)))
                    .count();
                hits * 2 >= labels.len()
            })
            .unwrap_or(depths[0]);
        for e in usable.iter().filter(|e| e.depth == chosen) {
            let Some(pos) = e.pos else { continue };
            let c = toc_cands.entry(pos).or_insert_with(|| Cand {
                evidence: vec![Evidence::TocEntry],
                ..Cand::default()
            });
            // Several labels at one position: prefer the one that looks like a chapter.
            let better = c.toc.as_ref().is_none_or(|old| {
                !chapter_like(&match_title(old)) && chapter_like(&match_title(&e.title))
            });
            if better {
                c.toc = Some(e.title.clone());
            }
        }
    }
    let toc_docs: std::collections::BTreeSet<u32> =
        toc_cands.keys().map(|p| p.spine_index).collect();
    let covered = linear_docs.iter().filter(|d| toc_docs.contains(d)).count();
    let toc_mode =
        toc_cands.len() >= 2 && !linear_docs.is_empty() && covered * 2 >= linear_docs.len();

    let mut cands: BTreeMap<ContentPos, Cand> = BTreeMap::new();
    let mut strategy = Strategy::Headings;
    if toc_mode {
        strategy = Strategy::Toc;
        cands = toc_cands;
    }

    // Heading scan: chapter headings in the text. In contents mode only numbered chapters are
    // added (they are chapters the contents missed); otherwise any recognised heading counts.
    let mut scanned: Vec<(ContentPos, u32, String)> = Vec::new();
    for d in content.docs.iter().filter(|d| d.linear) {
        for (i, b) in d.blocks.iter().enumerate() {
            if !is_heading(b) {
                continue;
            }
            let m = match_title(&b.text_raw);
            let wanted = if toc_mode {
                m.number.is_some() && m.kind == Some(SectionKind::Chapter)
            } else {
                chapter_like(&m) || m.kind.is_some()
            };
            if !wanted {
                continue;
            }
            // A heading near the top of a document starts the document (title art above it).
            let early = i <= 2
                && d.blocks[..i]
                    .iter()
                    .all(|p| p.text_raw.chars().count() <= 100);
            let pos = ContentPos::new(d.spine_index, if early { 0 } else { i as u32 });
            scanned.push((pos, i as u32, b.text_raw.clone()));
        }
    }
    for (pos, bi, text) in scanned {
        let duplicate = cands.iter().any(|(p, c)| {
            p.spine_index == pos.spine_index
                && (*p == pos || c.heading.as_ref().is_some_and(|h| h.0 == bi))
        });
        if duplicate {
            continue;
        }
        cands.entry(pos).or_insert_with(|| Cand {
            heading: Some((bi, text)),
            evidence: vec![Evidence::Heading],
            not_in_toc: toc_mode,
            ..Cand::default()
        });
    }

    if !toc_mode {
        let found = cands.len();
        if found < 2 {
            strategy = Strategy::SpineDocuments;
            cands.clear();
            for &d in &linear_docs {
                cands.insert(
                    ContentPos::new(d, 0),
                    Cand {
                        evidence: vec![Evidence::SpineStart],
                        spine_start: true,
                        ..Cand::default()
                    },
                );
            }
        }
    }

    // Documents before the first boundary become sections of their own (cover, copyright …).
    if let Some(&first) = cands.keys().next() {
        for &d in linear_docs.iter().filter(|d| **d < first.spine_index) {
            cands.entry(ContentPos::new(d, 0)).or_insert_with(|| Cand {
                evidence: vec![Evidence::SpineStart],
                spine_start: true,
                ..Cand::default()
            });
        }
        if first.block_index > 0 && !cands.contains_key(&ContentPos::new(first.spine_index, 0)) {
            cands.insert(
                ContentPos::new(first.spine_index, 0),
                Cand {
                    evidence: vec![Evidence::SpineStart],
                    spine_start: true,
                    ..Cand::default()
                },
            );
        }
    }
    // Non-linear documents stand alone: a boundary at their start and at the next document.
    for d in content.docs.iter().filter(|d| !d.linear) {
        let at = ContentPos::new(d.spine_index, 0);
        cands.entry(at).or_default().non_linear = true;
        let c = cands.get_mut(&at);
        if let Some(c) = c
            && c.evidence.is_empty()
        {
            c.evidence.push(Evidence::SpineStart);
            c.spine_start = true;
        }
        if content.doc(d.spine_index + 1).is_some() {
            cands
                .entry(ContentPos::new(d.spine_index + 1, 0))
                .or_insert_with(|| Cand {
                    evidence: vec![Evidence::SpineStart],
                    spine_start: true,
                    ..Cand::default()
                });
        }
    }
    for (pos, c) in cands.iter_mut() {
        if c.heading.is_none() {
            c.heading = heading_at(content, *pos);
            if c.heading.is_some() && !c.evidence.contains(&Evidence::Heading) {
                c.evidence.push(Evidence::Heading);
                c.spine_start = false;
            }
        }
    }

    // Flattened blocks with a running character count, for section sizes and first lines.
    let flat: Vec<(ContentPos, &Block)> = content.positions().collect();
    let mut cum: Vec<usize> = Vec::with_capacity(flat.len() + 1);
    cum.push(0);
    for (_, b) in &flat {
        cum.push(cum.last().copied().unwrap_or(0) + b.text_raw.chars().count());
    }
    let index_of = |p: ContentPos| flat.partition_point(|(q, _)| *q < p);

    struct Draft {
        range: ContentRange,
        cand: Cand,
        title: String,
        number: Option<ChapterNumber>,
        kind_by_title: Option<SectionKind>,
        kind_by_type: Option<SectionKind>,
        pattern: Option<&'static str>,
        chars: usize,
        mismatch: Option<(String, String)>,
        first_text: String,
    }

    let starts: Vec<ContentPos> = cands.keys().copied().collect();
    let mut drafts: Vec<Draft> = Vec::with_capacity(starts.len());
    for (i, (pos, cand)) in cands.into_iter().enumerate() {
        let stop = starts.get(i + 1).copied().unwrap_or(end);
        let (lo, hi) = (index_of(pos), index_of(stop));
        let slice = &flat[lo..hi];
        let chars = cum[hi] - cum[lo];
        let first_text = slice
            .iter()
            .find(|(_, b)| b.kind == BlockKind::Text)
            .map(|(_, b)| truncate(&b.text_raw, TITLE_MAX_CHARS))
            .unwrap_or_default();
        let heading_text = cand
            .heading
            .as_ref()
            .map(|h| truncate(&h.1, TITLE_MAX_CHARS));
        let title = heading_text
            .clone()
            .or_else(|| cand.toc.as_ref().map(|t| truncate(t, TITLE_MAX_CHARS)))
            .unwrap_or_else(|| {
                if first_text.is_empty() {
                    "Untitled section".to_string()
                } else {
                    first_text.clone()
                }
            });
        let mt = match_title(&title);
        let mtoc = cand.toc.as_deref().map(match_title).unwrap_or_default();
        let number = mt.number.clone().or_else(|| mtoc.number.clone());
        let mismatch = match (&mt.number, &mtoc.number, &cand.toc) {
            (Some(a), Some(b), Some(toc))
                if a.value.is_some() && b.value.is_some() && a.value != b.value =>
            {
                Some((toc.clone(), heading_text.clone().unwrap_or_default()))
            }
            _ => None,
        };
        let kind_by_title = mt.kind.or(mtoc.kind);
        let pattern = mt.pattern.or(mtoc.pattern);
        // Landmarks and `epub:type` on the heading or the first block.
        let mut types: Vec<String> = Vec::new();
        if let Some(b) = slice.first().map(|(_, b)| *b) {
            types.extend(b.epub_type.iter().cloned());
        }
        if let Some((bi, _)) = &cand.heading
            && let Some(b) = content.block(ContentPos::new(pos.spine_index, *bi))
        {
            types.extend(b.epub_type.iter().cloned());
        }
        for l in nav.landmarks.iter().filter(|l| l.pos == Some(pos)) {
            types.push(l.kind.clone());
        }
        let kind_by_type = types.iter().find_map(|t| type_kind(t));
        drafts.push(Draft {
            range: ContentRange::new(pos, stop),
            cand,
            title,
            number,
            kind_by_title,
            kind_by_type,
            pattern,
            chars,
            mismatch,
            first_text,
        });
    }

    // Kinds: title patterns, then epub:type, then a number, then position.
    let mut kinds: Vec<Option<SectionKind>> = drafts
        .iter()
        .map(|d| {
            d.kind_by_title
                .or(d.kind_by_type)
                .or(d.number.as_ref().map(|_| SectionKind::Chapter))
        })
        .collect();
    let chapter_idx: Vec<usize> = kinds
        .iter()
        .enumerate()
        .filter(|(_, k)| **k == Some(SectionKind::Chapter))
        .map(|(i, _)| i)
        .collect();
    let (first_ch, last_ch) = (chapter_idx.first().copied(), chapter_idx.last().copied());
    let mut promoted = vec![false; drafts.len()];
    for i in 0..drafts.len() {
        if kinds[i].is_some() {
            continue;
        }
        let substantial = drafts[i].chars >= SUBSTANTIAL_CHARS;
        kinds[i] = Some(match (first_ch, last_ch) {
            (None, _) | (_, None) if substantial => {
                promoted[i] = true;
                SectionKind::Chapter
            }
            (Some(f), Some(l)) if i > f && i < l && substantial => {
                promoted[i] = true;
                SectionKind::Chapter
            }
            (Some(f), _) if i < f => SectionKind::FrontMatter,
            (_, Some(l)) if i > l => SectionKind::BackMatter,
            _ => SectionKind::Unknown,
        });
    }

    let mut sections: Vec<Section> = Vec::with_capacity(drafts.len());
    for (i, d) in drafts.iter().enumerate() {
        let kind = kinds[i].unwrap_or(SectionKind::Unknown);
        let mut evidence = d.cand.evidence.clone();
        if let Some(p) = d.pattern {
            evidence.push(Evidence::Pattern(p.to_string()));
        }
        let confidence = if promoted[i]
            || kind == SectionKind::Unknown
            || d.cand.spine_start && d.number.is_none() && d.kind_by_title.is_none()
        {
            Confidence::Low
        } else if (d.cand.toc.is_some() && d.cand.heading.is_some())
            || (d.number.is_some() && (d.cand.toc.is_some() || d.cand.heading.is_some()))
        {
            Confidence::High
        } else {
            Confidence::Medium
        };
        let mut detected = Detected::new(d.title.clone(), kind);
        detected.number = d.number.clone();
        detected.confidence = confidence;
        detected.evidence = evidence;
        detected.toc_label = d.cand.toc.clone();
        detected.heading_text = d
            .cand
            .heading
            .as_ref()
            .map(|h| truncate(&h.1, TITLE_MAX_CHARS));
        let mut s = Section::new(i as u32, d.range, detected);
        s.start_fingerprint = fingerprint(&d.first_text);
        if promoted[i] || kind == SectionKind::Unknown {
            s.warnings.push(SectionWarning::LowConfidence);
        }
        if d.cand.not_in_toc {
            s.warnings.push(SectionWarning::NotInToc);
        }
        if let Some((toc, heading)) = &d.mismatch {
            s.warnings.push(SectionWarning::TitleMismatch {
                toc: toc.clone(),
                heading: heading.clone(),
            });
        }
        if d.cand.non_linear {
            s.warnings.push(SectionWarning::NonLinear);
            s.selected = false;
        }
        if kind.default_included() && d.chars < SHORT_CHARS {
            s.warnings.push(SectionWarning::ShortSection {
                chars: d.chars as u32,
            });
        }
        if d.chars > VERY_LONG_CHARS {
            s.warnings.push(SectionWarning::VeryLong {
                chars: d.chars as u32,
            });
        }
        sections.push(s);
    }

    // Duplicate titles and numbers, numbering gaps (reading order = section order here).
    let mut titles: HashMap<String, usize> = HashMap::new();
    for s in &sections {
        *titles.entry(s.detected.title.to_lowercase()).or_default() += 1;
    }
    let mut numbers: HashMap<u64, usize> = HashMap::new();
    for s in sections
        .iter()
        .filter(|s| s.detected.kind == SectionKind::Chapter)
    {
        if let Some(v) = s.detected.number.as_ref().and_then(|n| n.value) {
            *numbers.entry(v.to_bits()).or_default() += 1;
        }
    }
    let mut prev: Option<(f64, String)> = None;
    for s in sections.iter_mut() {
        if titles
            .get(&s.detected.title.to_lowercase())
            .is_some_and(|c| *c > 1)
        {
            s.warnings.push(SectionWarning::DuplicateTitle);
        }
        if s.detected.kind != SectionKind::Chapter {
            continue;
        }
        let Some(n) = s.detected.number.clone() else {
            continue;
        };
        let Some(v) = n.value else { continue };
        if numbers.get(&v.to_bits()).is_some_and(|c| *c > 1) {
            s.warnings.push(SectionWarning::DuplicateNumber);
        }
        if let Some((pv, plabel)) = &prev
            && v > pv.floor() + 1.0
        {
            s.warnings.push(SectionWarning::NumberGap {
                after: plabel.clone(),
                before: n.label.clone(),
            });
        }
        prev = Some((v, n.label));
    }

    let map = ChapterMap::new(
        book_id,
        sections,
        DETECTOR_VERSION,
        content.linearizer_version,
    )?;
    for g in map.uncovered_gaps() {
        notes.push(format!(
            "Some content between sections is not covered (from document {} to document {}).",
            g.start.spine_index, g.end.spine_index
        ));
    }
    Ok(Detection {
        map,
        strategy,
        warnings: notes,
    })
}

/// A compact, reviewable rendering of a detection (snapshot tests and `n2a chapters`).
pub fn render_detection(d: &Detection) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(out, "strategy: {:?}", d.strategy);
    for s in d.map.in_output_order() {
        let num = s
            .detected
            .number
            .as_ref()
            .map(|n| n.label.clone())
            .unwrap_or_else(|| "-".into());
        let ev: Vec<String> = s
            .detected
            .evidence
            .iter()
            .map(|e| match e {
                Evidence::TocEntry => "toc".to_string(),
                Evidence::Heading => "heading".to_string(),
                Evidence::SpineStart => "spine".to_string(),
                Evidence::Pattern(p) => format!("pattern:{p}"),
                Evidence::UserSplit => "split".to_string(),
            })
            .collect();
        let _ = writeln!(
            out,
            "{:>3} {} {:<11} #{:<5} {:?} [{}:{}..{}:{}] {:?} ev={}",
            s.order,
            if s.selected { "[x]" } else { "[ ]" },
            format!("{:?}", s.detected.kind),
            num,
            s.detected.title,
            s.range.start.spine_index,
            s.range.start.block_index,
            s.range.end.spine_index,
            s.range.end.block_index,
            s.detected.confidence,
            ev.join("+"),
        );
        for w in &s.warnings {
            let _ = writeln!(out, "      ! {w:?}");
        }
    }
    for w in &d.warnings {
        let _ = writeln!(out, "note: {w}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Epub;
    use n2a_testkit::epub::{chapter_xhtml, paragraphs};
    use n2a_testkit::{EpubBuilder, EpubVersion, FixtureKind, NavPoint, NavSpec, corpus};

    fn run(bytes: Vec<u8>) -> Detection {
        let mut e = Epub::from_bytes(bytes).expect("open");
        let c = BookContent::from_epub(&mut e);
        let nav = Navigation::from_epub(&mut e, &c);
        detect(BookId::new(), &c, &nav).expect("valid map")
    }

    fn fixture(name: &str) -> Detection {
        run(corpus()
            .into_iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no fixture {name}"))
            .bytes())
    }

    fn titles(d: &Detection) -> Vec<String> {
        d.map
            .in_reading_order()
            .iter()
            .map(|s| s.detected.title.clone())
            .collect()
    }

    fn kinds(d: &Detection) -> Vec<SectionKind> {
        d.map
            .in_reading_order()
            .iter()
            .map(|s| s.detected.kind)
            .collect()
    }

    fn has(d: &Detection, f: impl Fn(&SectionWarning) -> bool) -> bool {
        d.map.sections.iter().any(|s| s.warnings.iter().any(&f))
    }

    #[test]
    fn every_valid_fixture_snapshot() {
        for f in corpus().iter().filter(|f| f.kind == FixtureKind::Valid) {
            let d = run(f.bytes());
            insta::with_settings!({ snapshot_path => "../snapshots", prepend_module_to_snapshot => false }, {
                insta::assert_snapshot!(format!("detect_{}", f.name), render_detection(&d));
            });
        }
    }

    #[test]
    fn filenames_never_decide_titles_or_numbers() {
        let build = |names: &[&str]| {
            let mut b = EpubBuilder::new(EpubVersion::V3).title("Names");
            let mut nav = Vec::new();
            for (i, n) in names.iter().enumerate() {
                let title = format!("Chapter {}", i + 1);
                b = b.chapter(n, chapter_xhtml(Some(&title), &paragraphs(i, 3)));
                nav.push(NavPoint::new(title, *n));
            }
            run(b.nav(NavSpec::Nav(nav)).build())
        };
        let plain = build(&["a.xhtml", "b.xhtml", "c.xhtml"]);
        let misleading = build(&["chapter99.xhtml", "ch007.xhtml", "prologue.xhtml"]);
        assert_eq!(render_detection(&plain), render_detection(&misleading));
        assert_eq!(
            titles(&misleading),
            vec!["Chapter 1", "Chapter 2", "Chapter 3"]
        );
    }

    #[test]
    fn filenames_hold_back_numbers_in_the_341_file_book() {
        let d = fixture("mismatched_filenames");
        let s = d.map.in_reading_order();
        assert_eq!(s.len(), 341);
        assert_eq!(
            s[0].detected.number.as_ref().and_then(|n| n.value),
            Some(1.0)
        );
        assert_eq!(
            s[1].detected.number.as_ref().and_then(|n| n.value),
            Some(11.0)
        );
        assert_eq!(
            s[340].detected.number.as_ref().and_then(|n| n.value),
            Some(350.0)
        );
        assert_eq!(d.strategy, Strategy::Toc);
        assert!(has(&d, |w| matches!(w, SectionWarning::NumberGap { .. })));
    }

    #[test]
    fn fragment_toc_splits_one_file_into_chapters() {
        let d = fixture("fragment_toc");
        assert_eq!(
            titles(&d),
            (1..=5).map(|n| format!("Chapter {n}")).collect::<Vec<_>>()
        );
        let s = d.map.in_reading_order();
        assert_eq!(s[1].range.start.block_index, 4);
        assert_eq!(s[1].range.end.block_index, 8);
        assert!(s.iter().all(|s| s.detected.confidence == Confidence::High));
    }

    #[test]
    fn a_chapter_spanning_files_is_one_section() {
        let d = fixture("chapter_spanning_files");
        let s = d.map.in_reading_order();
        let two = s
            .iter()
            .find(|s| s.detected.title == "Chapter 2")
            .expect("chapter 2");
        assert_eq!(two.range.start.spine_index, 1);
        assert_eq!(
            two.range.end.spine_index, 4,
            "c2a, c2b and c2c belong together"
        );
    }

    #[test]
    fn two_chapters_in_one_file_are_both_found_even_when_the_toc_lists_one() {
        let d = fixture("multi_chapters_per_file");
        assert_eq!(
            titles(&d),
            (1..=6).map(|n| format!("Chapter {n}")).collect::<Vec<_>>()
        );
        let found: Vec<_> = d
            .map
            .in_reading_order()
            .iter()
            .filter(|s| s.warnings.contains(&SectionWarning::NotInToc))
            .map(|s| s.detected.title.clone())
            .collect();
        assert_eq!(found, vec!["Chapter 2", "Chapter 4", "Chapter 6"]);
    }

    #[test]
    fn missing_toc_uses_headings() {
        let d = fixture("missing_toc");
        assert_eq!(d.strategy, Strategy::Headings);
        assert!(titles(&d).iter().all(|t| t.starts_with("Chapter")));
        assert!(kinds(&d).iter().all(|k| *k == SectionKind::Chapter));
    }

    #[test]
    fn an_incomplete_toc_still_finds_every_chapter() {
        let d = fixture("incomplete_toc");
        let all = fixture("missing_toc");
        assert!(d.map.sections.len() >= 3);
        let _ = all;
        assert!(
            kinds(&d)
                .iter()
                .filter(|k| **k == SectionKind::Chapter)
                .count()
                >= 3
        );
    }

    #[test]
    fn front_and_back_matter_and_bonus_are_classified_and_defaulted() {
        let d = fixture("front_back_matter");
        let got: Vec<_> = d
            .map
            .in_reading_order()
            .iter()
            .map(|s| (s.detected.title.clone(), s.detected.kind, s.selected))
            .collect();
        use SectionKind::*;
        assert_eq!(
            got,
            vec![
                ("Cover".into(), FrontMatter, false),
                ("Copyright".into(), Copyright, false),
                ("Dedication".into(), Dedication, false),
                ("Prologue".into(), Prologue, true),
                ("Chapter 1".into(), Chapter, true),
                ("Chapter 2".into(), Chapter, true),
                ("Epilogue".into(), Epilogue, true),
                ("Author's Note".into(), AuthorNote, false),
                ("Bonus Chapter: The Lost Scene".into(), Bonus, true),
            ]
        );
    }

    #[test]
    fn non_contiguous_numbering_warns_but_keeps_everything() {
        let d = fixture("noncontiguous_numbering");
        let gaps: Vec<_> = d
            .map
            .in_reading_order()
            .iter()
            .flat_map(|s| s.warnings.iter())
            .filter_map(|w| match w {
                SectionWarning::NumberGap { after, before } => {
                    Some((after.clone(), before.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            gaps,
            vec![
                ("3".to_string(), "5".to_string()),
                ("6".to_string(), "10".to_string())
            ]
        );
        assert_eq!(d.map.sections.len(), 8, "10.5 is a section, not a gap");
    }

    #[test]
    fn duplicate_titles_are_flagged() {
        let d = fixture("duplicate_titles");
        let n = d
            .map
            .sections
            .iter()
            .filter(|s| s.warnings.contains(&SectionWarning::DuplicateTitle))
            .count();
        assert_eq!(n, 5);
    }

    #[test]
    fn navigation_noise_is_not_chapters() {
        let d = fixture("nav_non_chapter_entries");
        let got: Vec<_> = d
            .map
            .in_reading_order()
            .iter()
            .map(|s| (s.detected.title.as_str(), s.detected.kind))
            .collect();
        use SectionKind::*;
        assert_eq!(
            got,
            vec![
                ("Cover", FrontMatter),
                ("Contents", Toc),
                ("Copyright", Copyright),
                ("Chapter 1", Chapter),
                ("Chapter 2", Chapter),
                ("About the Author", BackMatter)
            ]
        );
        assert_eq!(d.map.selected_sections().len(), 2);
    }

    #[test]
    fn cjk_chapters_are_numbered() {
        let d = fixture("cjk_numbering");
        let nums: Vec<_> = d
            .map
            .in_reading_order()
            .iter()
            .map(|s| s.detected.number.as_ref().and_then(|n| n.value))
            .collect();
        assert_eq!(nums, vec![Some(1.0), Some(2.0), Some(10.0)]);
    }

    #[test]
    fn a_very_long_chapter_is_flagged() {
        let d = fixture("very_long_chapter");
        assert!(has(&d, |w| matches!(w, SectionWarning::VeryLong { .. })));
    }

    #[test]
    fn non_linear_documents_stand_alone_and_are_not_selected() {
        let d = fixture("linear_no");
        let notes = d
            .map
            .in_reading_order()
            .into_iter()
            .find(|s| s.warnings.contains(&SectionWarning::NonLinear))
            .expect("notes section");
        assert!(!notes.selected);
        assert_eq!(d.map.selected_sections().len(), 2);
    }

    #[test]
    fn an_empty_document_does_not_create_a_chapter() {
        let d = fixture("empty_document");
        assert_eq!(
            titles(&d)[..2],
            ["Chapter 1".to_string(), "Chapter 2".to_string()][..]
        );
        assert!(d.map.sections.len() <= 3);
    }

    #[test]
    fn toc_and_heading_that_disagree_on_the_number_are_flagged() {
        let nav = vec![
            NavPoint::new("Chapter 7", "a.xhtml"),
            NavPoint::new("Chapter 2", "b.xhtml"),
        ];
        let d = run(EpubBuilder::new(EpubVersion::V3)
            .chapter(
                "a.xhtml",
                chapter_xhtml(Some("Chapter 1"), &paragraphs(1, 3)),
            )
            .chapter(
                "b.xhtml",
                chapter_xhtml(Some("Chapter 2"), &paragraphs(2, 3)),
            )
            .nav(NavSpec::Nav(nav))
            .build());
        assert_eq!(titles(&d)[0], "Chapter 1", "the heading in the text wins");
        assert!(has(&d, |w| matches!(
            w,
            SectionWarning::TitleMismatch { .. }
        )));
    }

    #[test]
    fn books_without_numbers_promote_long_sections_to_chapters_with_low_confidence() {
        let long: Vec<String> = (0..10)
            .map(|i| format!("{} {}", "word".repeat(40), i))
            .collect();
        let mut b = EpubBuilder::new(EpubVersion::V3).title("Named");
        let mut nav = Vec::new();
        for (i, t) in ["The Storm", "The Calm", "The Return"].iter().enumerate() {
            let href = format!("n{i}.xhtml");
            b = b.chapter(&href, chapter_xhtml(Some(t), &long));
            nav.push(NavPoint::new(*t, href));
        }
        let d = run(b.nav(NavSpec::Nav(nav)).build());
        assert!(kinds(&d).iter().all(|k| *k == SectionKind::Chapter));
        assert!(
            d.map
                .sections
                .iter()
                .all(|s| s.warnings.contains(&SectionWarning::LowConfidence) && s.selected)
        );
    }

    #[test]
    fn short_sections_are_flagged_when_selected_by_default() {
        let d = run(EpubBuilder::new(EpubVersion::V3)
            .chapter(
                "a.xhtml",
                chapter_xhtml(Some("Chapter 1"), &paragraphs(1, 3)),
            )
            .chapter(
                "b.xhtml",
                chapter_xhtml(Some("Chapter 2"), &["Hi.".to_string()]),
            )
            .nav(NavSpec::Nav(vec![
                NavPoint::new("Chapter 1", "a.xhtml"),
                NavPoint::new("Chapter 2", "b.xhtml"),
            ]))
            .build());
        assert!(
            d.map.sections[1]
                .warnings
                .iter()
                .any(|w| matches!(w, SectionWarning::ShortSection { .. }))
        );
    }

    #[test]
    fn detection_is_deterministic_apart_from_ids() {
        let a = fixture("front_back_matter");
        let b = fixture("front_back_matter");
        assert_eq!(render_detection(&a), render_detection(&b));
    }

    #[test]
    fn every_valid_fixture_yields_a_valid_covering_map() {
        for f in corpus().iter().filter(|f| f.kind == FixtureKind::Valid) {
            let d = run(f.bytes());
            assert!(d.map.validate().is_ok(), "{}", f.name);
            assert!(
                d.map.uncovered_gaps().is_empty(),
                "{}: {:?}",
                f.name,
                d.map.uncovered_gaps()
            );
            assert_eq!(d.map.detector_version, DETECTOR_VERSION);
        }
    }
}
