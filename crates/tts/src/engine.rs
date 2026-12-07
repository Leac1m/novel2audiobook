//! The engine interface (architecture §6.1): what the job engine and the UI know about speech
//! synthesis. Nothing here mentions Piper.

use std::io;
use std::path::PathBuf;

use n2a_core::{ErrorCode, PreparedText};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineId {
    Piper,
}

/// An installed voice, identified for synthesis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceRef {
    /// Catalog-style key, for example `en_US-lessac-medium`.
    pub key: String,
    pub model: PathBuf,
    /// Defaults to `<model>.json`.
    pub config: PathBuf,
}

impl VoiceRef {
    pub fn new(key: impl Into<String>, model: impl Into<PathBuf>) -> Self {
        let model = model.into();
        let mut config = model.clone().into_os_string();
        config.push(".json");
        Self {
            key: key.into(),
            model,
            config: PathBuf::from(config),
        }
    }
}

/// User-adjustable speech settings. Volume is applied by the audio pipeline, not the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeechSettings {
    /// 1.0 is normal; 2.0 is twice as fast.
    pub speed: f32,
    /// Seconds of silence after each sentence.
    pub sentence_pause: f32,
    /// Seconds of silence for a scene break.
    pub scene_break_pause: f32,
    /// Seconds of silence after the spoken title.
    pub title_pause: f32,
    pub speaker: Option<u32>,
    pub volume_db: f32,
}

impl Default for SpeechSettings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            sentence_pause: 0.2,
            scene_break_pause: 1.2,
            title_pause: 0.8,
            speaker: None,
            volume_db: 0.0,
        }
    }
}

impl SpeechSettings {
    /// Piper's `--length_scale` (larger is slower).
    pub fn length_scale(&self) -> f32 {
        1.0 / self.speed.clamp(0.25, 4.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlKey {
    Speed,
    Volume,
    SentencePause,
    Speaker,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ControlSpec {
    pub key: ControlKey,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
    pub unit: &'static str,
}

/// Which controls a voice supports (drives what the UI shows; pitch is deliberately absent).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Capabilities {
    pub controls: Vec<ControlSpec>,
}

pub struct SynthesisRequest<'a> {
    pub voice: &'a VoiceRef,
    pub text: &'a PreparedText,
    pub settings: &'a SpeechSettings,
}

/// Receives mono signed 16-bit little-endian PCM.
pub trait PcmSink {
    /// Called once before the first `write`.
    fn format(&mut self, sample_rate: u32, channels: u16);
    fn write(&mut self, s16le: &[u8]) -> io::Result<()>;
}

pub use n2a_fetch::CancelToken;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SynthesisStats {
    pub sample_rate: u32,
    pub samples: u64,
}

impl SynthesisStats {
    pub fn duration_secs(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.samples as f64 / f64::from(self.sample_rate)
        }
    }
}

#[derive(Debug, Error)]
pub enum TtsError {
    #[error("there is no text to speak")]
    TextEmpty,
    #[error("the engine could not speak this text: {0}")]
    TextRejected(String),
    #[error("the speech engine stopped unexpectedly{}", exit_text(.code))]
    ProcessCrashed {
        code: Option<i32>,
        stderr_tail: String,
    },
    #[error("the speech engine was not found at {0}")]
    RuntimeMissing(PathBuf),
    #[error("the voice files are missing: {0}")]
    VoiceMissing(PathBuf),
    #[error("this voice cannot be used: {0}")]
    VoiceIncompatible(String),
    #[error("synthesis was cancelled")]
    Cancelled,
    #[error("the speech engine could not be started: {0}")]
    Spawn(String),
    #[error("an audio error occurred: {0}")]
    Io(String),
    #[error("{0}")]
    Download(String),
    #[error("{0}")]
    Checksum(String),
    #[error("{0}")]
    RuntimeUnusable(String),
}

impl From<n2a_fetch::FetchError> for TtsError {
    fn from(e: n2a_fetch::FetchError) -> Self {
        match e {
            n2a_fetch::FetchError::Cancelled => TtsError::Cancelled,
            n2a_fetch::FetchError::ChecksumMismatch { .. } => TtsError::Checksum(format!(
                "The download did not match its expected checksum, so it was discarded. Try again. ({e})"
            )),
            other => TtsError::Download(other.to_string()),
        }
    }
}

fn exit_text(code: &Option<i32>) -> String {
    code.map(|c| format!(" (exit code {c})"))
        .unwrap_or_default()
}

impl TtsError {
    pub fn code(&self) -> ErrorCode {
        match self {
            TtsError::TextEmpty => ErrorCode::TextEmpty,
            TtsError::TextRejected(_) => ErrorCode::TextRejected,
            TtsError::ProcessCrashed { .. } => ErrorCode::PiperCrashed,
            TtsError::RuntimeMissing(_) | TtsError::Spawn(_) => ErrorCode::PiperMissing,
            TtsError::VoiceMissing(_) => ErrorCode::VoiceMissing,
            TtsError::VoiceIncompatible(_) => ErrorCode::VoiceIncompatible,
            TtsError::Cancelled => ErrorCode::Cancelled,
            TtsError::Io(_) => ErrorCode::OutputNotWritable,
            TtsError::Download(_) => ErrorCode::DownloadFailed,
            TtsError::Checksum(_) => ErrorCode::ChecksumMismatch,
            TtsError::RuntimeUnusable(_) => ErrorCode::PiperMissing,
        }
    }

    /// Runtime-fatal errors stop the whole job: continuing would only fail every chapter.
    pub fn is_fatal(&self) -> bool {
        matches!(
            self,
            TtsError::RuntimeMissing(_)
                | TtsError::Spawn(_)
                | TtsError::VoiceMissing(_)
                | TtsError::VoiceIncompatible(_)
        )
    }

    /// The text kept for the "details" disclosure.
    pub fn detail(&self) -> String {
        match self {
            TtsError::ProcessCrashed { code, stderr_tail } => {
                format!("exit code {code:?}\n{stderr_tail}")
            }
            other => other.to_string(),
        }
    }
}

pub trait TtsEngine: Send + Sync {
    fn id(&self) -> EngineId;
    fn capabilities(&self, voice: &VoiceRef) -> Capabilities;
    /// Speak `req.text`, streaming PCM into `sink`. Checks `cancel` while running.
    fn synthesize(
        &self,
        req: &SynthesisRequest<'_>,
        sink: &mut dyn PcmSink,
        cancel: &CancelToken,
    ) -> Result<SynthesisStats, TtsError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fatal_and_recoverable_errors_are_split() {
        assert!(TtsError::RuntimeMissing("p".into()).is_fatal());
        assert!(TtsError::VoiceMissing("p".into()).is_fatal());
        assert!(TtsError::VoiceIncompatible("x".into()).is_fatal());
        assert!(TtsError::Spawn("x".into()).is_fatal());
        assert!(
            !TtsError::ProcessCrashed {
                code: Some(1),
                stderr_tail: String::new()
            }
            .is_fatal()
        );
        assert!(!TtsError::TextRejected("x".into()).is_fatal());
        assert!(!TtsError::TextEmpty.is_fatal());
        assert!(!TtsError::Cancelled.is_fatal());
    }

    #[test]
    fn errors_map_to_stable_codes() {
        assert_eq!(
            TtsError::ProcessCrashed {
                code: None,
                stderr_tail: String::new()
            }
            .code(),
            ErrorCode::PiperCrashed
        );
        assert_eq!(
            TtsError::VoiceMissing("x".into()).code(),
            ErrorCode::VoiceMissing
        );
        assert_eq!(TtsError::TextEmpty.code(), ErrorCode::TextEmpty);
    }

    #[test]
    fn voice_ref_defaults_its_config_next_to_the_model() {
        let v = VoiceRef::new("k", "/v/k.onnx");
        assert_eq!(v.config, PathBuf::from("/v/k.onnx.json"));
    }

    #[test]
    fn speed_maps_to_length_scale() {
        let s = SpeechSettings {
            speed: 2.0,
            ..SpeechSettings::default()
        };
        assert!((s.length_scale() - 0.5).abs() < 1e-6);
        assert!((SpeechSettings::default().length_scale() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn cancel_token_is_shared_between_clones() {
        let t = CancelToken::new();
        let u = t.clone();
        assert!(!u.is_cancelled());
        t.cancel();
        assert!(u.is_cancelled());
    }
}
