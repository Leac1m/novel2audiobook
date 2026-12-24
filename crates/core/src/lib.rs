//! Pure domain types and operations: content positions, sections and the chapter map,
//! selection, prepared text, pronunciation, output naming and error codes.
//!
//! Rule: no IO, no process spawning, no SQLite. Every other crate may depend on this one.

pub mod chapter_map;
pub mod error;
pub mod ids;
pub mod kind;
pub mod naming;
pub mod number;
pub mod pos;
pub mod pronounce;
pub mod section;
pub mod selection;
pub mod states;
pub mod text;

pub use chapter_map::{ChapterMap, EditError, OverrideField, ValidationError};
pub use error::{ErrorCode, FailureClass};
pub use ids::{BookId, BuildId, JobId, SectionId};
pub use kind::SectionKind;
pub use number::ChapterNumber;
pub use pos::{ContentPos, ContentRange};
pub use pronounce::{Lexicon, LexiconError, Pronunciation, Suggestion, suggest_pronunciations};
pub use section::{Confidence, Detected, Evidence, Overrides, Section, SectionWarning};
pub use selection::{SelectionOp, SelectionSummary};
pub use states::{BuildStatus, ItemStatus, JobStatus};
pub use text::{PreparedText, TextItem, TextWarning, text_hash};
