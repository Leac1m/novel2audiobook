//! One chapter from text to validated audio: speak into a WAV, then encode, validate and
//! promote. Used by chapter jobs, test generation and voice samples, so all three behave the
//! same way (architecture §7.2, §8.2).

use std::io;
use std::path::PathBuf;

use n2a_audio::{
    AudioError, CancelToken, ChapterAudio, ChapterEncode, Ffmpeg, Preset, Tags, WavWriter,
    produce_chapter,
};
use n2a_core::{ErrorCode, PreparedText};
use n2a_tts::{PcmSink, SpeechSettings, SynthesisRequest, TtsEngine, TtsError, VoiceRef};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error(transparent)]
    Tts(#[from] TtsError),
    #[error(transparent)]
    Audio(#[from] AudioError),
}

impl PipelineError {
    pub fn code(&self) -> ErrorCode {
        match self {
            PipelineError::Tts(e) => e.code(),
            PipelineError::Audio(e) => e.code(),
        }
    }

    /// Runtime-fatal errors stop the whole queue (architecture §8.4).
    pub fn is_fatal(&self) -> bool {
        match self {
            PipelineError::Tts(e) => e.is_fatal(),
            PipelineError::Audio(e) => e.is_fatal() || e.code() == ErrorCode::DiskFull,
        }
    }

    pub fn is_cancelled(&self) -> bool {
        matches!(
            self,
            PipelineError::Tts(TtsError::Cancelled) | PipelineError::Audio(AudioError::Cancelled)
        )
    }

    /// Text for the "details" disclosure (process output and exit codes).
    pub fn detail(&self) -> String {
        match self {
            PipelineError::Tts(e) => e.detail(),
            PipelineError::Audio(e) => e.detail(),
        }
    }

    /// A short string that is the same for the same underlying failure; three identical
    /// signatures in a row count as a broken runtime (architecture §8.4).
    pub fn signature(&self) -> String {
        format!(
            "{}:{}",
            self.code().as_str(),
            self.detail().lines().next().unwrap_or("")
        )
    }
}

/// Everything needed to turn one prepared text into files.
pub struct RenderJob<'a> {
    pub voice: &'a VoiceRef,
    pub text: &'a PreparedText,
    pub speech: &'a SpeechSettings,
    pub preset: Preset,
    pub tags: Tags,
    pub wav: PathBuf,
    pub mp3: PathBuf,
    pub m4a: PathBuf,
    pub tmp_dir: PathBuf,
    pub id: String,
    pub overwrite: bool,
}

/// Adapts the engine's PCM stream to a WAV file.
struct WavSink {
    path: PathBuf,
    writer: Option<WavWriter>,
}

impl PcmSink for WavSink {
    fn format(&mut self, sample_rate: u32, channels: u16) {
        // A failure here shows up as the next write failing.
        self.writer = WavWriter::create(&self.path, sample_rate, channels).ok();
    }

    fn write(&mut self, s16le: &[u8]) -> io::Result<()> {
        match self.writer.as_mut() {
            Some(w) => w.write(s16le).map_err(io::Error::other),
            None => Err(io::Error::other(format!(
                "could not create {}",
                self.path.display()
            ))),
        }
    }
}

/// Speak, encode, validate and promote. The scratch WAV is removed on success and on any
/// failure, so a retry always runs the whole pipeline again.
pub fn render_chapter(
    engine: &dyn TtsEngine,
    ff: &Ffmpeg,
    job: &RenderJob<'_>,
    cancel: &CancelToken,
) -> Result<ChapterAudio, PipelineError> {
    let mut sink = WavSink {
        path: job.wav.clone(),
        writer: None,
    };
    let stats = engine.synthesize(
        &SynthesisRequest {
            voice: job.voice,
            text: job.text,
            settings: job.speech,
        },
        &mut sink,
        cancel,
    );
    let finished = sink.writer.take().map(WavWriter::finish);
    let stats = match stats {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(&job.wav);
            return Err(e.into());
        }
    };
    if let Some(Err(e)) = finished {
        let _ = std::fs::remove_file(&job.wav);
        return Err(e.into());
    }
    let enc = ChapterEncode {
        wav: job.wav.clone(),
        mp3: job.mp3.clone(),
        m4a: job.m4a.clone(),
        tmp_dir: job.tmp_dir.clone(),
        id: job.id.clone(),
        tags: job.tags.clone(),
        preset: job.preset,
        gain_db: job.speech.volume_db,
        expected_ms: (stats.duration_secs() * 1000.0).round() as u64,
        overwrite: job.overwrite,
    };
    let result = produce_chapter(ff, &enc, cancel);
    if result.is_err() {
        let _ = std::fs::remove_file(&job.wav);
    }
    Ok(result?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_full_is_runtime_fatal_but_a_bad_chapter_is_not() {
        let full = PipelineError::Audio(AudioError::Io {
            path: "/x".into(),
            message: "No space left on device (os error 28)".into(),
        });
        assert_eq!(full.code(), ErrorCode::DiskFull);
        assert!(full.is_fatal());
        let crash = PipelineError::Tts(TtsError::ProcessCrashed {
            code: Some(134),
            stderr_tail: "abort".into(),
        });
        assert!(!crash.is_fatal() && !crash.is_cancelled());
        let invalid = PipelineError::Audio(AudioError::ValidationFailed("too short".into()));
        assert!(!invalid.is_fatal());
        assert!(PipelineError::Tts(TtsError::Cancelled).is_cancelled());
    }

    #[test]
    fn identical_failures_share_a_signature_and_different_ones_do_not() {
        let a = PipelineError::Tts(TtsError::ProcessCrashed {
            code: Some(1),
            stderr_tail: "boom".into(),
        });
        let b = PipelineError::Tts(TtsError::ProcessCrashed {
            code: Some(1),
            stderr_tail: "boom".into(),
        });
        let c = PipelineError::Tts(TtsError::TextEmpty);
        assert_eq!(a.signature(), b.signature());
        assert_ne!(a.signature(), c.signature());
    }
}
