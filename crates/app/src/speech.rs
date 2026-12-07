//! Speech setup and test audio (T4.2, T4.3, T5.2): the Piper and FFmpeg runtimes, voices,
//! remembered voice and speech settings, and samples through the full pipeline.

use std::path::{Path, PathBuf};

use n2a_audio::{AudioError, CancelToken, Ffmpeg, Origin, Preset, Tags, ffmpeg};
use n2a_core::{ErrorCode, PreparedText, TextItem};
use n2a_fetch::Progress;
use n2a_jobs::pipeline::{PipelineError, RenderJob, render_chapter};
use n2a_store::{AppDirs, Store, setting_keys};
use n2a_tts::catalog::{CATALOG_URL, Catalog, CatalogVoice, Query, RefreshOutcome, VOICE_BASE_URL};
use n2a_tts::managed::{self, RuntimeHealth, RuntimeStatus};
use n2a_tts::voices::{InstalledVoice, all_voices, install_voice, remove_voice};
use n2a_tts::{PiperEngine, SpeechSettings, TtsError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A fixed sentence for voice samples.
pub const SAMPLE_TEXT: &str = "The quick brown fox jumps over the lazy dog. Every voice sounds a little different, so listen for the one you enjoy.";

#[derive(Debug, Error)]
pub enum SpeechError {
    #[error(transparent)]
    Tts(#[from] TtsError),
    #[error(transparent)]
    Audio(#[from] AudioError),
    #[error(transparent)]
    Pipeline(#[from] PipelineError),
    #[error("{0}")]
    Store(String),
    #[error("There is no pre-built {0} for this computer. Choose your own copy instead.")]
    NoAsset(&'static str),
    #[error("{0}")]
    NotFound(String),
}

impl SpeechError {
    pub fn code(&self) -> ErrorCode {
        match self {
            SpeechError::Tts(e) => e.code(),
            SpeechError::Audio(e) => e.code(),
            SpeechError::Pipeline(e) => e.code(),
            SpeechError::Store(_) => ErrorCode::DatabaseError,
            SpeechError::NoAsset(_) => ErrorCode::PiperMissing,
            SpeechError::NotFound(_) => ErrorCode::VoiceMissing,
        }
    }
}

impl From<n2a_store::StoreError> for SpeechError {
    fn from(e: n2a_store::StoreError) -> Self {
        SpeechError::Store(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, SpeechError>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PiperMode {
    Managed,
    Custom { exe: PathBuf },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetName {
    Standard,
    High,
    /// Bitrates from the `audio_custom` setting.
    Custom,
}

pub struct Speech<'a> {
    store: &'a Store,
}

fn platform() -> (&'static str, &'static str) {
    (std::env::consts::OS, std::env::consts::ARCH)
}

/// The most recent `max_chars` characters worth of whole paragraphs, cut at a sentence end
/// when a paragraph has to be split. Never reorders or rewrites text.
pub fn take_chars(text: &PreparedText, max_chars: usize) -> PreparedText {
    let mut items = Vec::new();
    let mut used = 0usize;
    for item in &text.items {
        match item {
            TextItem::SceneBreak => {
                if used < max_chars {
                    items.push(TextItem::SceneBreak);
                }
            }
            TextItem::Title(t) => {
                used += t.chars().count();
                items.push(item.clone());
            }
            TextItem::Paragraph(p) => {
                if used >= max_chars {
                    break;
                }
                let n = p.chars().count();
                if used + n <= max_chars {
                    used += n;
                    items.push(item.clone());
                } else {
                    let room = max_chars - used;
                    let head: String = p.chars().take(room).collect();
                    let cut = head
                        .rfind(['.', '!', '?'])
                        .map(|i| i + 1)
                        .unwrap_or_else(|| head.rfind(' ').unwrap_or(head.len()));
                    let piece = head[..cut].trim();
                    if !piece.is_empty() {
                        items.push(TextItem::Paragraph(piece.to_string()));
                    }
                    break;
                }
            }
        }
    }
    while matches!(items.last(), Some(TextItem::SceneBreak)) {
        items.pop();
    }
    PreparedText::new(text.cleaner_version, items)
}

impl<'a> Speech<'a> {
    pub fn new(store: &'a Store) -> Self {
        Self { store }
    }

    fn dirs(&self) -> &AppDirs {
        self.store.dirs()
    }

    // ---- Piper ----

    pub fn piper_mode(&self) -> Result<PiperMode> {
        Ok(self
            .store
            .get_setting(setting_keys::PIPER_MODE)?
            .unwrap_or(PiperMode::Managed))
    }

    pub fn set_piper_mode(&self, mode: &PiperMode) -> Result<()> {
        if let PiperMode::Custom { exe } = mode {
            managed::validate_custom(exe)?;
        }
        self.store.set_setting(setting_keys::PIPER_MODE, mode)?;
        Ok(())
    }

    fn piper_asset(&self) -> Result<&'static managed::manifest::PiperAsset> {
        let (os, arch) = platform();
        managed::manifest::asset_for(os, arch).ok_or(SpeechError::NoAsset("speech engine"))
    }

    pub fn managed_status(&self) -> Result<RuntimeStatus> {
        Ok(managed::status(
            &self.dirs().runtimes(),
            self.piper_asset()?.executable,
        ))
    }

    pub fn piper_exe(&self) -> Result<PathBuf> {
        match self.piper_mode()? {
            PiperMode::Custom { exe } => Ok(exe),
            PiperMode::Managed => match self.managed_status()? {
                RuntimeStatus::Installed { exe, .. } => Ok(exe),
                _ => Err(TtsError::RuntimeMissing(self.dirs().runtimes().join("piper")).into()),
            },
        }
    }

    pub fn engine(&self) -> Result<PiperEngine> {
        Ok(PiperEngine::new(self.piper_exe()?))
    }

    pub fn runtime_health(&self) -> RuntimeHealth {
        managed::diagnose_runtime(self.piper_exe().ok().as_deref())
    }

    pub fn install_runtime(
        &self,
        cancel: &CancelToken,
        on_progress: &mut dyn FnMut(Progress),
    ) -> Result<PathBuf> {
        let src = managed::Source::from(self.piper_asset()?);
        Ok(managed::install(
            &self.dirs().runtimes(),
            &self.dirs().tmp(),
            &src,
            cancel,
            on_progress,
        )?)
    }

    pub fn uninstall_runtime(&self) -> Result<()> {
        Ok(managed::uninstall(&self.dirs().runtimes())?)
    }

    // ---- FFmpeg ----

    pub fn ffmpeg_custom(&self) -> Result<Option<PathBuf>> {
        Ok(self.store.get_setting(setting_keys::FFMPEG_PATH)?)
    }

    pub fn set_ffmpeg_custom(&self, path: Option<&Path>) -> Result<()> {
        match path {
            Some(p) => {
                let (ff, _) = ffmpeg::locate(Some(p), None)?;
                ff.check_encoders()?;
                self.store
                    .set_setting(setting_keys::FFMPEG_PATH, &p.to_path_buf())?;
            }
            None => {
                self.store.delete_setting(setting_keys::FFMPEG_PATH)?;
            }
        }
        Ok(())
    }

    fn ffmpeg_asset(&self) -> Result<&'static n2a_audio::managed::manifest::FfmpegAsset> {
        let (os, arch) = platform();
        n2a_audio::managed::manifest::asset_for(os, arch).ok_or(SpeechError::NoAsset("FFmpeg"))
    }

    pub fn ffmpeg(&self) -> Result<(Ffmpeg, Origin)> {
        let managed_bin = self
            .ffmpeg_asset()
            .ok()
            .and_then(|a| ffmpeg::managed_bin(&self.dirs().runtimes(), a.bin_dir));
        let custom = self.ffmpeg_custom()?;
        let (ff, origin) = ffmpeg::locate(custom.as_deref(), managed_bin.as_deref())?;
        ff.check_encoders()?;
        Ok((ff, origin))
    }

    pub fn install_ffmpeg(
        &self,
        cancel: &CancelToken,
        on_progress: &mut dyn FnMut(Progress),
    ) -> Result<PathBuf> {
        let src = ffmpeg::Source::from(self.ffmpeg_asset()?);
        Ok(ffmpeg::install_managed(
            &self.dirs().runtimes(),
            &self.dirs().tmp(),
            &src,
            cancel,
            on_progress,
        )?)
    }

    // ---- Voices ----

    pub fn catalog(&self) -> Catalog {
        Catalog::load(&self.dirs().catalog())
    }

    pub fn refresh_catalog(&self) -> Result<RefreshOutcome> {
        Ok(Catalog::refresh(
            &self.dirs().catalog(),
            CATALOG_URL,
            false,
        )?)
    }

    pub fn search_catalog(&self, q: &Query) -> Vec<CatalogVoice> {
        self.catalog().search(q).into_iter().cloned().collect()
    }

    pub fn custom_voice_dirs(&self) -> Result<Vec<PathBuf>> {
        Ok(self
            .store
            .get_setting(setting_keys::CUSTOM_VOICE_DIRS)?
            .unwrap_or_default())
    }

    pub fn set_custom_voice_dirs(&self, dirs: &[PathBuf]) -> Result<()> {
        self.store
            .set_setting(setting_keys::CUSTOM_VOICE_DIRS, &dirs.to_vec())?;
        Ok(())
    }

    pub fn installed_voices(&self) -> Result<Vec<InstalledVoice>> {
        Ok(all_voices(
            &self.dirs().voices(),
            &self.custom_voice_dirs()?,
        ))
    }

    pub fn install_voice(
        &self,
        key: &str,
        cancel: &CancelToken,
        on_progress: &mut dyn FnMut(Progress),
    ) -> Result<InstalledVoice> {
        let catalog = self.catalog();
        let v = catalog.get(key).ok_or_else(|| {
            SpeechError::NotFound(format!("There is no voice called “{key}” in the catalog."))
        })?;
        std::fs::create_dir_all(self.dirs().voices()).map_err(|e| TtsError::Io(e.to_string()))?;
        Ok(install_voice(
            &self.dirs().voices(),
            VOICE_BASE_URL,
            v,
            false,
            cancel,
            on_progress,
        )?)
    }

    pub fn remove_voice(&self, key: &str) -> Result<bool> {
        Ok(remove_voice(&self.dirs().voices(), key)?)
    }

    pub fn find_voice(&self, key: &str) -> Result<InstalledVoice> {
        self.installed_voices()?
            .into_iter()
            .find(|v| v.key == key)
            .ok_or_else(|| SpeechError::NotFound(format!("The voice “{key}” is not installed.")))
    }

    // ---- Remembered choices ----

    pub fn last_voice(&self) -> Result<Option<String>> {
        Ok(self.store.get_setting(setting_keys::LAST_VOICE)?)
    }

    pub fn set_last_voice(&self, key: &str) -> Result<()> {
        self.store
            .set_setting(setting_keys::LAST_VOICE, &key.to_string())?;
        Ok(())
    }

    pub fn speech_settings(&self) -> Result<SpeechSettings> {
        Ok(self
            .store
            .get_setting(setting_keys::SPEECH_SETTINGS)?
            .unwrap_or_default())
    }

    pub fn set_speech_settings(&self, s: &SpeechSettings) -> Result<()> {
        self.store.set_setting(setting_keys::SPEECH_SETTINGS, s)?;
        Ok(())
    }

    pub fn audio_preset(&self) -> Result<PresetName> {
        Ok(self
            .store
            .get_setting(setting_keys::AUDIO_PRESET)?
            .unwrap_or(PresetName::Standard))
    }

    /// `(mp3, aac)` kbit/s for the custom preset (clamped to a sane range).
    pub fn custom_kbps(&self) -> Result<(u32, u32)> {
        let v: Option<(u32, u32)> = self.store.get_setting(setting_keys::AUDIO_CUSTOM)?;
        let (a, b) = v.unwrap_or((64, 64));
        Ok((a.clamp(32, 320), b.clamp(32, 320)))
    }

    pub fn set_custom_kbps(&self, mp3: u32, aac: u32) -> Result<()> {
        self.store.set_setting(
            setting_keys::AUDIO_CUSTOM,
            &(mp3.clamp(32, 320), aac.clamp(32, 320)),
        )?;
        Ok(())
    }

    /// The encoder preset for the chosen quality.
    pub fn preset(&self) -> Result<Preset> {
        Ok(match self.audio_preset()? {
            PresetName::Standard => Preset::STANDARD,
            PresetName::High => Preset::HIGH,
            PresetName::Custom => {
                let (mp3_kbps, aac_kbps) = self.custom_kbps()?;
                Preset { mp3_kbps, aac_kbps }
            }
        })
    }

    /// The name stored in a job (`standard`, `high` or `custom:<mp3>:<aac>`).
    pub fn preset_name(&self) -> Result<String> {
        Ok(match self.audio_preset()? {
            PresetName::Standard => "standard".into(),
            PresetName::High => "high".into(),
            PresetName::Custom => {
                let (a, b) = self.custom_kbps()?;
                format!("custom:{a}:{b}")
            }
        })
    }

    pub fn set_audio_preset(&self, p: PresetName) -> Result<()> {
        self.store.set_setting(setting_keys::AUDIO_PRESET, &p)?;
        Ok(())
    }

    // ---- Samples and tests ----

    fn samples_dir(&self) -> PathBuf {
        self.dirs().tmp().join("samples")
    }

    /// Render `text` with a voice through the full pipeline into `<data>/tmp/samples/<name>.mp3`.
    /// An existing sample with the same name is replaced (samples are scratch files).
    pub fn render_sample(
        &self,
        name: &str,
        voice_key: &str,
        text: &PreparedText,
        title: &str,
        cancel: &CancelToken,
    ) -> Result<PathBuf> {
        let engine = self.engine()?;
        let (ff, _) = self.ffmpeg()?;
        let voice = self.find_voice(voice_key)?;
        if let Err(reason) = &voice.compat {
            return Err(TtsError::VoiceIncompatible(reason.clone()).into());
        }
        let speech = self.speech_settings()?;
        let dir = self.samples_dir();
        let stem: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let job = RenderJob {
            voice: &voice.voice_ref(),
            text,
            speech: &speech,
            preset: self.preset()?,
            tags: Tags {
                title: title.to_string(),
                album: "Sample".into(),
                artist: String::new(),
                track: None,
            },
            wav: dir.join(format!("{stem}.wav")),
            mp3: dir.join(format!("{stem}.mp3")),
            m4a: dir.join(format!("{stem}.m4a")),
            tmp_dir: dir.join("scratch"),
            id: stem.clone(),
            overwrite: true,
        };
        render_chapter(&engine, &ff, &job, cancel)?;
        let _ = std::fs::remove_file(&job.m4a);
        self.set_last_voice(voice_key)?;
        Ok(job.mp3)
    }

    /// A short sentence in the chosen voice.
    pub fn voice_sample(&self, voice_key: &str, cancel: &CancelToken) -> Result<PathBuf> {
        let text = PreparedText::new(1, vec![TextItem::Paragraph(SAMPLE_TEXT.to_string())]);
        self.render_sample(
            &format!("sample-{voice_key}"),
            voice_key,
            &text,
            "Voice sample",
            cancel,
        )
    }

    /// The first `max_chars` characters of prepared text, spoken with the chosen voice.
    pub fn generate_test(
        &self,
        name: &str,
        voice_key: &str,
        text: &PreparedText,
        title: &str,
        max_chars: usize,
        cancel: &CancelToken,
    ) -> Result<PathBuf> {
        self.render_sample(name, voice_key, &take_chars(text, max_chars), title, cancel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(s: &str) -> TextItem {
        TextItem::Paragraph(s.into())
    }

    fn text(items: Vec<TextItem>) -> PreparedText {
        PreparedText::new(1, items)
    }

    #[test]
    fn take_chars_keeps_whole_paragraphs_then_cuts_at_a_sentence() {
        let t = text(vec![
            TextItem::Title("Ch".into()),
            para("One two."),
            TextItem::SceneBreak,
            para("Alpha beta. Gamma delta. Epsilon zeta."),
            para("never reached"),
        ]);
        let all = take_chars(&t, 10_000);
        assert_eq!(all.items.len(), 5);
        let cut = take_chars(&t, 2 + 8 + 14);
        assert_eq!(
            cut.items.last(),
            Some(&para("Alpha beta.")),
            "{:?}",
            cut.items
        );
        assert!(
            !cut.items
                .iter()
                .any(|i| matches!(i, TextItem::Paragraph(p) if p == "never reached"))
        );
        // Only text that is in the source, in order.
        let spoken: String = cut
            .items
            .iter()
            .filter_map(|i| {
                if let TextItem::Paragraph(p) | TextItem::Title(p) = i {
                    Some(p.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        assert!("Ch One two. Alpha beta. Gamma delta. Epsilon zeta.".starts_with(&spoken));
    }

    #[test]
    fn take_chars_without_sentence_ends_cuts_at_a_word() {
        let cut = take_chars(&text(vec![para("alpha beta gamma delta")]), 13);
        assert_eq!(cut.items, vec![para("alpha beta")]);
        assert!(take_chars(&text(vec![para("x")]), 0).items.is_empty());
        let trailing = take_chars(&text(vec![para("a."), TextItem::SceneBreak, para("b.")]), 2);
        assert_eq!(trailing.items, vec![para("a.")], "no dangling scene break");
    }
}
