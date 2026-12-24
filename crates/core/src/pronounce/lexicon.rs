//! A book's pronunciation list: written forms and the spellings the voice reads instead.
//!
//! The author's text is never changed. [`Lexicon::speak`] derives the *spoken* copy of a
//! [`PreparedText`] just before synthesis, and [`Lexicon::matches`] gives the preview the
//! same matches so it can mark them (ADR-024).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::text::{PreparedText, TextItem};

/// Longest written or spoken form, in characters.
pub const MAX_ENTRY_CHARS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pronunciation {
    /// What the book says, matched as whole words and case-sensitively (`Long Chen`).
    pub written: String,
    /// What the voice reads instead (`Loong Chun`).
    pub spoken: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LexiconError {
    #[error("the written form is empty")]
    EmptyWritten,
    #[error("the spoken form of \"{0}\" is empty")]
    EmptySpoken(String),
    #[error("\"{0}\" is longer than {MAX_ENTRY_CHARS} characters")]
    TooLong(String),
    #[error("\"{0}\" contains a line break or control character")]
    ControlCharacter(String),
    #[error("\"{0}\" must start and end with a letter or digit")]
    NotAWord(String),
    #[error("\"{0}\" is listed twice")]
    Duplicate(String),
}

/// A match of one entry in a piece of text, in byte offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexiconMatch {
    pub start: usize,
    pub end: usize,
    /// Index into [`Lexicon::entries`].
    pub entry: usize,
}

/// A validated pronunciation list. Matching is whole-word, case-sensitive, leftmost, and the
/// longest written form wins (`Long Chen` before `Long`). Replacements are not re-scanned.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lexicon {
    entries: Vec<Pronunciation>,
    /// Entry indexes by first character, longest written form first.
    by_first: HashMap<char, Vec<usize>>,
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
}

fn validate_form(s: &str, owner: &str) -> Result<(), LexiconError> {
    if s.chars().count() > MAX_ENTRY_CHARS {
        return Err(LexiconError::TooLong(owner.to_string()));
    }
    if s.chars().any(char::is_control) {
        return Err(LexiconError::ControlCharacter(owner.to_string()));
    }
    Ok(())
}

impl Lexicon {
    /// Validate and index the entries. Surrounding whitespace is trimmed.
    pub fn new(entries: Vec<Pronunciation>) -> Result<Self, LexiconError> {
        let mut clean: Vec<Pronunciation> = Vec::with_capacity(entries.len());
        for e in entries {
            let written = e.written.trim().to_string();
            let spoken = e.spoken.trim().to_string();
            if written.is_empty() {
                return Err(LexiconError::EmptyWritten);
            }
            validate_form(&written, &written)?;
            validate_form(&spoken, &written)?;
            if spoken.is_empty() {
                return Err(LexiconError::EmptySpoken(written));
            }
            let first = written.chars().next().is_some_and(is_word_char);
            let last = written.chars().next_back().is_some_and(is_word_char);
            if !first || !last {
                return Err(LexiconError::NotAWord(written));
            }
            if clean.iter().any(|c| c.written == written) {
                return Err(LexiconError::Duplicate(written));
            }
            clean.push(Pronunciation { written, spoken });
        }
        let mut by_first: HashMap<char, Vec<usize>> = HashMap::new();
        for (i, e) in clean.iter().enumerate() {
            if let Some(c) = e.written.chars().next() {
                by_first.entry(c).or_default().push(i);
            }
        }
        for list in by_first.values_mut() {
            list.sort_by(|&a, &b| {
                clean[b]
                    .written
                    .len()
                    .cmp(&clean[a].written.len())
                    .then_with(|| clean[a].written.cmp(&clean[b].written))
            });
        }
        Ok(Self {
            entries: clean,
            by_first,
        })
    }

    pub fn entries(&self) -> &[Pronunciation] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every match in `text`, in order and never overlapping.
    pub fn matches(&self, text: &str) -> Vec<LexiconMatch> {
        let mut out = Vec::new();
        if self.entries.is_empty() {
            return out;
        }
        let mut prev: Option<char> = None;
        let mut skip_until = 0;
        for (i, c) in text.char_indices() {
            let at_word_start = prev.is_none_or(|p| !is_word_char(p));
            prev = Some(c);
            if i < skip_until || !at_word_start {
                continue;
            }
            let Some(candidates) = self.by_first.get(&c) else {
                continue;
            };
            for &idx in candidates {
                let written = &self.entries[idx].written;
                if !text[i..].starts_with(written.as_str()) {
                    continue;
                }
                let end = i + written.len();
                let ends_word = text[end..].chars().next().is_none_or(|n| !is_word_char(n));
                if ends_word {
                    out.push(LexiconMatch {
                        start: i,
                        end,
                        entry: idx,
                    });
                    skip_until = end;
                    break;
                }
            }
        }
        out
    }

    /// `text` with every match replaced by its spoken form.
    pub fn speak_str(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for m in self.matches(text) {
            out.push_str(&text[last..m.start]);
            out.push_str(&self.entries[m.entry].spoken);
            last = m.end;
        }
        out.push_str(&text[last..]);
        out
    }

    /// The spoken copy of a prepared text: what the TTS engine receives. The author's text is
    /// untouched; titles and paragraphs are respoken, scene breaks kept.
    pub fn speak(&self, text: &PreparedText) -> PreparedText {
        if self.entries.is_empty() {
            return text.clone();
        }
        let items = text
            .items
            .iter()
            .map(|item| match item {
                TextItem::Title(t) => TextItem::Title(self.speak_str(t)),
                TextItem::Paragraph(t) => TextItem::Paragraph(self.speak_str(t)),
                TextItem::SceneBreak => TextItem::SceneBreak,
            })
            .collect();
        PreparedText::new(text.cleaner_version, items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::text_hash;

    fn lex(pairs: &[(&str, &str)]) -> Lexicon {
        Lexicon::new(
            pairs
                .iter()
                .map(|(w, s)| Pronunciation {
                    written: (*w).into(),
                    spoken: (*s).into(),
                })
                .collect(),
        )
        .unwrap()
    }

    #[test]
    fn replaces_whole_words_case_sensitively() {
        let l = lex(&[("Long Chen", "Loong Chun"), ("Qi", "Chee"), ("qi", "chee")]);
        assert_eq!(
            l.speak_str("“Long Chen’s qi!” Long ago, Qilin met Long Chen."),
            "“Loong Chun’s chee!” Long ago, Qilin met Loong Chun."
        );
        assert_eq!(l.speak_str("QI and LONG CHEN"), "QI and LONG CHEN");
    }

    #[test]
    fn longest_written_form_wins() {
        let l = lex(&[
            ("Long", "Loong"),
            ("Long Chen", "Loong Chun"),
            ("Mrs. Long", "Mrs. Loong"),
        ]);
        assert_eq!(
            l.speak_str("Mrs. Long saw Long Chen and Long."),
            "Mrs. Loong saw Loong Chun and Loong."
        );
    }

    #[test]
    fn replacements_are_not_rescanned() {
        let l = lex(&[("Li", "Lee Li"), ("Lee", "X")]);
        assert_eq!(l.speak_str("Li"), "Lee Li");
    }

    #[test]
    fn matches_respect_unicode_word_boundaries() {
        let l = lex(&[("Chen", "Chun")]);
        assert_eq!(
            l.speak_str("Chené Chen-er éChen Chen"),
            "Chené Chun-er éChen Chun"
        );
    }

    #[test]
    fn matches_report_byte_offsets() {
        let l = lex(&[("Li Hao", "Lee How")]);
        let m = l.matches("“Li Hao”");
        assert_eq!(m.len(), 1);
        assert_eq!(&"“Li Hao”"[m[0].start..m[0].end], "Li Hao");
    }

    #[test]
    fn rejects_bad_entries() {
        let p = |w: &str, s: &str| Pronunciation {
            written: w.into(),
            spoken: s.into(),
        };
        assert_eq!(
            Lexicon::new(vec![p(" ", "x")]),
            Err(LexiconError::EmptyWritten)
        );
        assert!(matches!(
            Lexicon::new(vec![p("Li", " ")]),
            Err(LexiconError::EmptySpoken(_))
        ));
        assert!(matches!(
            Lexicon::new(vec![p("Li\n", "x\ny")]),
            Err(LexiconError::ControlCharacter(_))
        ));
        assert!(matches!(
            Lexicon::new(vec![p("“Li", "Lee")]),
            Err(LexiconError::NotAWord(_))
        ));
        assert!(matches!(
            Lexicon::new(vec![p("Li", "Lee"), p(" Li ", "Lie")]),
            Err(LexiconError::Duplicate(_))
        ));
        assert!(matches!(
            Lexicon::new(vec![p(&"a".repeat(101), "x")]),
            Err(LexiconError::TooLong(_))
        ));
    }

    #[test]
    fn speak_keeps_structure_and_changes_the_hash_only_when_it_matches() {
        let text = PreparedText::new(
            1,
            vec![
                TextItem::Title("Chapter 1: Long Chen".into()),
                TextItem::Paragraph("Long Chen woke.".into()),
                TextItem::SceneBreak,
                TextItem::Paragraph("Nothing here.".into()),
            ],
        );
        let l = lex(&[("Long Chen", "Loong Chun")]);
        let spoken = l.speak(&text);
        assert_eq!(
            spoken.items[0],
            TextItem::Title("Chapter 1: Loong Chun".into())
        );
        assert_eq!(spoken.items[2], TextItem::SceneBreak);
        assert_ne!(text_hash(&spoken, "p"), text_hash(&text, "p"));

        let unrelated = lex(&[("Zhou", "Joh")]);
        assert_eq!(
            text_hash(&unrelated.speak(&text), "p"),
            text_hash(&text, "p")
        );
        assert_eq!(Lexicon::default().speak(&text), text);
    }
}
