//! Behaviour of the `fake-piper` test binary, kept in the library so it can be unit-tested.
//!
//! It mimics the legacy Piper CLI used by the adapter: `-m`, `-c`, `-f`, `--output_raw`,
//! `-s`, `--length_scale`, `--sentence_silence`, `-q` and friends. Each stdin line becomes a
//! tone whose duration is proportional to the line length. Marker text in a line triggers
//! failures: `[[FAIL]]` exits 1 with a message, `[[CRASH]]` aborts like a native crash
//! (exit 134 on Linux), and `[[SLOW]]` sleeps first (`FAKE_PIPER_SLOW_MS`, default 2000).

use crate::tone::{silence_s16, sine_s16, wav_from_s16_mono};
use crate::voice::sample_rate_from_config;

/// Seconds of tone per character at `length_scale` 1.0.
pub const SECONDS_PER_CHAR: f32 = 0.05;
pub const DEFAULT_SAMPLE_RATE: u32 = 22_050;
pub const DEFAULT_SENTENCE_SILENCE: f32 = 0.2;

pub const HELP_TEXT: &str = "usage: fake-piper [options]\n\noptions:\n   -h        --help              show this message and exit\n   -m  FILE  --model       FILE  path to onnx model file\n   -c  FILE  --config      FILE  path to model config file (default: model path + .json)\n   -f  FILE  --output_file FILE  path to output WAV file ('-' for stdout)\n   -d  DIR   --output_dir  DIR   path to output directory (default: cwd)\n   --output_raw                  output raw audio to stdout as it becomes available\n   -s  NUM   --speaker     NUM   id of speaker (default: 0)\n   --noise_scale           NUM   generator noise (default: 0.667)\n   --length_scale          NUM   phoneme length (default: 1.0)\n   --noise_w               NUM   phoneme width noise (default: 0.8)\n   --sentence_silence      NUM   seconds of silence after each sentence (default: 0.2)\n   --json-input                  stdin input is lines of JSON instead of plain text\n   -q       --quiet              disable logging\n";

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub model: Option<String>,
    pub config: Option<String>,
    pub output_file: Option<String>,
    pub output_raw: bool,
    pub speaker: u32,
    pub length_scale: f32,
    pub sentence_silence: f32,
    pub quiet: bool,
    pub help: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            model: None,
            config: None,
            output_file: None,
            output_raw: false,
            speaker: 0,
            length_scale: 1.0,
            sentence_silence: DEFAULT_SENTENCE_SILENCE,
            quiet: false,
            help: false,
        }
    }
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("missing value for {name}"));
        match a.as_str() {
            "-h" | "--help" => o.help = true,
            "-q" | "--quiet" => o.quiet = true,
            "--output_raw" => o.output_raw = true,
            "--json-input" | "--debug" => {}
            "-m" | "--model" => o.model = Some(value("--model")?),
            "-c" | "--config" => o.config = Some(value("--config")?),
            "-f" | "--output_file" => o.output_file = Some(value("--output_file")?),
            "-d" | "--output_dir" | "--espeak_data" | "--tashkeel_model" | "--noise_scale"
            | "--noise_w" => {
                value(&a)?;
            }
            "-s" | "--speaker" => {
                o.speaker = value("--speaker")?
                    .parse()
                    .map_err(|_| "bad --speaker".to_string())?;
            }
            "--length_scale" => {
                o.length_scale = value("--length_scale")?
                    .parse()
                    .map_err(|_| "bad --length_scale".to_string())?;
            }
            "--sentence_silence" => {
                o.sentence_silence = value("--sentence_silence")?
                    .parse()
                    .map_err(|_| "bad --sentence_silence".to_string())?;
            }
            other => return Err(format!("unknown option: {other}")),
        }
    }
    Ok(o)
}

/// What a stdin line asks the process to do.
#[derive(Debug, Clone, PartialEq)]
pub enum LineOutcome {
    /// Raw s16le PCM to emit.
    Audio(Vec<u8>),
    /// Exit with status 1 after printing this to stderr.
    Fail(String),
    /// Abort the process like a native crash.
    Crash,
    /// Sleep for the given milliseconds, then treat the line as audio.
    Slow(u64, Vec<u8>),
}

/// Number of sentences: runs ending in `.`, `!` or `?`, and at least one for non-empty text.
pub fn sentence_count(line: &str) -> usize {
    let n = line
        .split(['.', '!', '?'])
        .filter(|s| !s.trim().is_empty())
        .count();
    if line.trim().is_empty() { 0 } else { n.max(1) }
}

/// The sample rate for a model config (JSON text), or the default.
pub fn sample_rate(config_json: Option<&str>) -> u32 {
    config_json
        .and_then(sample_rate_from_config)
        .unwrap_or(DEFAULT_SAMPLE_RATE)
}

pub fn line_outcome(line: &str, opts: &Options, sample_rate: u32, slow_ms: u64) -> LineOutcome {
    if line.contains("[[CRASH]]") {
        return LineOutcome::Crash;
    }
    if line.contains("[[FAIL]]") {
        return LineOutcome::Fail("fake-piper: synthesis failed for this line".into());
    }
    let audio = if line.trim().is_empty() {
        silence_s16(sample_rate, 0.1)
    } else {
        let chars = line.chars().count() as f32;
        let seconds = (chars * SECONDS_PER_CHAR * opts.length_scale).max(0.05);
        let mut pcm = sine_s16(
            sample_rate,
            220.0 + 20.0 * opts.speaker as f32,
            seconds,
            0.4,
        );
        let gaps = sentence_count(line);
        pcm.extend(silence_s16(
            sample_rate,
            opts.sentence_silence * gaps as f32,
        ));
        pcm
    };
    if line.contains("[[SLOW]]") {
        LineOutcome::Slow(slow_ms, audio)
    } else {
        LineOutcome::Audio(audio)
    }
}

/// Wrap raw PCM for `-f file` output.
pub fn to_wav(sample_rate: u32, pcm: &[u8]) -> Vec<u8> {
    wav_from_s16_mono(sample_rate, pcm)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parses_the_flags_the_adapter_uses() {
        let o = parse_args(args(
            "-m v.onnx --output_raw --length_scale 0.5 --sentence_silence 1 -s 2 -q",
        ))
        .expect("parse");
        assert_eq!(o.model.as_deref(), Some("v.onnx"));
        assert!(o.output_raw && o.quiet);
        assert_eq!(
            (o.length_scale, o.sentence_silence, o.speaker),
            (0.5, 1.0, 2)
        );
    }

    #[test]
    fn rejects_unknown_options() {
        assert!(parse_args(args("--bogus")).is_err());
        assert!(parse_args(args("-m")).is_err());
    }

    #[test]
    fn duration_is_proportional_to_text_length() {
        let o = Options::default();
        let len = |t: &str| match line_outcome(t, &o, 22_050, 0) {
            LineOutcome::Audio(a) => a.len(),
            other => panic!("unexpected {other:?}"),
        };
        let short = len("Hello there");
        let long = len("Hello there Hello there Hello there Hello there");
        assert!(long > short * 3 && long < short * 5, "{short} vs {long}");
    }

    #[test]
    fn length_scale_changes_tone_length() {
        let fast = Options {
            length_scale: 0.5,
            ..Options::default()
        };
        let slow = Options {
            length_scale: 2.0,
            ..Options::default()
        };
        let get = |o: &Options| match line_outcome("Some words here", o, 22_050, 0) {
            LineOutcome::Audio(a) => a.len(),
            other => panic!("unexpected {other:?}"),
        };
        assert!(get(&slow) > get(&fast));
    }

    #[test]
    fn markers_trigger_failures() {
        let o = Options::default();
        assert_eq!(
            line_outcome("a [[CRASH]]", &o, 22_050, 0),
            LineOutcome::Crash
        );
        assert!(matches!(
            line_outcome("a [[FAIL]]", &o, 22_050, 0),
            LineOutcome::Fail(_)
        ));
        assert!(matches!(
            line_outcome("a [[SLOW]]", &o, 22_050, 5),
            LineOutcome::Slow(5, _)
        ));
    }

    #[test]
    fn sentence_counting() {
        assert_eq!(sentence_count("One. Two! Three?"), 3);
        assert_eq!(sentence_count("No terminator"), 1);
        assert_eq!(sentence_count("   "), 0);
    }

    #[test]
    fn sample_rate_comes_from_the_config() {
        assert_eq!(
            sample_rate(Some("{\"audio\":{\"sample_rate\":16000}}")),
            16_000
        );
        assert_eq!(sample_rate(None), DEFAULT_SAMPLE_RATE);
    }
}
