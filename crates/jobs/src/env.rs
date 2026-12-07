//! What the engine needs from the outside world. Real implementations live in `n2a-app`;
//! tests supply fakes, so the state machine and failure policy run without Piper or FFmpeg.

use std::path::PathBuf;
use std::sync::Arc;

use n2a_audio::{CancelToken, ChapterAudio, Ffmpeg, Preset, Tags};
use n2a_core::{BookId, JobId, JobStatus, PreparedText, SectionId};
use n2a_tts::{SpeechSettings, TtsEngine, VoiceRef};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::pipeline::{PipelineError, RenderJob, render_chapter};

/// The voice and speech settings a job was enqueued with (the "snapshot", architecture §8.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobProfile {
    pub voice: VoiceRef,
    pub speech: SpeechSettings,
}

impl JobProfile {
    /// A stable hash of everything that changes how a chapter sounds.
    pub fn hash(&self) -> String {
        use sha2::{Digest, Sha256};
        let json = serde_json::to_string(self).unwrap_or_default();
        Sha256::digest(json.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

pub fn preset_from_name(name: &str) -> Preset {
    match name {
        "high" => Preset::HIGH,
        // `custom:<mp3 kbit/s>:<aac kbit/s>`
        n if n.starts_with("custom:") => {
            let mut it = n.split(':').skip(1).map(|v| v.parse::<u32>().ok());
            match (it.next().flatten(), it.next().flatten()) {
                (Some(mp3_kbps), Some(aac_kbps)) => Preset {
                    mp3_kbps: mp3_kbps.clamp(32, 320),
                    aac_kbps: aac_kbps.clamp(32, 320),
                },
                _ => Preset::STANDARD,
            }
        }
        _ => Preset::STANDARD,
    }
}

#[cfg(test)]
mod preset_tests {
    use super::*;

    #[test]
    fn presets_parse_and_custom_is_clamped() {
        assert_eq!(preset_from_name("standard"), Preset::STANDARD);
        assert_eq!(preset_from_name("high"), Preset::HIGH);
        let c = preset_from_name("custom:96:80");
        assert_eq!((c.mp3_kbps, c.aac_kbps), (96, 80));
        let c = preset_from_name("custom:9999:1");
        assert_eq!((c.mp3_kbps, c.aac_kbps), (320, 32));
        assert_eq!(preset_from_name("custom:x"), Preset::STANDARD);
    }
}

/// One chapter to turn into files.
pub struct RenderRequest {
    pub voice: VoiceRef,
    pub text: PreparedText,
    pub speech: SpeechSettings,
    pub preset: Preset,
    pub tags: Tags,
    pub wav: PathBuf,
    pub mp3: PathBuf,
    pub m4a: PathBuf,
    pub tmp_dir: PathBuf,
    pub id: String,
    pub overwrite: bool,
}

pub trait Renderer: Send + Sync {
    fn render(
        &self,
        req: &RenderRequest,
        cancel: &CancelToken,
    ) -> Result<ChapterAudio, PipelineError>;
}

/// The real thing: a TTS engine and FFmpeg.
pub struct PipelineRenderer {
    pub engine: Arc<dyn TtsEngine>,
    pub ffmpeg: Ffmpeg,
}

impl Renderer for PipelineRenderer {
    fn render(
        &self,
        r: &RenderRequest,
        cancel: &CancelToken,
    ) -> Result<ChapterAudio, PipelineError> {
        let job = RenderJob {
            voice: &r.voice,
            text: &r.text,
            speech: &r.speech,
            preset: r.preset,
            tags: r.tags.clone(),
            wav: r.wav.clone(),
            mp3: r.mp3.clone(),
            m4a: r.m4a.clone(),
            tmp_dir: r.tmp_dir.clone(),
            id: r.id.clone(),
            overwrite: r.overwrite,
        };
        render_chapter(self.engine.as_ref(), &self.ffmpeg, &job, cancel)
    }
}

/// A section's title and the exact text to speak.
pub struct SectionPlan {
    pub title: String,
    pub text: PreparedText,
}

#[derive(Debug, Error)]
#[error("{message}")]
pub struct BookError {
    pub message: String,
}

impl BookError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// A book opened for conversion (its EPUB parsed once for the whole job).
pub trait OpenBook: Send {
    fn title(&self) -> String;
    fn authors(&self) -> String;
    fn section(&self, id: SectionId) -> Result<SectionPlan, BookError>;
}

pub trait Env: Send + Sync {
    /// Piper and FFmpeg, resolved when a job starts. An error here is runtime-fatal.
    fn renderer(&self) -> Result<Arc<dyn Renderer>, PipelineError>;
    /// An error here is book-fatal: the job is blocked and the queue moves on.
    fn open_book(&self, book: BookId) -> Result<Box<dyn OpenBook>, BookError>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub job_id: JobId,
    pub book_id: BookId,
    /// 1-based position of the chapter being worked on, and the number of chapters in the job.
    pub item_index: usize,
    pub total: usize,
    pub current_title: String,
    /// Completed characters over total characters, 0 to 100.
    pub percent: f32,
    pub eta_seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum JobEvent {
    JobChanged {
        job_id: JobId,
        book_id: BookId,
        status: JobStatus,
    },
    ItemChanged {
        job_id: JobId,
        section_id: SectionId,
    },
    Progress(Progress),
    /// The whole queue stopped; resume after fixing the cause.
    QueuePaused {
        reason: String,
    },
    QueueResumed,
}

pub trait JobSink: Send + Sync {
    fn emit(&self, event: JobEvent);
}

/// Discards events.
pub struct NullJobSink;

impl JobSink for NullJobSink {
    fn emit(&self, _: JobEvent) {}
}
