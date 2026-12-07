//! ffprobe wrapper and the output validation rules (architecture §7.2).

use std::path::Path;

use n2a_fetch::CancelToken;
use serde::Deserialize;

use crate::error::{AudioError, Result};
use crate::ffmpeg::Ffmpeg;
use crate::run::{command, run};

#[derive(Debug, Clone, PartialEq)]
pub struct ProbeInfo {
    pub duration_ms: u64,
    pub codec: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub size: u64,
    pub chapters: Vec<ProbeChapter>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProbeChapter {
    pub start_ms: u64,
    pub end_ms: u64,
    pub title: String,
}

#[derive(Deserialize)]
struct RawProbe {
    #[serde(default)]
    streams: Vec<RawStream>,
    format: Option<RawFormat>,
    #[serde(default)]
    chapters: Vec<RawChapter>,
}
#[derive(Deserialize)]
struct RawStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u16>,
}
#[derive(Deserialize)]
struct RawFormat {
    duration: Option<String>,
    size: Option<String>,
}
#[derive(Deserialize)]
struct RawChapter {
    start_time: Option<String>,
    end_time: Option<String>,
    #[serde(default)]
    tags: std::collections::BTreeMap<String, String>,
}

fn ms(s: Option<&str>) -> u64 {
    s.and_then(|v| v.parse::<f64>().ok())
        .map_or(0, |v| (v * 1000.0).round().max(0.0) as u64)
}

pub fn parse_probe(json: &str) -> Result<ProbeInfo> {
    let raw: RawProbe = serde_json::from_str(json).map_err(|e| {
        AudioError::ValidationFailed(format!("ffprobe gave unreadable output: {e}"))
    })?;
    let audio = raw
        .streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("audio"))
        .ok_or_else(|| AudioError::ValidationFailed("the file has no audio stream".into()))?;
    let fmt = raw
        .format
        .ok_or_else(|| AudioError::ValidationFailed("the file has no format information".into()))?;
    Ok(ProbeInfo {
        duration_ms: ms(fmt.duration.as_deref()),
        codec: audio.codec_name.clone().unwrap_or_default(),
        sample_rate: audio
            .sample_rate
            .as_deref()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        channels: audio.channels.unwrap_or(0),
        size: fmt
            .size
            .as_deref()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        chapters: raw
            .chapters
            .iter()
            .map(|c| ProbeChapter {
                start_ms: ms(c.start_time.as_deref()),
                end_ms: ms(c.end_time.as_deref()),
                title: c.tags.get("title").cloned().unwrap_or_default(),
            })
            .collect(),
    })
}

pub fn probe(ff: &Ffmpeg, file: &Path, cancel: &CancelToken) -> Result<ProbeInfo> {
    let mut c = command(&ff.ffprobe);
    c.args([
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        "-show_chapters",
    ])
    .arg(file);
    let out = run(c, cancel)?;
    parse_probe(&String::from_utf8_lossy(&out.stdout))
}

/// What a finished chapter file must satisfy.
#[derive(Debug, Clone, Copy)]
pub struct Expect {
    pub codec: &'static str,
    pub duration_ms: u64,
}

/// Duration may differ by 1% or 200 ms, whichever is larger (encoder priming and padding).
pub fn tolerance_ms(expected_ms: u64) -> u64 {
    (expected_ms / 100).max(200)
}

pub fn validate(info: &ProbeInfo, expect: Expect) -> Result<()> {
    let bad = |m: String| Err(AudioError::ValidationFailed(m));
    if info.size == 0 {
        return bad("the file is empty".into());
    }
    if info.codec != expect.codec {
        return bad(format!(
            "expected {} audio but found {}",
            expect.codec, info.codec
        ));
    }
    if info.channels != 1 {
        return bad(format!(
            "expected mono audio but found {} channels",
            info.channels
        ));
    }
    let diff = info.duration_ms.abs_diff(expect.duration_ms);
    if diff > tolerance_ms(expect.duration_ms) {
        return bad(format!(
            "the length is {} ms but {} ms was expected",
            info.duration_ms, expect.duration_ms
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(codec: &str, ms: u64, size: u64, ch: u16) -> ProbeInfo {
        ProbeInfo {
            duration_ms: ms,
            codec: codec.into(),
            sample_rate: 22_050,
            channels: ch,
            size,
            chapters: vec![],
        }
    }

    #[test]
    fn parses_ffprobe_json_including_chapters() {
        let j = r#"{"streams":[{"codec_type":"video","codec_name":"mjpeg"},{"codec_type":"audio","codec_name":"aac","sample_rate":"22050","channels":1}],
            "format":{"duration":"12.345000","size":"4096"},
            "chapters":[{"start_time":"0.000000","end_time":"5.500000","tags":{"title":"One"}},{"start_time":"5.5","end_time":"12.345"}]}"#;
        let p = parse_probe(j).expect("parse");
        assert_eq!(
            (
                p.duration_ms,
                p.codec.as_str(),
                p.sample_rate,
                p.channels,
                p.size
            ),
            (12_345, "aac", 22_050, 1, 4096)
        );
        assert_eq!(p.chapters.len(), 2);
        assert_eq!(
            (
                p.chapters[0].start_ms,
                p.chapters[0].end_ms,
                p.chapters[0].title.as_str()
            ),
            (0, 5_500, "One")
        );
        assert_eq!(p.chapters[1].title, "");
    }

    #[test]
    fn unreadable_or_audioless_output_fails_validation() {
        assert!(matches!(
            parse_probe("nope"),
            Err(AudioError::ValidationFailed(_))
        ));
        assert!(matches!(
            parse_probe(r#"{"streams":[],"format":{}}"#),
            Err(AudioError::ValidationFailed(_))
        ));
    }

    #[test]
    fn validation_rules() {
        let e = Expect {
            codec: "mp3",
            duration_ms: 10_000,
        };
        assert!(validate(&info("mp3", 10_000, 100, 1), e).is_ok());
        assert!(
            validate(&info("mp3", 10_090, 100, 1), e).is_ok(),
            "within 1%"
        );
        assert!(validate(&info("mp3", 10_250, 100, 1), e).is_err());
        let long = Expect {
            codec: "mp3",
            duration_ms: 100_000,
        };
        assert!(validate(&info("mp3", 100_900, 100, 1), long).is_ok());
        assert!(validate(&info("mp3", 101_100, 100, 1), long).is_err());
        assert!(validate(&info("mp3", 10_000, 0, 1), e).is_err(), "empty");
        assert!(
            validate(&info("aac", 10_000, 100, 1), e).is_err(),
            "wrong codec"
        );
        assert!(validate(&info("mp3", 10_000, 100, 2), e).is_err(), "stereo");
        let short = Expect {
            codec: "mp3",
            duration_ms: 1_000,
        };
        assert!(
            validate(&info("mp3", 1_190, 100, 1), short).is_ok(),
            "within 200 ms"
        );
        assert!(validate(&info("mp3", 1_250, 100, 1), short).is_err());
        assert_eq!(tolerance_ms(0), 200);
    }
}
