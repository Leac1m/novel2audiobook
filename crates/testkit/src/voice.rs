//! Fake voice files for tests that need `<key>.onnx` + `<key>.onnx.json`.

use std::path::{Path, PathBuf};

/// Write a fake single-speaker voice. The `.onnx` is a placeholder; real Piper would
/// reject it, `fake-piper` only reads the sibling JSON for the sample rate.
pub fn write_fake_voice(dir: &Path, key: &str, sample_rate: u32) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let model = dir.join(format!("{key}.onnx"));
    std::fs::write(&model, b"fake-onnx")?;
    std::fs::write(
        dir.join(format!("{key}.onnx.json")),
        format!(
            "{{\"audio\":{{\"sample_rate\":{sample_rate},\"quality\":\"low\"}},\
             \"espeak\":{{\"voice\":\"en-us\"}},\"inference\":{{\"noise_scale\":0.667,\
             \"length_scale\":1,\"noise_w\":0.8}},\"num_speakers\":1,\"speaker_id_map\":{{}},\
             \"phoneme_type\":\"espeak\"}}"
        ),
    )?;
    Ok(model)
}

/// Read `audio.sample_rate` from a model config's JSON text.
pub fn sample_rate_from_config(json: &str) -> Option<u32> {
    let after = json.split("\"sample_rate\"").nth(1)?;
    let digits: String = after
        .trim_start_matches([':', ' '])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_voice_round_trips_its_sample_rate() {
        let dir = tempfile::tempdir().expect("tempdir");
        let model = write_fake_voice(dir.path(), "en_US-test-low", 16_000).expect("write");
        let cfg = std::fs::read_to_string(format!("{}.json", model.display())).expect("config");
        assert_eq!(sample_rate_from_config(&cfg), Some(16_000));
    }
}
