//! Chapter encoding (architecture §7.2): WAV to a validated MP3 and M4A, promoted atomically.

use std::path::{Path, PathBuf};

use n2a_fetch::CancelToken;

use crate::error::{AudioError, Result, io_err};
use crate::ffmpeg::Ffmpeg;
use crate::probe::{Expect, probe, validate};
use crate::run::{command, run};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    pub mp3_kbps: u32,
    pub aac_kbps: u32,
}

impl Preset {
    /// 64 kbps MP3 and AAC (the PRD's "balanced").
    pub const STANDARD: Preset = Preset {
        mp3_kbps: 64,
        aac_kbps: 64,
    };
    pub const HIGH: Preset = Preset {
        mp3_kbps: 128,
        aac_kbps: 96,
    };
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    pub title: String,
    pub album: String,
    pub artist: String,
    pub track: Option<(u32, u32)>,
}

#[derive(Debug, Clone)]
pub struct ChapterEncode {
    pub wav: PathBuf,
    /// Final MP3 path (`chapters/NNN - Title.mp3`).
    pub mp3: PathBuf,
    /// Final M4A path (`.n2a/aac/<id>.m4a`).
    pub m4a: PathBuf,
    /// Scratch folder for `.part` files; keep it on the same volume as the outputs.
    pub tmp_dir: PathBuf,
    /// Unique per chapter, used to name scratch files.
    pub id: String,
    pub tags: Tags,
    pub preset: Preset,
    pub gain_db: f32,
    /// Samples written divided by the sample rate.
    pub expected_ms: u64,
    /// Replace existing final files. Callers set this only for an explicit user action.
    pub overwrite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterAudio {
    pub mp3_size: u64,
    pub aac_size: u64,
    pub duration_ms: u64,
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

/// The `-af` chain: a gain, with a limiter whenever it can push peaks over full scale.
pub fn filter_chain(gain_db: f32) -> Option<String> {
    if gain_db.abs() < 0.01 {
        return None;
    }
    let mut f = format!("volume={gain_db:.2}dB");
    if gain_db > 0.0 {
        f.push_str(",alimiter=limit=0.95:level=disabled");
    }
    Some(f)
}

fn encode_args(req: &ChapterEncode, out: &Path, mp3: bool) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = ["-hide_banner", "-nostdin", "-y", "-v", "error", "-i"]
        .iter()
        .map(Into::into)
        .collect();
    a.push(req.wav.clone().into_os_string());
    if let Some(f) = filter_chain(req.gain_db) {
        a.extend(["-af".into(), f.into()]);
    }
    a.extend(["-ac".into(), "1".into(), "-vn".into()]);
    if mp3 {
        a.extend(["-c:a", "libmp3lame", "-b:a"].map(Into::into));
        a.push(format!("{}k", req.preset.mp3_kbps).into());
        a.extend(["-id3v2_version", "3", "-f", "mp3"].map(Into::into));
    } else {
        a.extend(["-c:a", "aac", "-b:a"].map(Into::into));
        a.push(format!("{}k", req.preset.aac_kbps).into());
        a.extend(["-f", "ipod"].map(Into::into));
    }
    let t = &req.tags;
    let mut meta = vec![
        ("title", clean(&t.title)),
        ("album", clean(&t.album)),
        ("artist", clean(&t.artist)),
        ("genre", "Audiobook".to_string()),
    ];
    if let Some((n, total)) = t.track {
        meta.push(("track", format!("{n}/{total}")));
    }
    for (k, v) in meta.into_iter().filter(|(_, v)| !v.is_empty()) {
        a.extend(["-metadata".into(), format!("{k}={v}").into()]);
    }
    a.push(out.as_os_str().to_owned());
    a
}

/// Move `src` to `dst`. Falls back to copy-then-rename when the volumes differ, so a
/// partial `dst` never exists.
pub fn promote(src: &Path, dst: &Path) -> Result<()> {
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p).map_err(|e| io_err(p, &e))?;
    }
    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    let mut part = dst.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    std::fs::copy(src, &part).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        io_err(dst, &e)
    })?;
    std::fs::rename(&part, dst).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        io_err(dst, &e)
    })?;
    let _ = std::fs::remove_file(src);
    Ok(())
}

/// Encode both formats, validate them with ffprobe, then promote. On any failure or cancel no
/// scratch file and no final file is left behind by this call.
pub fn produce_chapter(
    ff: &Ffmpeg,
    req: &ChapterEncode,
    cancel: &CancelToken,
) -> Result<ChapterAudio> {
    if !req.overwrite {
        for p in [&req.mp3, &req.m4a] {
            if p.exists() {
                return Err(AudioError::WouldOverwrite(p.clone()));
            }
        }
    }
    std::fs::create_dir_all(&req.tmp_dir).map_err(|e| io_err(&req.tmp_dir, &e))?;
    let mp3_part = req.tmp_dir.join(format!("{}.mp3.part", req.id));
    let m4a_part = req.tmp_dir.join(format!("{}.m4a.part", req.id));
    let cleanup = || {
        let _ = std::fs::remove_file(&mp3_part);
        let _ = std::fs::remove_file(&m4a_part);
    };
    let result = encode_and_check(ff, req, &mp3_part, &m4a_part, cancel).and_then(|audio| {
        // The AAC copy goes first: it is internal, so a failure on the user-visible MP3 can
        // roll it back.
        promote(&m4a_part, &req.m4a)?;
        if let Err(e) = promote(&mp3_part, &req.mp3) {
            let _ = std::fs::remove_file(&req.m4a);
            return Err(e);
        }
        Ok(audio)
    });
    cleanup();
    if result.is_ok() {
        let _ = std::fs::remove_file(&req.wav);
    }
    result
}

fn encode_and_check(
    ff: &Ffmpeg,
    req: &ChapterEncode,
    mp3_part: &Path,
    m4a_part: &Path,
    cancel: &CancelToken,
) -> Result<ChapterAudio> {
    for (out, mp3) in [(mp3_part, true), (m4a_part, false)] {
        let mut c = command(&ff.ffmpeg);
        c.args(encode_args(req, out, mp3));
        run(c, cancel)?;
    }
    let mp3 = probe(ff, mp3_part, cancel)?;
    validate(
        &mp3,
        Expect {
            codec: "mp3",
            duration_ms: req.expected_ms,
        },
    )?;
    let aac = probe(ff, m4a_part, cancel)?;
    validate(
        &aac,
        Expect {
            codec: "aac",
            duration_ms: req.expected_ms,
        },
    )?;
    Ok(ChapterAudio {
        mp3_size: mp3.size,
        aac_size: aac.size,
        duration_ms: mp3.duration_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_adds_a_limiter_only_when_boosting() {
        assert_eq!(filter_chain(0.0), None);
        assert_eq!(filter_chain(-3.0).as_deref(), Some("volume=-3.00dB"));
        assert_eq!(
            filter_chain(6.0).as_deref(),
            Some("volume=6.00dB,alimiter=limit=0.95:level=disabled")
        );
    }

    fn req(d: &Path) -> ChapterEncode {
        ChapterEncode {
            wav: d.join("in.wav"),
            mp3: d.join("out/ch.mp3"),
            m4a: d.join("aac/ch.m4a"),
            tmp_dir: d.join("tmp"),
            id: "abc".into(),
            tags: Tags {
                title: "Chapter\n1".into(),
                album: "Book".into(),
                artist: "Ada".into(),
                track: Some((1, 12)),
            },
            preset: Preset::STANDARD,
            gain_db: 0.0,
            expected_ms: 1000,
            overwrite: false,
        }
    }

    #[test]
    fn arguments_carry_preset_tags_and_explicit_formats() {
        let d = Path::new("/w");
        let s = |mp3: bool| {
            encode_args(&req(d), Path::new("/w/tmp/abc.part"), mp3)
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mp3 = s(true);
        assert!(
            mp3.contains("-c:a libmp3lame -b:a 64k")
                && mp3.contains("-f mp3")
                && mp3.contains("-id3v2_version 3"),
            "{mp3}"
        );
        assert!(
            mp3.contains("-metadata title=Chapter 1")
                && mp3.contains("track=1/12")
                && mp3.contains("genre=Audiobook"),
            "{mp3}"
        );
        let m4a = s(false);
        assert!(
            m4a.contains("-c:a aac -b:a 64k") && m4a.contains("-f ipod"),
            "{m4a}"
        );
        assert!(mp3.contains("-ac 1") && !mp3.contains("-af"));
    }

    #[test]
    fn promote_replaces_atomically_and_creates_folders() {
        let d = tempfile::tempdir().expect("dir");
        let (a, b) = (d.path().join("a.part"), d.path().join("x/y/b.mp3"));
        std::fs::write(&a, "new").expect("write");
        promote(&a, &b).expect("promote");
        assert_eq!(std::fs::read_to_string(&b).expect("read"), "new");
        assert!(!a.exists());
    }

    #[test]
    fn existing_outputs_are_never_replaced_without_overwrite() {
        let d = tempfile::tempdir().expect("dir");
        let r = req(d.path());
        std::fs::create_dir_all(r.mp3.parent().expect("parent")).expect("mk");
        std::fs::write(&r.mp3, "keep me").expect("write");
        let ff = Ffmpeg {
            ffmpeg: "no-ffmpeg".into(),
            ffprobe: "no-ffprobe".into(),
        };
        let err = produce_chapter(&ff, &r, &CancelToken::new()).expect_err("would overwrite");
        assert!(matches!(err, AudioError::WouldOverwrite(_)));
        assert_eq!(std::fs::read_to_string(&r.mp3).expect("read"), "keep me");
    }

    #[test]
    fn a_missing_ffmpeg_fails_cleanly_and_leaves_nothing() {
        let d = tempfile::tempdir().expect("dir");
        let r = req(d.path());
        std::fs::write(&r.wav, "wav").expect("write");
        let ff = Ffmpeg {
            ffmpeg: d.path().join("no-ffmpeg"),
            ffprobe: d.path().join("no-ffprobe"),
        };
        let err = produce_chapter(&ff, &r, &CancelToken::new()).expect_err("missing");
        assert!(matches!(err, AudioError::FfmpegMissing) && err.is_fatal());
        assert!(!r.mp3.exists() && !r.m4a.exists());
        assert_eq!(std::fs::read_dir(&r.tmp_dir).expect("ls").count(), 0);
        assert!(
            r.wav.exists(),
            "the WAV is kept so the chapter can be retried"
        );
    }
}
