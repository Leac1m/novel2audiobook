//! FFmpeg/FFprobe location, WAV handling, encoding, probing and the M4B builder. Rule: depends on n2a-core and n2a-fetch only.

pub mod encode;
pub mod error;
pub mod ffmpeg;
pub mod m4b;
pub mod managed;
pub mod probe;
mod run;
pub mod wav;

pub use encode::{ChapterAudio, ChapterEncode, Preset, Tags, produce_chapter, promote};
pub use error::{AudioError, Result};
pub use ffmpeg::{Ffmpeg, Origin, locate};
pub use m4b::{M4bChapter, M4bRequest, M4bResult, build_m4b};
pub use n2a_fetch::CancelToken;
pub use probe::{ProbeInfo, probe};
pub use wav::WavWriter;
