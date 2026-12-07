//! Sections: one contiguous slice of the book that becomes one audio file.

use serde::{Deserialize, Serialize};

use crate::ids::SectionId;
use crate::kind::SectionKind;
use crate::number::ChapterNumber;
use crate::pos::ContentRange;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// Why the detector proposed a value. Shown in the review UI so decisions can be checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "detail", rename_all = "snake_case")]
pub enum Evidence {
    TocEntry,
    Heading,
    SpineStart,
    Pattern(String),
    /// Created by the user splitting another section.
    UserSplit,
}

/// What the detector proposed. Never changed by user edits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Detected {
    pub title: String,
    pub number: Option<ChapterNumber>,
    pub kind: SectionKind,
    pub confidence: Confidence,
    pub evidence: Vec<Evidence>,
    pub toc_label: Option<String>,
    pub heading_text: Option<String>,
}

impl Detected {
    pub fn new(title: impl Into<String>, kind: SectionKind) -> Self {
        Self {
            title: title.into(),
            number: None,
            kind,
            confidence: Confidence::Medium,
            evidence: vec![],
            toc_label: None,
            heading_text: None,
        }
    }
}

/// User corrections. Each field is applied over the detected value when set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Overrides {
    pub title: Option<String>,
    pub number: Option<ChapterNumber>,
    pub kind: Option<SectionKind>,
}

impl Overrides {
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.number.is_none() && self.kind.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "detail", rename_all = "snake_case")]
pub enum SectionWarning {
    /// A stored boundary could not be re-resolved after the linearizer changed.
    UnresolvedBoundary,
    /// The number jumps from `after` to `before` with values missing in between.
    NumberGap {
        after: String,
        before: String,
    },
    DuplicateTitle,
    DuplicateNumber,
    LowConfidence,
    /// Very little text (the character count is given).
    ShortSection {
        chars: u32,
    },
    /// Far longer than a typical chapter; may be several chapters merged.
    VeryLong {
        chars: u32,
    },
    /// The contents label and the heading in the text name different chapter numbers.
    TitleMismatch {
        toc: String,
        heading: String,
    },
    /// Found from the text, not listed in the book's contents.
    NotInToc,
    /// The spine item is marked `linear="no"`.
    NonLinear,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: SectionId,
    /// Output and synthesis order; may differ from reading order.
    pub order: u32,
    pub range: ContentRange,
    pub start_fingerprint: String,
    pub detected: Detected,
    pub overrides: Overrides,
    pub selected: bool,
    pub warnings: Vec<SectionWarning>,
}

impl Section {
    /// A section whose selection follows the default for its detected kind.
    pub fn new(order: u32, range: ContentRange, detected: Detected) -> Self {
        let selected = detected.kind.default_included();
        Self {
            id: SectionId::new(),
            order,
            range,
            start_fingerprint: String::new(),
            detected,
            overrides: Overrides::default(),
            selected,
            warnings: vec![],
        }
    }

    /// Effective title: the override if set, else the detected one.
    pub fn title(&self) -> &str {
        self.overrides
            .title
            .as_deref()
            .unwrap_or(&self.detected.title)
    }

    pub fn number(&self) -> Option<&ChapterNumber> {
        self.overrides
            .number
            .as_ref()
            .or(self.detected.number.as_ref())
    }

    pub fn kind(&self) -> SectionKind {
        self.overrides.kind.unwrap_or(self.detected.kind)
    }

    /// True when any value differs from detection (the UI shows an "edited" marker).
    pub fn is_edited(&self) -> bool {
        !self.overrides.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pos::ContentPos;

    fn section() -> Section {
        let mut d = Detected::new("The Start", SectionKind::Chapter);
        d.number = ChapterNumber::parse("1");
        Section::new(
            0,
            ContentRange::new(ContentPos::new(0, 0), ContentPos::new(0, 5)),
            d,
        )
    }

    #[test]
    fn effective_values_prefer_overrides() {
        let mut s = section();
        assert_eq!((s.title(), s.kind()), ("The Start", SectionKind::Chapter));
        assert!(!s.is_edited());
        s.overrides.title = Some("A Better Title".into());
        s.overrides.kind = Some(SectionKind::Prologue);
        s.overrides.number = ChapterNumber::parse("IX");
        assert_eq!(s.title(), "A Better Title");
        assert_eq!(s.kind(), SectionKind::Prologue);
        assert_eq!(s.number().and_then(|n| n.value), Some(9.0));
        assert!(s.is_edited());
        assert_eq!(
            s.detected.title, "The Start",
            "detected values are untouched"
        );
    }

    #[test]
    fn default_selection_follows_the_detected_kind() {
        assert!(section().selected);
        let s = Section::new(
            1,
            ContentRange::new(ContentPos::new(0, 0), ContentPos::new(0, 1)),
            Detected::new("Copyright", SectionKind::Copyright),
        );
        assert!(!s.selected);
    }
}
