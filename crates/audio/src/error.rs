use std::path::PathBuf;

use n2a_core::ErrorCode;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("FFmpeg was not found. Install it from Settings, or choose your own copy.")]
    FfmpegMissing,
    #[error(
        "FFmpeg at {path} cannot encode {what}. Use the managed copy or a build that includes it."
    )]
    EncoderMissing { path: PathBuf, what: &'static str },
    #[error("FFmpeg stopped with an error{}", exit_text(.code))]
    FfmpegFailed {
        code: Option<i32>,
        stderr_tail: String,
    },
    #[error("The audio file failed its checks: {0}")]
    ValidationFailed(String),
    #[error("The audio was cancelled.")]
    Cancelled,
    #[error("{0} already exists and was not replaced.")]
    WouldOverwrite(PathBuf),
    #[error("Could not write {path}: {message}")]
    Io { path: PathBuf, message: String },
    #[error("{0}")]
    Download(String),
    #[error("{0}")]
    Checksum(String),
    #[error("{0}")]
    BadRuntime(String),
}

fn exit_text(code: &Option<i32>) -> String {
    code.map(|c| format!(" (exit code {c})"))
        .unwrap_or_default()
}

pub type Result<T> = std::result::Result<T, AudioError>;

impl AudioError {
    pub fn code(&self) -> ErrorCode {
        match self {
            AudioError::FfmpegMissing
            | AudioError::EncoderMissing { .. }
            | AudioError::BadRuntime(_) => ErrorCode::FfmpegMissing,
            AudioError::FfmpegFailed { .. } => ErrorCode::FfmpegFailed,
            AudioError::ValidationFailed(_) => ErrorCode::AudioValidationFailed,
            AudioError::Cancelled => ErrorCode::Cancelled,
            AudioError::WouldOverwrite(_) => ErrorCode::OutputNotWritable,
            AudioError::Io { message, .. } if message.to_lowercase().contains("no space") => {
                ErrorCode::DiskFull
            }
            AudioError::Io { .. } => ErrorCode::OutputNotWritable,
            AudioError::Download(_) => ErrorCode::DownloadFailed,
            AudioError::Checksum(_) => ErrorCode::ChecksumMismatch,
        }
    }

    /// Runtime-fatal: every later chapter would fail the same way.
    pub fn is_fatal(&self) -> bool {
        matches!(
            self,
            AudioError::FfmpegMissing
                | AudioError::EncoderMissing { .. }
                | AudioError::BadRuntime(_)
        )
    }

    pub fn detail(&self) -> String {
        match self {
            AudioError::FfmpegFailed { code, stderr_tail } => {
                format!("exit code {code:?}\n{stderr_tail}")
            }
            other => other.to_string(),
        }
    }
}

impl From<n2a_fetch::FetchError> for AudioError {
    fn from(e: n2a_fetch::FetchError) -> Self {
        match e {
            n2a_fetch::FetchError::Cancelled => AudioError::Cancelled,
            n2a_fetch::FetchError::ChecksumMismatch { .. } => AudioError::Checksum(format!(
                "The download did not match its expected checksum, so it was discarded. Try again. ({e})"
            )),
            other => AudioError::Download(other.to_string()),
        }
    }
}

pub(crate) fn io_err(path: &std::path::Path, e: &std::io::Error) -> AudioError {
    AudioError::Io {
        path: path.to_path_buf(),
        message: e.to_string(),
    }
}
