//! Deterministic tone and WAV helpers.

use std::f32::consts::TAU;

/// `seconds` of a sine tone as mono s16le samples.
pub fn sine_s16(sample_rate: u32, freq_hz: f32, seconds: f32, amplitude: f32) -> Vec<u8> {
    let n = (sample_rate as f32 * seconds).round() as usize;
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let v = (TAU * freq_hz * i as f32 / sample_rate as f32).sin() * amplitude;
        out.extend_from_slice(&((v * i16::MAX as f32) as i16).to_le_bytes());
    }
    out
}

/// `seconds` of silence as mono s16le samples.
pub fn silence_s16(sample_rate: u32, seconds: f32) -> Vec<u8> {
    vec![0; (sample_rate as f32 * seconds).round() as usize * 2]
}

/// Wrap mono s16le PCM in a canonical 44-byte-header WAV file.
pub fn wav_from_s16_mono(sample_rate: u32, pcm: &[u8]) -> Vec<u8> {
    let mut w = Vec::with_capacity(44 + pcm.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&sample_rate.to_le_bytes());
    w.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(pcm);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_has_exact_length() {
        assert_eq!(sine_s16(22_050, 440.0, 1.0, 0.5).len(), 22_050 * 2);
        assert_eq!(sine_s16(16_000, 440.0, 0.25, 0.5).len(), 4_000 * 2);
    }

    #[test]
    fn sine_is_not_silent_and_stays_in_range() {
        let pcm = sine_s16(8_000, 200.0, 0.1, 0.5);
        let peak = pcm
            .chunks(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]).abs())
            .max()
            .unwrap_or(0);
        assert!(peak > 10_000 && peak < 20_000, "peak was {peak}");
    }

    #[test]
    fn wav_header_is_consistent() {
        let wav = wav_from_s16_mono(22_050, &[0; 100]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes([wav[4], wav[5], wav[6], wav[7]]), 136);
        assert_eq!(wav.len(), 144);
        assert_eq!(
            u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]),
            22_050
        );
    }
}
