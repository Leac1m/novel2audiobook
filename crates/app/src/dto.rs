//! Types that cross the IPC boundary. Every type derives `ts_rs::TS`; the generated
//! TypeScript lives in `apps/desktop/src/bindings/` and must never be edited by hand.

use n2a_core::{
    ChapterMap, ErrorCode, OverrideField, PreparedText, Section, SectionKind, SectionWarning,
    SelectionOp, TextItem, TextWarning,
};
use n2a_store::Book;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::library::LibraryError;

/// What the UI receives when a command fails (ERR-01/02/03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AppErrorDto {
    /// Stable SCREAMING_SNAKE identifier.
    pub code: String,
    /// Plain text for the user.
    pub message: String,
    /// Diagnostic text for the "details" disclosure and the log.
    pub detail: Option<String>,
    pub book_id: Option<String>,
    pub section_id: Option<String>,
    pub recoverable: bool,
}

impl AppErrorDto {
    pub fn new(code: ErrorCode, message: impl Into<String>, detail: Option<String>) -> Self {
        Self {
            code: code.as_str().to_string(),
            message: message.into(),
            detail,
            book_id: None,
            section_id: None,
            recoverable: code.recoverable(),
        }
    }

    pub fn not_implemented(what: &str) -> Self {
        Self {
            code: "NOT_IMPLEMENTED".into(),
            message: format!("{what} is not available yet."),
            detail: None,
            book_id: None,
            section_id: None,
            recoverable: true,
        }
    }

    pub fn with_book(mut self, id: impl ToString) -> Self {
        self.book_id = Some(id.to_string());
        self
    }
}

fn friendly(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::EpubInvalidArchive => "This file is not a valid EPUB.",
        ErrorCode::EpubUnsafePath => "This EPUB contains unsafe file paths, so it was not opened.",
        ErrorCode::EpubTooLarge => {
            "This EPUB is unusually large or highly compressed, so it was not opened."
        }
        ErrorCode::EpubNoPackage => "This EPUB is missing its book description (package) file.",
        ErrorCode::EpubParseFailed => "This EPUB could not be read.",
        ErrorCode::EpubSourceMissing => "The EPUB file could not be found.",
        ErrorCode::BookNotFound => "That book is not in the library.",
        ErrorCode::SectionNotFound => "That section no longer exists.",
        ErrorCode::ChapterEditInvalid => "That change is not possible.",
        ErrorCode::DatabaseError => "The library could not be read or saved.",
        ErrorCode::OutputNotWritable => "A file could not be written.",
        _ => "Something went wrong.",
    }
}

impl From<LibraryError> for AppErrorDto {
    fn from(e: LibraryError) -> Self {
        let code = match &e {
            LibraryError::Store(s) => s.code(),
            LibraryError::Epub(x) => x.code(),
            LibraryError::Edit(x) => x.code(),
            LibraryError::Invalid(_) => ErrorCode::ChapterEditInvalid,
            LibraryError::Io(_) => ErrorCode::OutputNotWritable,
        };
        let message = match &e {
            // Edit errors already read as plain sentences.
            LibraryError::Edit(x) => x.to_string(),
            _ => friendly(code).to_string(),
        };
        AppErrorDto::new(code, message, Some(e.to_string()))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct BookDto {
    pub id: String,
    pub title: String,
    pub authors: Vec<String>,
    pub language: Option<String>,
    pub epub_version: String,
    pub source_filename: String,
    /// Absolute path of the stored cover image, if the book has one.
    pub cover_path: Option<String>,
    /// A folder chosen for this book only; `None` means the default folder is used.
    pub output_root: Option<String>,
    pub imported_at: f64,
}

impl BookDto {
    pub fn from_book(b: &Book, cover_path: Option<String>) -> Self {
        Self {
            id: b.id.to_string(),
            title: b.title.clone(),
            authors: b.authors.clone(),
            language: b.language.clone(),
            epub_version: b.epub_version.clone(),
            source_filename: b.source_filename.clone(),
            cover_path,
            output_root: b
                .output_root
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            imported_at: b.imported_at as f64,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ImportResultDto {
    pub book: BookDto,
    pub already_present: bool,
}

/// Mirror of `SectionKind` (the core crate does not depend on ts-rs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum SectionKindDto {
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

impl From<SectionKind> for SectionKindDto {
    fn from(k: SectionKind) -> Self {
        serde_json::to_value(k)
            .ok()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or(SectionKindDto::Unknown)
    }
}

impl From<SectionKindDto> for SectionKind {
    fn from(k: SectionKindDto) -> Self {
        serde_json::to_value(k)
            .ok()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or(SectionKind::Unknown)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PosDto {
    pub spine_index: u32,
    pub block_index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct WarningDto {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SectionDto {
    pub id: String,
    pub order: u32,
    pub start: PosDto,
    pub end: PosDto,
    /// Effective values (an edit wins over detection).
    pub title: String,
    pub number: Option<String>,
    pub kind: SectionKindDto,
    pub kind_label: String,
    pub selected: bool,
    pub edited: bool,
    pub detected_title: String,
    pub confidence: String,
    pub evidence: Vec<String>,
    pub warnings: Vec<WarningDto>,
    /// Characters of text the engine would speak (without the spoken title).
    pub chars: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ChapterMapDto {
    pub book_id: String,
    pub sections: Vec<SectionDto>,
    pub detector_version: u32,
    pub linearizer_version: u32,
    pub user_modified: bool,
    /// For example "Chapter 3 → Chapter 7 (5 sections)".
    pub selection_summary: String,
    /// Plain-language notes, such as boundaries that had to be re-found.
    pub notes: Vec<String>,
    /// False when the output order differs from the order in the book.
    pub reading_order: bool,
}

pub fn warning_dto(w: &SectionWarning) -> WarningDto {
    let (code, message) = match w {
        SectionWarning::UnresolvedBoundary => (
            "UNRESOLVED_BOUNDARY",
            "This section's start could not be found again after an update.".to_string(),
        ),
        SectionWarning::NumberGap { after, before } => (
            "NUMBER_GAP",
            format!("Numbering jumps from {after} to {before}."),
        ),
        SectionWarning::DuplicateTitle => (
            "DUPLICATE_TITLE",
            "Another section has the same title.".to_string(),
        ),
        SectionWarning::DuplicateNumber => (
            "DUPLICATE_NUMBER",
            "Another chapter has the same number.".to_string(),
        ),
        SectionWarning::LowConfidence => (
            "LOW_CONFIDENCE",
            "The app is unsure about this section; please check it.".to_string(),
        ),
        SectionWarning::ShortSection { chars } => (
            "SHORT_SECTION",
            format!("Very little text ({chars} characters)."),
        ),
        SectionWarning::VeryLong { chars } => (
            "VERY_LONG",
            format!("Very long ({chars} characters); it may be several chapters."),
        ),
        SectionWarning::TitleMismatch { toc, heading } => (
            "TITLE_MISMATCH",
            format!("The contents says \"{toc}\" but the text says \"{heading}\"."),
        ),
        SectionWarning::NotInToc => (
            "NOT_IN_TOC",
            "Found in the text but not listed in the book's contents.".to_string(),
        ),
        SectionWarning::NonLinear => (
            "NON_LINEAR",
            "Not part of the book's main reading order.".to_string(),
        ),
        SectionWarning::Other(s) => ("OTHER", s.clone()),
    };
    WarningDto {
        code: code.into(),
        message,
    }
}

pub fn section_dto(s: &Section) -> SectionDto {
    SectionDto {
        id: s.id.to_string(),
        order: s.order,
        start: PosDto {
            spine_index: s.range.start.spine_index,
            block_index: s.range.start.block_index,
        },
        end: PosDto {
            spine_index: s.range.end.spine_index,
            block_index: s.range.end.block_index,
        },
        title: s.title().to_string(),
        number: s.number().map(|n| n.label.clone()),
        kind: s.kind().into(),
        kind_label: s.kind().label().to_string(),
        selected: s.selected,
        edited: s.is_edited(),
        detected_title: s.detected.title.clone(),
        confidence: format!("{:?}", s.detected.confidence).to_lowercase(),
        evidence: s
            .detected
            .evidence
            .iter()
            .map(|e| format!("{e:?}"))
            .collect(),
        warnings: s.warnings.iter().map(warning_dto).collect(),
        chars: 0,
    }
}

pub fn chapter_map_dto(m: &ChapterMap, notes: Vec<String>) -> ChapterMapDto {
    ChapterMapDto {
        book_id: m.book_id.to_string(),
        sections: m.in_output_order().into_iter().map(section_dto).collect(),
        detector_version: m.detector_version,
        linearizer_version: m.linearizer_version,
        user_modified: m.user_modified,
        selection_summary: m.selection_summary().to_string(),
        notes,
        reading_order: {
            let mut by_pos: Vec<_> = m.sections.iter().collect();
            by_pos.sort_by_key(|s| (s.range.start.spine_index, s.range.start.block_index));
            by_pos
                .iter()
                .map(|s| s.id)
                .eq(m.in_output_order().iter().map(|s| s.id))
        },
    }
}

/// A user correction to the chapter map.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[ts(export)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChapterEditDto {
    SetTitle {
        section_id: String,
        title: String,
    },
    SetNumber {
        section_id: String,
        number: String,
    },
    SetKind {
        section_id: String,
        kind: SectionKindDto,
    },
    ClearOverride {
        section_id: String,
        field: OverrideFieldDto,
    },
    Split {
        section_id: String,
        at: PosDto,
    },
    Merge {
        first: String,
        second: String,
    },
    MoveBoundary {
        section_id: String,
        to: PosDto,
    },
    Reorder {
        section_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum OverrideFieldDto {
    Title,
    Number,
    Kind,
    All,
}

impl From<OverrideFieldDto> for OverrideField {
    fn from(f: OverrideFieldDto) -> Self {
        match f {
            OverrideFieldDto::Title => OverrideField::Title,
            OverrideFieldDto::Number => OverrideField::Number,
            OverrideFieldDto::Kind => OverrideField::Kind,
            OverrideFieldDto::All => OverrideField::All,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[ts(export)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SelectionOpDto {
    All,
    None,
    Invert,
    Range {
        from_order: u32,
        to_order: u32,
    },
    Toggle {
        section_ids: Vec<String>,
    },
    ByKind {
        kind: SectionKindDto,
        selected: bool,
    },
}

impl SelectionOpDto {
    pub fn to_op(&self) -> Result<SelectionOp, AppErrorDto> {
        Ok(match self {
            SelectionOpDto::All => SelectionOp::All,
            SelectionOpDto::None => SelectionOp::None,
            SelectionOpDto::Invert => SelectionOp::Invert,
            SelectionOpDto::Range {
                from_order,
                to_order,
            } => SelectionOp::Range {
                from_order: *from_order,
                to_order: *to_order,
            },
            SelectionOpDto::Toggle { section_ids } => SelectionOp::Toggle(
                section_ids
                    .iter()
                    .map(|s| parse_section(s))
                    .collect::<Result<_, _>>()?,
            ),
            SelectionOpDto::ByKind { kind, selected } => {
                SelectionOp::ByKind((*kind).into(), *selected)
            }
        })
    }
}

pub fn parse_section(s: &str) -> Result<n2a_core::SectionId, AppErrorDto> {
    n2a_core::SectionId::parse(s).ok_or_else(|| {
        AppErrorDto::new(
            ErrorCode::SectionNotFound,
            friendly(ErrorCode::SectionNotFound),
            Some(format!("bad section id {s:?}")),
        )
    })
}

pub fn parse_book(s: &str) -> Result<n2a_core::BookId, AppErrorDto> {
    n2a_core::BookId::parse(s).ok_or_else(|| {
        AppErrorDto::new(
            ErrorCode::BookNotFound,
            friendly(ErrorCode::BookNotFound),
            Some(format!("bad book id {s:?}")),
        )
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
#[serde(tag = "type", content = "text", rename_all = "snake_case")]
pub enum TextItemDto {
    Title(String),
    Paragraph(String),
    SceneBreak,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct PreparedTextDto {
    pub cleaner_version: u32,
    pub items: Vec<TextItemDto>,
    pub char_count: u32,
    pub warnings: Vec<String>,
}

impl From<&PreparedText> for PreparedTextDto {
    fn from(t: &PreparedText) -> Self {
        Self {
            cleaner_version: t.cleaner_version,
            items: t
                .items
                .iter()
                .map(|i| match i {
                    TextItem::Title(x) => TextItemDto::Title(x.clone()),
                    TextItem::Paragraph(x) => TextItemDto::Paragraph(x.clone()),
                    TextItem::SceneBreak => TextItemDto::SceneBreak,
                })
                .collect(),
            char_count: t.char_count as u32,
            warnings: t
                .warnings
                .iter()
                .map(|w| {
                    match w {
                        TextWarning::Empty => "There is no readable text in this section.",
                        TextWarning::VeryShort => "This section has very little text.",
                        TextWarning::VeryLong => "This section is very long.",
                    }
                    .to_string()
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_mirror_covers_every_core_kind_both_ways() {
        for k in SectionKind::ALL {
            let d: SectionKindDto = k.into();
            assert_eq!(SectionKind::from(d), k);
            assert_ne!(format!("{d:?}"), "", "{k:?}");
        }
        assert_eq!(
            SectionKindDto::from(SectionKind::AuthorNote),
            SectionKindDto::AuthorNote
        );
    }
}

/// A section's prepared text plus where each paragraph came from, for the boundary editor.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SectionPreviewDto {
    pub text: PreparedTextDto,
    /// One entry per item of `text.items`: the source block of a paragraph, else none.
    pub anchors: Vec<Option<PosDto>>,
    /// The section before this one in the book, if any (the target of "merge with previous").
    pub previous_section_id: Option<String>,
    pub title: String,
}
