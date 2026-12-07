//! Text preparation (architecture §5.6): a section's block range becomes [`PreparedText`], the
//! one structure that both the preview and the TTS engine consume (ADR-021).
//!
//! The cleaner touches whitespace and spacing only. It never changes a letter, a word or a
//! punctuation character. Bump [`CLEANER_VERSION`] whenever its output changes.

use n2a_core::{ContentRange, PreparedText, TextItem};
use unicode_normalization::UnicodeNormalization;

use crate::detector::is_heading;
use crate::linearize::{BlockKind, BookContent};

/// Version of the cleanup rules. Part of every text hash, so a change re-queues audio.
pub const CLEANER_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrepareOptions {
    /// Speak the section title first and drop a leading heading that repeats it (ADR-014).
    pub announce_title: bool,
}

impl Default for PrepareOptions {
    fn default() -> Self {
        Self {
            announce_title: true,
        }
    }
}

/// Characters removed outright. Zero-width joiners and non-joiners are kept because scripts
/// such as Persian and the Indic scripts need them.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200B}' | '\u{2060}' | '\u{FEFF}' | '\u{00AD}')
}

fn is_exotic_space(c: char) -> bool {
    c != ' ' && c != '\n' && (c.is_whitespace() && c != '\n' || c == '\u{180E}')
}

const NO_SPACE_BEFORE: &[char] = &[',', '.', ';', ':', '!', '?', ')', ']', '”', '’'];
const NO_SPACE_AFTER: &[char] = &['(', '[', '“', '‘'];

/// Clean one block's text. Line breaks (`\n`) are kept; every other whitespace run becomes
/// one space.
pub fn clean_text(raw: &str) -> String {
    let nfc: String = raw.nfc().filter(|c| !is_invisible(*c)).collect();
    let mut lines: Vec<String> = Vec::new();
    for line in nfc.split('\n') {
        let mut out = String::with_capacity(line.len());
        let mut pending_space = false;
        for c in line.chars() {
            if c == ' ' || c == '\t' || c == '\r' || is_exotic_space(c) {
                pending_space = true;
                continue;
            }
            if pending_space && !out.is_empty() {
                let prev = out.chars().last().unwrap_or(' ');
                if !NO_SPACE_BEFORE.contains(&c) && !NO_SPACE_AFTER.contains(&prev) {
                    out.push(' ');
                }
            }
            pending_space = false;
            out.push(c);
        }
        lines.push(out);
    }
    // Empty lines (from stray breaks) are dropped; the rest are joined by one line break.
    lines
        .into_iter()
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn alnum(s: &str) -> String {
    s.nfc()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Prepare the text of one section. `title` is the section's effective title.
pub fn prepare_text(
    content: &BookContent,
    range: ContentRange,
    title: &str,
    opts: PrepareOptions,
) -> PreparedText {
    let mut blocks: Vec<_> = content.blocks_in(range).map(|(_, b)| b).collect();

    // Drop leading headings that merely repeat the title, so it is not read twice.
    let title = clean_text(title).replace('\n', " ");
    let title_key = alnum(&title);
    if opts.announce_title && !title_key.is_empty() {
        let mut dropped = 0;
        while dropped < 3 {
            let Some(first) = blocks.first() else { break };
            if first.kind == BlockKind::SceneBreak && dropped == 0 {
                break;
            }
            let key = alnum(&first.text_raw);
            let repeats = !key.is_empty()
                && title_key.contains(&key)
                && (is_heading(first) || (dropped == 0 && key == title_key));
            if !repeats {
                break;
            }
            blocks.remove(0);
            dropped += 1;
        }
    }

    let mut items: Vec<TextItem> = Vec::new();
    if opts.announce_title && !title.is_empty() {
        items.push(TextItem::Title(title));
    }
    for b in blocks {
        match b.kind {
            BlockKind::SceneBreak => {
                if !matches!(
                    items.last(),
                    None | Some(TextItem::SceneBreak | TextItem::Title(_))
                ) {
                    items.push(TextItem::SceneBreak);
                }
            }
            BlockKind::Text => {
                let t = clean_text(&b.text_raw);
                if !t.is_empty() {
                    items.push(TextItem::Paragraph(t));
                }
            }
        }
    }
    while matches!(items.last(), Some(TextItem::SceneBreak)) {
        items.pop();
    }
    PreparedText::new(CLEANER_VERSION, items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Epub, Navigation, detect};
    use n2a_core::{BookId, ContentPos, TextWarning};
    use n2a_testkit::{FixtureKind, corpus};

    #[test]
    fn whitespace_is_collapsed_and_exotic_spaces_become_spaces() {
        assert_eq!(clean_text("  a \t b\u{a0}\u{a0}c\u{2003}d  "), "a b c d");
        assert_eq!(clean_text("a\r\nb"), "a\nb");
        assert_eq!(clean_text("a  \n  b\n\n\nc"), "a\nb\nc");
        assert_eq!(clean_text("   "), "");
    }

    #[test]
    fn invisible_characters_are_removed_but_joiners_are_kept() {
        assert_eq!(
            clean_text("co\u{ad}op\u{200b}er\u{2060}ate\u{feff}"),
            "cooperate"
        );
        assert_eq!(clean_text("می\u{200c}خواهم"), "می\u{200c}خواهم");
    }

    #[test]
    fn spacing_around_punctuation_is_tidied_without_changing_it() {
        assert_eq!(clean_text("Hello , world !"), "Hello, world!");
        assert_eq!(
            clean_text("( hello ) [ x ] ; y : z ?"),
            "(hello) [x]; y: z?"
        );
        assert_eq!(clean_text("“ Hi , ” she said ."), "“Hi,” she said.");
        assert_eq!(clean_text("‘ Hi ’ ."), "‘Hi’.");
        assert_eq!(
            clean_text("don't - stop"),
            "don't - stop",
            "dashes and ASCII quotes are left alone"
        );
    }

    #[test]
    fn composition_is_normalised_to_nfc() {
        assert_eq!(clean_text("Cafe\u{301}"), "Caf\u{e9}");
    }

    #[test]
    fn cleaning_is_idempotent() {
        for s in [
            "a , b",
            "  x\u{a0}y  ",
            "( a )",
            "Cafe\u{301} \n z",
            "“ q ”",
        ] {
            let once = clean_text(s);
            assert_eq!(clean_text(&once), once, "{s:?}");
        }
    }

    fn book(name: &str) -> (BookContent, n2a_core::ChapterMap) {
        let bytes = corpus()
            .into_iter()
            .find(|f| f.name == name)
            .expect("fixture")
            .bytes();
        let mut e = Epub::from_bytes(bytes).expect("open");
        let c = BookContent::from_epub(&mut e);
        let n = Navigation::from_epub(&mut e, &c);
        let m = detect(BookId::new(), &c, &n).expect("map").map;
        (c, m)
    }

    fn words(s: &str) -> String {
        alnum(s)
    }

    #[test]
    fn the_title_is_spoken_once_and_the_repeated_heading_is_dropped() {
        let (c, m) = book("epub3_basic");
        let s = &m.in_reading_order()[0];
        let t = prepare_text(&c, s.range, s.title(), PrepareOptions::default());
        assert_eq!(t.items[0], TextItem::Title(s.title().to_string()));
        let repeats = t
            .items
            .iter()
            .filter(|i| matches!(i, TextItem::Paragraph(p) if words(p) == words(s.title())))
            .count();
        assert_eq!(repeats, 0);
        let off = prepare_text(
            &c,
            s.range,
            s.title(),
            PrepareOptions {
                announce_title: false,
            },
        );
        assert!(!matches!(off.items[0], TextItem::Title(_)));
        assert!(
            off.items.len() > t.items.len() - 1,
            "with announcing off the heading stays as text"
        );
    }

    #[test]
    fn a_split_heading_is_dropped_when_it_adds_up_to_the_title() {
        let l = crate::linearize::linearize_html(
            "<body><h2>Chapter 4</h2><h3>The Long Road</h3><p>Body text here.</p></body>",
        );
        let doc = crate::linearize::SpineDoc {
            spine_index: 0,
            path: "a".into(),
            linear: true,
            title: None,
            blocks: l.blocks,
            id_map: l.id_map,
        };
        let c = BookContent {
            linearizer_version: 1,
            docs: vec![doc],
            warnings: vec![],
        };
        let r = ContentRange::new(ContentPos::new(0, 0), c.end());
        let t = prepare_text(&c, r, "Chapter 4: The Long Road", PrepareOptions::default());
        assert_eq!(
            t.items,
            vec![
                TextItem::Title("Chapter 4: The Long Road".into()),
                TextItem::Paragraph("Body text here.".into())
            ]
        );
        let t = prepare_text(&c, r, "My Own Title", PrepareOptions::default());
        assert_eq!(t.items.len(), 4, "an unrelated heading is kept");
    }

    #[test]
    fn scene_breaks_collapse_and_edges_are_dropped() {
        let l = crate::linearize::linearize_html(
            "<body><hr/><p>One.</p><hr/><p>***</p><hr/><p>Two.</p><hr/></body>",
        );
        let doc = crate::linearize::SpineDoc {
            spine_index: 0,
            path: "a".into(),
            linear: true,
            title: None,
            blocks: l.blocks,
            id_map: l.id_map,
        };
        let c = BookContent {
            linearizer_version: 1,
            docs: vec![doc],
            warnings: vec![],
        };
        let t = prepare_text(
            &c,
            ContentRange::new(ContentPos::new(0, 0), c.end()),
            "",
            PrepareOptions::default(),
        );
        assert_eq!(
            t.items,
            vec![
                TextItem::Paragraph("One.".into()),
                TextItem::SceneBreak,
                TextItem::Paragraph("Two.".into())
            ]
        );
    }

    #[test]
    fn empty_sections_are_flagged_and_never_look_speakable() {
        let (c, m) = book("empty_document");
        let r = ContentRange::new(ContentPos::new(1, 0), ContentPos::new(2, 0));
        let t = prepare_text(&c, r, "", PrepareOptions::default());
        assert!(t.is_empty() && t.warnings.contains(&TextWarning::Empty));
        let _ = m;
    }

    #[test]
    fn unusual_paragraphs_are_cleaned() {
        let (c, m) = book("unusual_paragraphs");
        let s = &m.in_reading_order()[0];
        let t = prepare_text(&c, s.range, s.title(), PrepareOptions::default());
        let paras: Vec<&str> = t
            .items
            .iter()
            .filter_map(|i| {
                if let TextItem::Paragraph(p) = i {
                    Some(p.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert!(paras.contains(&"Nested div paragraph with emphasis and bold."));
        assert!(paras.contains(&"Line one\nLine two\nLine three"));
        assert!(
            paras.contains(&"Entities: café & crème — \"quoted\" text."),
            "{paras:?}"
        );
        assert!(t.items.contains(&TextItem::SceneBreak));
        assert!(paras.contains(&"Tab separated and multiple spaces."));
    }

    #[test]
    fn no_narrative_is_dropped_and_none_is_duplicated_across_sections() {
        for f in corpus().iter().filter(|f| f.kind == FixtureKind::Valid) {
            let (c, m) = book(f.name);
            let expected: String = c
                .positions()
                .filter(|(_, b)| b.kind == BlockKind::Text)
                .map(|(_, b)| alnum(&b.text_raw))
                .collect();
            let got: String = m
                .in_reading_order()
                .iter()
                .flat_map(|s| {
                    prepare_text(
                        &c,
                        s.range,
                        s.title(),
                        PrepareOptions {
                            announce_title: false,
                        },
                    )
                    .items
                })
                .filter_map(|i| {
                    if let TextItem::Paragraph(p) = i {
                        Some(alnum(&p))
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(
                got, expected,
                "{}: every word appears exactly once, in order",
                f.name
            );
        }
    }

    #[test]
    fn with_titles_on_only_repeated_headings_disappear() {
        for f in corpus().iter().filter(|f| f.kind == FixtureKind::Valid) {
            let (c, m) = book(f.name);
            let total: usize = c
                .positions()
                .filter(|(_, b)| b.kind == BlockKind::Text)
                .count();
            let kept: usize = m
                .in_reading_order()
                .iter()
                .map(|s| {
                    prepare_text(&c, s.range, s.title(), PrepareOptions::default())
                        .items
                        .iter()
                        .filter(|i| matches!(i, TextItem::Paragraph(_)))
                        .count()
                })
                .sum();
            assert!(
                kept <= total && total - kept <= m.sections.len() * 3,
                "{}: {kept}/{total}",
                f.name
            );
        }
    }

    #[test]
    fn preparation_is_deterministic_and_hash_stable() {
        let (c, m) = book("front_back_matter");
        let s = &m.in_reading_order()[4];
        let a = prepare_text(&c, s.range, s.title(), PrepareOptions::default());
        let b = prepare_text(&c, s.range, s.title(), PrepareOptions::default());
        assert_eq!(a, b);
        assert_eq!(a.cleaner_version, CLEANER_VERSION);
        assert_eq!(n2a_core::text_hash(&a, "p"), n2a_core::text_hash(&b, "p"));
    }
}
