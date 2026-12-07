//! Prepared text (ADR-021): the single structure the preview shows and the TTS engine reads.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Below this many characters a section is flagged as very short.
pub const VERY_SHORT_CHARS: usize = 200;
/// Above this many characters a section is flagged as very long.
pub const VERY_LONG_CHARS: usize = 150_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "text", rename_all = "snake_case")]
pub enum TextItem {
    Title(String),
    Paragraph(String),
    SceneBreak,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextWarning {
    /// Nothing speakable: the section is skipped, never sent to TTS as an empty request.
    Empty,
    VeryShort,
    VeryLong,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedText {
    pub cleaner_version: u32,
    pub items: Vec<TextItem>,
    /// Characters in titles and paragraphs.
    pub char_count: usize,
    pub warnings: Vec<TextWarning>,
}

impl PreparedText {
    /// Build from items, computing the character count and warnings.
    pub fn new(cleaner_version: u32, items: Vec<TextItem>) -> Self {
        let char_count = items
            .iter()
            .map(|i| match i {
                TextItem::Title(t) | TextItem::Paragraph(t) => t.chars().count(),
                TextItem::SceneBreak => 0,
            })
            .sum();
        let mut warnings = Vec::new();
        if char_count == 0 {
            warnings.push(TextWarning::Empty);
        } else if char_count < VERY_SHORT_CHARS {
            warnings.push(TextWarning::VeryShort);
        } else if char_count > VERY_LONG_CHARS {
            warnings.push(TextWarning::VeryLong);
        }
        Self {
            cleaner_version,
            items,
            char_count,
            warnings,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.char_count == 0
    }
}

/// Identifies the audio a section should have: `sha256` over the cleaner version, every item
/// (length-prefixed, so boundaries are unambiguous) and the TTS profile hash.
pub fn text_hash(text: &PreparedText, tts_profile_hash: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"n2a-text-v1\0");
    h.update(text.cleaner_version.to_le_bytes());
    for item in &text.items {
        let (tag, body): (u8, &str) = match item {
            TextItem::Title(t) => (1, t),
            TextItem::Paragraph(t) => (2, t),
            TextItem::SceneBreak => (3, ""),
        };
        h.update([tag]);
        h.update((body.len() as u64).to_le_bytes());
        h.update(body.as_bytes());
    }
    h.update((tts_profile_hash.len() as u64).to_le_bytes());
    h.update(tts_profile_hash.as_bytes());
    hex::encode(h.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> TextItem {
        TextItem::Paragraph(s.into())
    }

    #[test]
    fn counts_characters_not_bytes() {
        let t = PreparedText::new(
            1,
            vec![
                TextItem::Title("第一章".into()),
                p("héllo"),
                TextItem::SceneBreak,
            ],
        );
        assert_eq!(t.char_count, 3 + 5);
    }

    #[test]
    fn warnings_follow_the_thresholds() {
        assert_eq!(
            PreparedText::new(1, vec![]).warnings,
            vec![TextWarning::Empty]
        );
        assert_eq!(
            PreparedText::new(1, vec![TextItem::SceneBreak]).warnings,
            vec![TextWarning::Empty]
        );
        assert_eq!(
            PreparedText::new(1, vec![p("short")]).warnings,
            vec![TextWarning::VeryShort]
        );
        assert!(
            PreparedText::new(1, vec![p(&"a".repeat(VERY_SHORT_CHARS))])
                .warnings
                .is_empty()
        );
        assert_eq!(
            PreparedText::new(1, vec![p(&"a".repeat(VERY_LONG_CHARS + 1))]).warnings,
            vec![TextWarning::VeryLong]
        );
        assert!(PreparedText::new(1, vec![]).is_empty());
    }

    #[test]
    fn hash_is_stable() {
        let t = PreparedText::new(1, vec![TextItem::Title("T".into()), p("body")]);
        // Pinned: a change here means every existing chapter would be treated as stale.
        assert_eq!(text_hash(&t, "voice-a"), text_hash(&t.clone(), "voice-a"));
        assert_eq!(text_hash(&t, "voice-a").len(), 64);
        assert_eq!(
            text_hash(&t, "voice-a"),
            "05f08a11449eb806c0ffb829eb8582968ffc7dfbf1adec6261d404bae888580a".to_string(),
            "update this value only if the hashing scheme is intentionally versioned"
        );
    }

    #[test]
    fn hash_changes_with_every_input() {
        let base = PreparedText::new(1, vec![p("a"), p("b")]);
        let h = text_hash(&base, "x");
        assert_ne!(h, text_hash(&base, "y"), "profile");
        assert_ne!(
            h,
            text_hash(&PreparedText::new(2, base.items.clone()), "x"),
            "cleaner version"
        );
        assert_ne!(
            h,
            text_hash(&PreparedText::new(1, vec![p("a"), p("c")]), "x"),
            "text"
        );
        assert_ne!(
            h,
            text_hash(&PreparedText::new(1, vec![p("b"), p("a")]), "x"),
            "order"
        );
        assert_ne!(
            h,
            text_hash(
                &PreparedText::new(1, vec![TextItem::Title("a".into()), p("b")]),
                "x"
            ),
            "kind"
        );
    }

    #[test]
    fn item_boundaries_are_unambiguous() {
        let one = PreparedText::new(1, vec![p("ab")]);
        let two = PreparedText::new(1, vec![p("a"), p("b")]);
        assert_ne!(text_hash(&one, ""), text_hash(&two, ""));
    }
}
