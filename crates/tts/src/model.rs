//! Voice model files: `<key>.onnx` plus `<key>.onnx.json` (architecture §6.4).

use std::path::Path;

use serde::Deserialize;

use crate::engine::{TtsError, VoiceRef};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfo {
    pub sample_rate: u32,
    pub num_speakers: u32,
    pub phoneme_type: Option<String>,
    pub quality: Option<String>,
}

#[derive(Deserialize)]
struct RawConfig {
    audio: Option<RawAudio>,
    num_speakers: Option<u32>,
    phoneme_type: Option<String>,
}

#[derive(Deserialize)]
struct RawAudio {
    sample_rate: Option<u32>,
    quality: Option<String>,
}

/// Parse a model config's JSON text.
pub fn parse_model_config(json: &str) -> Result<ModelInfo, TtsError> {
    let raw: RawConfig = serde_json::from_str(json).map_err(|e| {
        TtsError::VoiceIncompatible(format!("the voice's settings file is not valid: {e}"))
    })?;
    let audio = raw.audio.ok_or_else(|| {
        TtsError::VoiceIncompatible("the voice's settings file has no audio section".into())
    })?;
    let sample_rate = audio
        .sample_rate
        .filter(|r| (4_000..=192_000).contains(r))
        .ok_or_else(|| {
            TtsError::VoiceIncompatible(
                "the voice's settings file has no usable sample rate".into(),
            )
        })?;
    Ok(ModelInfo {
        sample_rate,
        num_speakers: raw.num_speakers.unwrap_or(1).max(1),
        phoneme_type: raw.phoneme_type,
        quality: audio.quality,
    })
}

/// Check that both files exist and the config parses, before anything is spawned.
pub fn load_model_info(voice: &VoiceRef) -> Result<ModelInfo, TtsError> {
    if !is_file(&voice.model) {
        return Err(TtsError::VoiceMissing(voice.model.clone()));
    }
    if !is_file(&voice.config) {
        return Err(TtsError::VoiceMissing(voice.config.clone()));
    }
    let text = std::fs::read_to_string(&voice.config).map_err(|e| TtsError::Io(e.to_string()))?;
    parse_model_config(&text)
}

fn is_file(p: &Path) -> bool {
    p.metadata().map(|m| m.is_file()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sample_rate_speakers_and_quality() {
        let m = parse_model_config(r#"{"audio":{"sample_rate":22050,"quality":"medium"},"num_speakers":3,"phoneme_type":"espeak"}"#).expect("parse");
        assert_eq!(
            m,
            ModelInfo {
                sample_rate: 22050,
                num_speakers: 3,
                phoneme_type: Some("espeak".into()),
                quality: Some("medium".into())
            }
        );
    }

    #[test]
    fn missing_speaker_count_means_one() {
        assert_eq!(
            parse_model_config(r#"{"audio":{"sample_rate":16000}}"#)
                .expect("parse")
                .num_speakers,
            1
        );
        assert_eq!(
            parse_model_config(r#"{"audio":{"sample_rate":16000},"num_speakers":0}"#)
                .expect("parse")
                .num_speakers,
            1
        );
    }

    #[test]
    fn bad_configs_are_incompatible_not_a_crash() {
        for bad in [
            "",
            "not json",
            "{}",
            r#"{"audio":{}}"#,
            r#"{"audio":{"sample_rate":5}}"#,
            r#"{"audio":{"sample_rate":"x"}}"#,
        ] {
            assert!(
                matches!(parse_model_config(bad), Err(TtsError::VoiceIncompatible(_))),
                "{bad}"
            );
        }
    }

    #[test]
    fn missing_files_are_reported_before_spawning() {
        let d = tempfile::tempdir().expect("dir");
        let v = VoiceRef::new("k", d.path().join("k.onnx"));
        assert!(matches!(load_model_info(&v), Err(TtsError::VoiceMissing(p)) if p == v.model));
        std::fs::write(&v.model, b"x").expect("write");
        assert!(matches!(load_model_info(&v), Err(TtsError::VoiceMissing(p)) if p == v.config));
        std::fs::write(&v.config, r#"{"audio":{"sample_rate":22050}}"#).expect("write");
        assert_eq!(load_model_info(&v).expect("ok").sample_rate, 22050);
    }
}
