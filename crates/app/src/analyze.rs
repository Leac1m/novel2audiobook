//! Read-only analysis of an EPUB: metadata, structure, the detected chapter map and prepared
//! text and pronunciation suggestions. This is what `n2a inspect`, `n2a chapters`, `n2a text`
//! and `n2a pronounce` print, and what the UI's
//! import step will call through the same functions.

use std::fmt::Write;
use std::path::Path;

use n2a_core::{BookId, ChapterMap, Section, SectionWarning, TextItem};
use n2a_epub::{
    BookContent, Detection, Epub, EpubError, NavWarning, Navigation, PrepareOptions, Strategy,
    detect, prepare_text,
};
use serde::Serialize;

/// Everything derived from one EPUB file.
pub struct BookAnalysis {
    pub epub: Epub<std::io::BufReader<std::fs::File>>,
    pub content: BookContent,
    pub nav: Navigation,
    pub detection: Detection,
}

#[derive(Debug, thiserror::Error)]
pub enum AnalyzeError {
    #[error("{0}")]
    Epub(String),
    #[error("{0}")]
    Map(String),
}

impl From<EpubError> for AnalyzeError {
    fn from(e: EpubError) -> Self {
        AnalyzeError::Epub(e.to_string())
    }
}

pub fn analyze_path(path: &Path) -> Result<BookAnalysis, AnalyzeError> {
    let mut epub = Epub::from_path(path)?;
    let content = BookContent::from_epub(&mut epub);
    let nav = Navigation::from_epub(&mut epub, &content);
    let detection =
        detect(BookId::new(), &content, &nav).map_err(|e| AnalyzeError::Map(e.to_string()))?;
    Ok(BookAnalysis {
        epub,
        content,
        nav,
        detection,
    })
}

#[derive(Debug, Serialize)]
pub struct InspectReport {
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub language: Option<String>,
    pub epub_version: &'static str,
    pub series: Option<String>,
    pub has_cover: bool,
    pub spine_documents: usize,
    pub blocks: usize,
    pub nav_source: String,
    pub nav_entries: Vec<NavLine>,
    pub strategy: String,
    pub detector_version: u32,
    pub linearizer_version: u32,
    pub sections: Vec<SectionLine>,
    pub notes: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct NavLine {
    pub depth: u32,
    pub title: String,
    pub href: String,
    pub position: Option<(u32, u32)>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct SectionLine {
    pub order: u32,
    pub selected: bool,
    pub kind: String,
    pub number: Option<String>,
    pub title: String,
    pub start: (u32, u32),
    pub end: (u32, u32),
    pub confidence: String,
    pub evidence: Vec<String>,
    pub warnings: Vec<String>,
}

fn warn_text(w: &SectionWarning) -> String {
    match w {
        SectionWarning::UnresolvedBoundary => "boundary could not be re-resolved".into(),
        SectionWarning::NumberGap { after, before } => {
            format!("numbering jumps from {after} to {before}")
        }
        SectionWarning::DuplicateTitle => "duplicate title".into(),
        SectionWarning::DuplicateNumber => "duplicate chapter number".into(),
        SectionWarning::LowConfidence => "low confidence".into(),
        SectionWarning::ShortSection { chars } => format!("very little text ({chars} characters)"),
        SectionWarning::VeryLong { chars } => {
            format!("very long ({chars} characters); may be several chapters")
        }
        SectionWarning::TitleMismatch { toc, heading } => {
            format!("contents says \"{toc}\" but the text says \"{heading}\"")
        }
        SectionWarning::NotInToc => "not listed in the contents".into(),
        SectionWarning::NonLinear => "not part of the main reading order".into(),
        SectionWarning::Other(s) => s.clone(),
    }
}

pub fn section_line(s: &Section) -> SectionLine {
    SectionLine {
        order: s.order,
        selected: s.selected,
        kind: s.kind().label().to_string(),
        number: s.number().map(|n| n.label.clone()),
        title: s.title().to_string(),
        start: (s.range.start.spine_index, s.range.start.block_index),
        end: (s.range.end.spine_index, s.range.end.block_index),
        confidence: format!("{:?}", s.detected.confidence).to_lowercase(),
        evidence: s
            .detected
            .evidence
            .iter()
            .map(|e| format!("{e:?}"))
            .collect(),
        warnings: s.warnings.iter().map(warn_text).collect(),
    }
}

pub fn inspect_report(a: &mut BookAnalysis) -> InspectReport {
    let has_cover = a.epub.cover().is_some();
    let m = &a.epub.package.metadata;
    let strategy = match a.detection.strategy {
        Strategy::Toc => "contents",
        Strategy::Headings => "headings",
        Strategy::SpineDocuments => "one section per document",
    };
    InspectReport {
        title: m.title.clone(),
        authors: m.authors(),
        language: m.language.clone(),
        epub_version: a.epub.package.version.as_str(),
        series: m.series.as_ref().map(|s| match &s.index {
            Some(i) => format!("{} #{i}", s.name),
            None => s.name.clone(),
        }),
        has_cover,
        spine_documents: a.content.docs.len(),
        blocks: a.content.block_count(),
        nav_source: format!("{:?}", a.nav.source).to_lowercase(),
        nav_entries: a
            .nav
            .entries
            .iter()
            .map(|e| NavLine {
                depth: e.depth,
                title: e.title.clone(),
                href: e.href.clone(),
                position: e.pos.map(|p| (p.spine_index, p.block_index)),
                warnings: e
                    .warnings
                    .iter()
                    .map(|w| match w {
                        NavWarning::OutOfSpine => "points outside the book".to_string(),
                        NavWarning::MissingId => {
                            "target not found; points at the start of the file".to_string()
                        }
                        NavWarning::Backwards => "goes backwards in reading order".to_string(),
                    })
                    .collect(),
            })
            .collect(),
        strategy: strategy.to_string(),
        detector_version: a.detection.map.detector_version,
        linearizer_version: a.detection.map.linearizer_version,
        sections: a
            .detection
            .map
            .in_output_order()
            .into_iter()
            .map(section_line)
            .collect(),
        notes: a
            .detection
            .warnings
            .iter()
            .chain(a.content.warnings.iter())
            .chain(a.epub.package.warnings.iter())
            .cloned()
            .collect(),
    }
}

/// Human-readable `inspect` output.
pub fn render_inspect(r: &InspectReport) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "Title:      {}", r.title.as_deref().unwrap_or("(none)"));
    let _ = writeln!(
        o,
        "Author:     {}",
        if r.authors.is_empty() {
            "(none)".to_string()
        } else {
            r.authors.join(", ")
        }
    );
    let _ = writeln!(
        o,
        "Language:   {}",
        r.language.as_deref().unwrap_or("(unknown)")
    );
    if let Some(s) = &r.series {
        let _ = writeln!(o, "Series:     {s}");
    }
    let _ = writeln!(
        o,
        "EPUB:       {}  cover: {}",
        r.epub_version,
        if r.has_cover { "yes" } else { "no" }
    );
    let _ = writeln!(
        o,
        "Content:    {} documents, {} blocks",
        r.spine_documents, r.blocks
    );
    let _ = writeln!(
        o,
        "Contents:   {} ({} entries)",
        r.nav_source,
        r.nav_entries.len()
    );
    for e in r.nav_entries.iter().take(60) {
        let pos = e
            .position
            .map(|(s, b)| format!("{s}:{b}"))
            .unwrap_or_else(|| "-".into());
        let _ = writeln!(
            o,
            "  {}{}  [{pos}]{}",
            "  ".repeat(e.depth as usize),
            e.title,
            if e.warnings.is_empty() {
                String::new()
            } else {
                format!("  ! {}", e.warnings.join("; "))
            }
        );
    }
    if r.nav_entries.len() > 60 {
        let _ = writeln!(o, "  … {} more", r.nav_entries.len() - 60);
    }
    let _ = writeln!(
        o,
        "Detection:  by {} (detector v{}, linearizer v{})",
        r.strategy, r.detector_version, r.linearizer_version
    );
    o.push_str(&render_chapters(&r.sections));
    for n in &r.notes {
        let _ = writeln!(o, "note: {n}");
    }
    o
}

/// The chapter table with warnings under each row.
pub fn render_chapters(sections: &[SectionLine]) -> String {
    let mut o = String::new();
    let _ = writeln!(
        o,
        "{:>4}  {:3}  {:<12} {:>7}  Title",
        "#", "Use", "Kind", "Number"
    );
    for s in sections {
        let _ = writeln!(
            o,
            "{:>4}  {:3}  {:<12} {:>7}  {}",
            s.order + 1,
            if s.selected { "[x]" } else { "[ ]" },
            s.kind,
            s.number.as_deref().unwrap_or("-"),
            s.title
        );
        for w in &s.warnings {
            let _ = writeln!(o, "{:>35}! {w}", "");
        }
    }
    o
}

/// Pronunciation suggestions for the book's Chinese names (ADR-024), from the prepared text
/// of every section in the chapter map, most used first.
pub fn pronunciation_suggestions(a: &BookAnalysis) -> Vec<n2a_core::Suggestion> {
    let mut texts: Vec<String> = Vec::new();
    for s in a.detection.map.in_output_order() {
        let t = prepare_text(
            &a.content,
            s.range,
            s.title(),
            PrepareOptions {
                announce_title: false,
            },
        );
        for item in t.items {
            match item {
                TextItem::Title(x) | TextItem::Paragraph(x) => texts.push(x),
                TextItem::SceneBreak => {}
            }
        }
    }
    n2a_core::suggest_pronunciations(&texts)
}

/// Render suggestions as a table: uses, written form, spoken form.
pub fn render_suggestions(s: &[n2a_core::Suggestion]) -> String {
    let mut o = String::new();
    let width = s
        .iter()
        .map(|x| x.written.chars().count())
        .max()
        .unwrap_or(0)
        .max(7);
    let _ = writeln!(o, "{:>6}  {:<width$}  Spoken as", "Uses", "Written");
    for x in s {
        let _ = writeln!(
            o,
            "{:>6}  {:<width$}  {}",
            x.occurrences, x.written, x.spoken
        );
    }
    let _ = writeln!(o, "\n{} suggestions", s.len());
    o
}

/// The prepared text and title of the section at `order` (1-based as printed by `chapters`).
pub fn prepared_section(
    a: &BookAnalysis,
    order_one_based: usize,
    announce_title: bool,
) -> Option<(String, n2a_core::PreparedText)> {
    let s = a
        .detection
        .map
        .in_output_order()
        .into_iter()
        .nth(order_one_based.checked_sub(1)?)?;
    let t = prepare_text(
        &a.content,
        s.range,
        s.title(),
        PrepareOptions { announce_title },
    );
    Some((s.title().to_string(), t))
}

/// Prepared text for the section at `order` (1-based as printed by `chapters`), rendered the
/// way the preview shows it.
pub fn render_section_text(
    a: &BookAnalysis,
    order_one_based: usize,
    announce_title: bool,
) -> Option<String> {
    let map: &ChapterMap = &a.detection.map;
    let s = map
        .in_output_order()
        .into_iter()
        .nth(order_one_based.checked_sub(1)?)?;
    let t = prepare_text(
        &a.content,
        s.range,
        s.title(),
        PrepareOptions { announce_title },
    );
    let mut o = String::new();
    for item in &t.items {
        match item {
            TextItem::Title(x) => {
                let _ = writeln!(o, "# {x}\n");
            }
            TextItem::Paragraph(x) => {
                let _ = writeln!(o, "{x}\n");
            }
            TextItem::SceneBreak => {
                let _ = writeln!(o, "* * *\n");
            }
        }
    }
    let _ = writeln!(
        o,
        "-- {} characters, cleaner v{}{}",
        t.char_count,
        t.cleaner_version,
        if t.warnings.is_empty() {
            String::new()
        } else {
            format!(", warnings: {:?}", t.warnings)
        }
    );
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use n2a_testkit::corpus;

    fn write(name: &str, dir: &Path) -> std::path::PathBuf {
        let f = corpus()
            .into_iter()
            .find(|f| f.name == name)
            .expect("fixture");
        let p = dir.join(format!("{name}.epub"));
        std::fs::write(&p, f.bytes()).expect("write");
        p
    }

    #[test]
    fn inspect_reports_metadata_structure_and_sections() {
        let dir = tempfile::tempdir().expect("dir");
        let mut a = analyze_path(&write("front_back_matter", dir.path())).expect("analyze");
        let r = inspect_report(&mut a);
        assert_eq!(r.title.as_deref(), Some("Matter"));
        assert_eq!(r.sections.len(), 9);
        assert_eq!(r.strategy, "contents");
        let text = render_inspect(&r);
        assert!(text.contains("Title:      Matter"));
        assert!(text.contains("Prologue"));
        assert!(
            serde_json::to_string(&r)
                .expect("json")
                .contains("\"detector_version\"")
        );
    }

    #[test]
    fn chapters_table_lists_warnings() {
        let dir = tempfile::tempdir().expect("dir");
        let mut a = analyze_path(&write("noncontiguous_numbering", dir.path())).expect("analyze");
        let table = render_chapters(&inspect_report(&mut a).sections);
        assert!(table.contains("numbering jumps from 3 to 5"), "{table}");
    }

    #[test]
    fn section_text_prints_the_prepared_text() {
        let dir = tempfile::tempdir().expect("dir");
        let a = analyze_path(&write("epub3_basic", dir.path())).expect("analyze");
        let t = render_section_text(&a, 1, true).expect("section");
        assert!(t.starts_with("# Chapter 1"), "{t}");
        assert!(render_section_text(&a, 0, true).is_none());
        assert!(render_section_text(&a, 99, true).is_none());
    }

    #[test]
    fn suggests_pronunciations_from_the_whole_book() {
        use n2a_testkit::epub::chapter_xhtml;
        use n2a_testkit::{EpubBuilder, EpubVersion};
        let dir = tempfile::tempdir().expect("dir");
        let paras = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        let bytes = EpubBuilder::new(EpubVersion::V3)
            .title("Names")
            .chapter(
                "c1.xhtml",
                chapter_xhtml(
                    Some("Chapter 1: Long Chen"),
                    &paras(&["Long Chen met Zhou Yaoyang.", "It took a long time."]),
                ),
            )
            .chapter(
                "c2.xhtml",
                chapter_xhtml(
                    Some("Chapter 2"),
                    &paras(&[
                        "Zhou Yaoyang fled from Long Chen.",
                        "His qi was weak; qi is life.",
                    ]),
                ),
            )
            .build();
        let p = dir.path().join("names.epub");
        std::fs::write(&p, bytes).expect("write");
        let s = pronunciation_suggestions(&analyze_path(&p).expect("analyze"));
        let get = |w: &str| s.iter().find(|x| x.written == w).map(|x| x.spoken.as_str());
        assert_eq!(get("Long Chen"), Some("Loong Chun"));
        assert_eq!(get("Zhou Yaoyang"), Some("Joh Yau-yahng"));
        assert_eq!(get("qi"), Some("chee"));
        let table = render_suggestions(&s);
        assert!(table.contains("Loong Chun"), "{table}");
    }

    #[test]
    fn broken_books_report_a_readable_error() {
        let dir = tempfile::tempdir().expect("dir");
        let Err(e) = analyze_path(&write("not_a_zip", dir.path())) else {
            panic!("must fail")
        };
        assert!(!e.to_string().is_empty());
        assert!(analyze_path(&dir.path().join("missing.epub")).is_err());
    }
}
