//! Section kinds and default inclusion (ADR-015).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionKind {
    Chapter,
    Prologue,
    Interlude,
    Epilogue,
    Afterword,
    AuthorNote,
    Bonus,
    FrontMatter,
    Toc,
    Copyright,
    Dedication,
    BackMatter,
    Unknown,
}

impl SectionKind {
    pub const ALL: [SectionKind; 13] = [
        SectionKind::Chapter,
        SectionKind::Prologue,
        SectionKind::Interlude,
        SectionKind::Epilogue,
        SectionKind::Afterword,
        SectionKind::AuthorNote,
        SectionKind::Bonus,
        SectionKind::FrontMatter,
        SectionKind::Toc,
        SectionKind::Copyright,
        SectionKind::Dedication,
        SectionKind::BackMatter,
        SectionKind::Unknown,
    ];

    /// Whether sections of this kind are selected for conversion by default.
    pub fn default_included(self) -> bool {
        matches!(
            self,
            SectionKind::Chapter
                | SectionKind::Prologue
                | SectionKind::Interlude
                | SectionKind::Epilogue
                | SectionKind::Afterword
                | SectionKind::Bonus
        )
    }

    /// Plain user-facing name.
    pub fn label(self) -> &'static str {
        match self {
            SectionKind::Chapter => "Chapter",
            SectionKind::Prologue => "Prologue",
            SectionKind::Interlude => "Interlude",
            SectionKind::Epilogue => "Epilogue",
            SectionKind::Afterword => "Afterword",
            SectionKind::AuthorNote => "Author's note",
            SectionKind::Bonus => "Bonus",
            SectionKind::FrontMatter => "Front matter",
            SectionKind::Toc => "Contents",
            SectionKind::Copyright => "Copyright",
            SectionKind::Dedication => "Dedication",
            SectionKind::BackMatter => "Back matter",
            SectionKind::Unknown => "Unknown",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_inclusion_matches_adr_015() {
        let included: Vec<_> = SectionKind::ALL
            .iter()
            .copied()
            .filter(|k| k.default_included())
            .collect();
        assert_eq!(
            included,
            vec![
                SectionKind::Chapter,
                SectionKind::Prologue,
                SectionKind::Interlude,
                SectionKind::Epilogue,
                SectionKind::Afterword,
                SectionKind::Bonus,
            ]
        );
        for k in [
            SectionKind::FrontMatter,
            SectionKind::Toc,
            SectionKind::Copyright,
            SectionKind::Dedication,
            SectionKind::BackMatter,
            SectionKind::AuthorNote,
            SectionKind::Unknown,
        ] {
            assert!(!k.default_included(), "{k:?}");
        }
    }

    #[test]
    fn all_lists_every_kind_once() {
        let mut seen = std::collections::HashSet::new();
        for k in SectionKind::ALL {
            assert!(seen.insert(k));
            assert!(!k.label().is_empty());
        }
    }

    #[test]
    fn serializes_as_snake_case() {
        assert_eq!(
            serde_json::to_string(&SectionKind::AuthorNote).expect("json"),
            "\"author_note\""
        );
    }
}
