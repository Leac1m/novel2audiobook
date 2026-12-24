//! Stable error codes shared by every crate and surfaced to the UI as `AppErrorDto.code`.
//! Codes are SCREAMING_SNAKE strings and must never be renamed once released.

use serde::{Deserialize, Serialize};

/// How a failure affects a running job (architecture §8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    /// Fails one chapter; the job continues with the next.
    Chapter,
    /// Blocks one book; the queue continues with the next book.
    Book,
    /// The environment is broken; the queue pauses until the user fixes it.
    Runtime,
    /// Not job related: a rejected request or a bad edit. Nothing is running.
    Request,
}

macro_rules! error_codes {
    ($($variant:ident => ($code:literal, $class:ident)),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
        pub enum ErrorCode { $($variant),+ }

        impl ErrorCode {
            pub const ALL: &'static [ErrorCode] = &[$(ErrorCode::$variant),+];

            /// The stable wire string.
            pub fn as_str(self) -> &'static str {
                match self { $(ErrorCode::$variant => $code),+ }
            }

            pub fn failure_class(self) -> FailureClass {
                match self { $(ErrorCode::$variant => FailureClass::$class),+ }
            }

            pub fn from_code(s: &str) -> Option<ErrorCode> {
                match s { $($code => Some(ErrorCode::$variant),)+ _ => None }
            }
        }
    };
}

error_codes! {
    // EPUB import
    EpubInvalidArchive => ("EPUB_INVALID_ARCHIVE", Book),
    EpubUnsafePath => ("EPUB_UNSAFE_PATH", Book),
    EpubTooLarge => ("EPUB_TOO_LARGE", Book),
    EpubNoPackage => ("EPUB_NO_PACKAGE", Book),
    EpubParseFailed => ("EPUB_PARSE_FAILED", Book),
    EpubSourceMissing => ("EPUB_SOURCE_MISSING", Book),
    // Library and chapter map
    BookNotFound => ("BOOK_NOT_FOUND", Request),
    BookDuplicate => ("BOOK_DUPLICATE", Request),
    SectionNotFound => ("SECTION_NOT_FOUND", Request),
    ChapterEditInvalid => ("CHAPTER_EDIT_INVALID", Request),
    SelectionEmpty => ("SELECTION_EMPTY", Request),
    // TTS
    PiperMissing => ("PIPER_MISSING", Runtime),
    PiperCrashed => ("PIPER_CRASHED", Chapter),
    VoiceMissing => ("VOICE_MISSING", Runtime),
    VoiceIncompatible => ("VOICE_INCOMPATIBLE", Runtime),
    TextRejected => ("TEXT_REJECTED", Chapter),
    TextEmpty => ("TEXT_EMPTY", Chapter),
    // Audio
    FfmpegMissing => ("FFMPEG_MISSING", Runtime),
    FfmpegFailed => ("FFMPEG_FAILED", Chapter),
    AudioValidationFailed => ("AUDIO_VALIDATION_FAILED", Chapter),
    M4bBuildFailed => ("M4B_BUILD_FAILED", Book),
    // Disk and output
    DiskFull => ("DISK_FULL", Runtime),
    OutputNotWritable => ("OUTPUT_NOT_WRITABLE", Book),
    PathTooLong => ("PATH_TOO_LONG", Book),
    // Downloads
    DownloadFailed => ("DOWNLOAD_FAILED", Request),
    ChecksumMismatch => ("CHECKSUM_MISMATCH", Request),
    // App updates
    UpdateFailed => ("UPDATE_FAILED", Request),
    // Jobs
    JobNotFound => ("JOB_NOT_FOUND", Request),
    JobInvalidState => ("JOB_INVALID_STATE", Request),
    Cancelled => ("CANCELLED", Request),
    // Infrastructure
    DatabaseError => ("DATABASE_ERROR", Runtime),
    Internal => ("INTERNAL", Request),
}

impl ErrorCode {
    /// True when work can carry on without the user repairing the environment:
    /// chapter-level and request-level failures.
    pub fn recoverable(self) -> bool {
        matches!(
            self.failure_class(),
            FailureClass::Chapter | FailureClass::Request
        )
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn codes_are_unique_screaming_snake_and_round_trip() {
        let mut seen = HashSet::new();
        for &c in ErrorCode::ALL {
            let s = c.as_str();
            assert!(seen.insert(s), "duplicate {s}");
            assert!(
                s.chars()
                    .all(|ch| ch.is_ascii_uppercase() || ch == '_' || ch.is_ascii_digit())
            );
            assert_eq!(ErrorCode::from_code(s), Some(c));
            assert_eq!(serde_json::to_string(&c).expect("json"), format!("\"{s}\""));
        }
        assert_eq!(ErrorCode::from_code("NOPE"), None);
    }

    #[test]
    fn classification_follows_the_failure_policy() {
        assert_eq!(
            ErrorCode::PiperCrashed.failure_class(),
            FailureClass::Chapter
        );
        assert_eq!(
            ErrorCode::EpubInvalidArchive.failure_class(),
            FailureClass::Book
        );
        for c in [
            ErrorCode::PiperMissing,
            ErrorCode::FfmpegMissing,
            ErrorCode::VoiceMissing,
            ErrorCode::DiskFull,
        ] {
            assert_eq!(c.failure_class(), FailureClass::Runtime, "{c}");
            assert!(!c.recoverable());
        }
        assert!(ErrorCode::PiperCrashed.recoverable());
        assert!(ErrorCode::ChapterEditInvalid.recoverable());
        assert!(!ErrorCode::EpubSourceMissing.recoverable());
    }
}
