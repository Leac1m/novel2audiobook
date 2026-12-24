//! Pronunciation (ADR-024): a per-book list of written forms and the spellings the voice
//! reads instead, plus suggestions for the Chinese (pinyin) names a book uses.
//!
//! The author's text is never changed: [`Lexicon::speak`] makes a spoken copy of the
//! prepared text just before synthesis.

pub mod lexicon;
pub mod pinyin;
pub mod suggest;

pub use lexicon::{Lexicon, LexiconError, LexiconMatch, MAX_ENTRY_CHARS, Pronunciation};
pub use suggest::{SUGGESTER_VERSION, Suggestion, suggest_pronunciations};
