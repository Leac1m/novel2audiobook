//! DTOs for the speech setup and job screens.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ManagedRuntimeDto {
    /// `not_installed`, `installed` or `broken`.
    pub state: String,
    pub version: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct HealthDto {
    pub ok: bool,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct FfmpegDto {
    pub ok: bool,
    /// `custom`, `path` or `managed`.
    pub origin: Option<String>,
    pub path: Option<String>,
    pub message: Option<String>,
    pub custom: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SpeechSettingsDto {
    pub speed: f32,
    pub sentence_pause: f32,
    pub scene_break_pause: f32,
    pub title_pause: f32,
    pub speaker: Option<u32>,
    pub volume_db: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SetupDto {
    /// `managed` or `custom`.
    pub piper_mode: String,
    pub custom_exe: Option<String>,
    pub managed: ManagedRuntimeDto,
    pub health: HealthDto,
    pub ffmpeg: FfmpegDto,
    pub voice_dirs: Vec<String>,
    pub last_voice: Option<String>,
    /// `standard`, `high` or `custom`.
    pub preset: String,
    pub custom_mp3_kbps: u32,
    pub custom_aac_kbps: u32,
    pub settings: SpeechSettingsDto,
    pub installed_voice_count: u32,
    pub output_root: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct VoiceQueryDto {
    pub text: String,
    pub family: Option<String>,
    pub quality: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct CatalogVoiceDto {
    pub key: String,
    pub name: String,
    pub language: String,
    pub family: String,
    pub quality: String,
    pub num_speakers: u32,
    pub size_mb: f32,
    pub installed: bool,
    pub card_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ControlDto {
    /// `speed`, `volume`, `sentence_pause` or `speaker`.
    pub key: String,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct InstalledVoiceDto {
    pub key: String,
    /// In the app's own folder (can be removed here) rather than a folder you chose.
    pub managed: bool,
    pub num_speakers: u32,
    pub quality: Option<String>,
    pub sample_rate: u32,
    /// Why the voice cannot be used, if it cannot.
    pub problem: Option<String>,
    /// Only the controls this voice supports (drives the voice studio).
    pub controls: Vec<ControlDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct JobDto {
    pub id: String,
    pub book_id: String,
    pub book_title: String,
    /// The persisted status string, for example `running` or `completed_with_failures`.
    pub status: String,
    pub block_reason: Option<String>,
    /// The app stopped while this was running.
    pub interrupted: bool,
    pub total: u32,
    pub done: u32,
    pub failed: u32,
    pub output_dir: String,
    pub voice: String,
    pub preset: String,
    pub queue_pos: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct JobItemDto {
    pub section_id: String,
    pub title: String,
    pub ord: u32,
    /// `pending`, `running`, `completed` or `failed`.
    pub status: String,
    pub attempts: u32,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub file_name: Option<String>,
    pub duration_seconds: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct QueueDto {
    pub jobs: Vec<JobDto>,
    /// The queue will pause when the running book finishes.
    pub stop_after_current: bool,
    /// Set while the whole queue is stopped (for example after a restart or a missing engine).
    pub paused_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DiagnosticsDto {
    pub text: String,
    pub logs_dir: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct OutputFileDto {
    pub section_id: String,
    pub title: String,
    pub file_name: String,
    pub path: String,
    pub size_mb: f32,
    pub duration_seconds: u32,
    /// `completed` for a file that exists; `missing` when it was deleted from disk.
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct BookOutputDto {
    pub output_dir: Option<String>,
    /// The conversion these files belong to (needed to regenerate them).
    pub job_id: Option<String>,
    pub files: Vec<OutputFileDto>,
    pub m4b: M4bDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct M4bDto {
    /// `not_built`, `running`, `completed` or `failed`.
    pub status: String,
    pub path: Option<String>,
    pub size_mb: f32,
    pub duration_seconds: u32,
    pub error: Option<String>,
}

/// The running version and how it can be updated (ADR-025).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct UpdateInfoDto {
    pub current_version: String,
    pub auto_check: bool,
    /// False for copies that were not installed from a release package, which cannot replace
    /// themselves.
    pub can_install: bool,
    /// Where to download an installer by hand.
    pub releases_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct UpdateDto {
    pub version: String,
    /// Plain text.
    pub notes: Option<String>,
    /// RFC 3339.
    pub published: Option<String>,
}
