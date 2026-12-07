//! M4B assembly: the per-chapter AAC copies are joined with chapter marks, an optional cover
//! and tags into one audiobook file (architecture §7.3).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::encode::{Preset, promote};
use crate::error::{AudioError, Result};
use crate::ffmpeg::Ffmpeg;
use crate::probe::{ProbeInfo, probe};
use crate::run::{command, run};
use n2a_fetch::CancelToken;

/// One chapter: its title in the book and its AAC copy.
#[derive(Debug, Clone)]
pub struct M4bChapter {
    pub title: String,
    pub m4a: PathBuf,
}

pub struct M4bRequest<'a> {
    pub chapters: &'a [M4bChapter],
    pub title: &'a str,
    pub artist: &'a str,
    pub comment: &'a str,
    /// A JPEG or PNG attached as the cover.
    pub cover: Option<&'a Path>,
    /// Used only if the chapters cannot be copied as they are.
    pub preset: Preset,
    pub out: &'a Path,
    pub tmp_dir: &'a Path,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct M4bResult {
    pub duration_ms: u64,
    pub size: u64,
    /// True when the chapters had different formats and were re-encoded.
    pub reencoded: bool,
}

fn io_err(p: &Path, e: &std::io::Error) -> AudioError {
    AudioError::Io {
        path: p.to_path_buf(),
        message: e.to_string(),
    }
}

/// Escape a value for an ffmetadata file: `=`, `;`, `#`, `\` and newlines.
pub fn escape_meta(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '=' | ';' | '#' | '\\' => {
                o.push('\\');
                o.push(c);
            }
            '\n' | '\r' => o.push_str("\\\n"),
            c => o.push(c),
        }
    }
    o
}

/// The ffmetadata text for these chapter lengths (milliseconds) and tags.
pub fn ffmetadata(
    req_title: &str,
    artist: &str,
    comment: &str,
    chapters: &[(String, u64)],
) -> String {
    let mut s = String::from(";FFMETADATA1\n");
    for (k, v) in [
        ("title", req_title),
        ("artist", artist),
        ("album_artist", artist),
        ("album", req_title),
        ("comment", comment),
    ] {
        if !v.is_empty() {
            s.push_str(&format!("{k}={}\n", escape_meta(v)));
        }
    }
    s.push_str("genre=Audiobook\n");
    let mut at = 0u64;
    for (title, len) in chapters {
        s.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={at}\nEND={}\ntitle={}\n",
            at + len,
            escape_meta(title)
        ));
        at += len;
    }
    s
}

/// A path as the concat demuxer wants it: single-quoted, with `'` written as `'\''`.
pub fn concat_line(p: &Path) -> String {
    let t = p
        .to_string_lossy()
        .replace('\\', "/")
        .replace('\'', "'\\''");
    format!("file '{t}'\n")
}

fn needs_reencode(infos: &[ProbeInfo]) -> bool {
    infos
        .windows(2)
        .any(|w| w[0].sample_rate != w[1].sample_rate || w[0].channels != w[1].channels)
}

/// Build the M4B at `req.out`. The file appears only when it passed validation; on any failure
/// nothing is left at `out` (an earlier M4B there is kept) and the chapter files are untouched.
pub fn build_m4b(ff: &Ffmpeg, req: &M4bRequest<'_>, cancel: &CancelToken) -> Result<M4bResult> {
    if req.chapters.is_empty() {
        return Err(AudioError::ValidationFailed(
            "There are no finished chapters to put in the audiobook.".into(),
        ));
    }
    std::fs::create_dir_all(req.tmp_dir).map_err(|e| io_err(req.tmp_dir, &e))?;
    let mut infos = Vec::new();
    for c in req.chapters {
        if !c.m4a.is_file() {
            return Err(AudioError::ValidationFailed(format!(
                "The audio copy for “{}” is missing. Regenerate that chapter first.",
                c.title
            )));
        }
        infos.push(probe(ff, &c.m4a, cancel)?);
    }
    let lens: Vec<(String, u64)> = req
        .chapters
        .iter()
        .zip(&infos)
        .map(|(c, i)| (c.title.clone(), i.duration_ms))
        .collect();
    let total: u64 = lens.iter().map(|(_, l)| l).sum();
    let reencode = needs_reencode(&infos);

    let meta = req.tmp_dir.join("ffmetadata.txt");
    let list = req.tmp_dir.join("concat.txt");
    let part = req.tmp_dir.join("book.m4b.part");
    let cleanup = || {
        for p in [&meta, &list, &part] {
            let _ = std::fs::remove_file(p);
        }
    };
    let r = (|| {
        std::fs::write(&meta, ffmetadata(req.title, req.artist, req.comment, &lens))
            .map_err(|e| io_err(&meta, &e))?;
        let concat: String = req.chapters.iter().map(|c| concat_line(&c.m4a)).collect();
        std::fs::write(&list, concat).map_err(|e| io_err(&list, &e))?;

        let mut a: Vec<OsString> = [
            "-hide_banner",
            "-nostdin",
            "-y",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
        ]
        .map(Into::into)
        .to_vec();
        a.push(list.clone().into_os_string());
        a.extend(["-i".into(), meta.clone().into_os_string()]);
        if let Some(c) = req.cover {
            a.extend(["-i".into(), c.as_os_str().to_owned()]);
        }
        a.extend(["-map", "0:a", "-map_metadata", "1", "-map_chapters", "1"].map(Into::into));
        if req.cover.is_some() {
            a.extend(
                [
                    "-map",
                    "2:v",
                    "-c:v",
                    "copy",
                    "-disposition:v:0",
                    "attached_pic",
                ]
                .map(Into::into),
            );
        }
        if reencode {
            a.extend(["-c:a", "aac", "-b:a"].map(Into::into));
            a.push(format!("{}k", req.preset.aac_kbps).into());
            a.extend([
                "-ar".into(),
                infos[0].sample_rate.to_string().into(),
                "-ac".into(),
                "1".into(),
            ]);
        } else {
            a.extend(["-c:a", "copy"].map(Into::into));
        }
        a.extend(["-movflags", "+faststart", "-f", "mp4"].map(Into::into));
        a.push(part.clone().into_os_string());
        let mut c = command(&ff.ffmpeg);
        c.args(a);
        run(c, cancel)?;

        let info = probe(ff, &part, cancel)?;
        if info.chapters.len() != req.chapters.len() {
            return Err(AudioError::ValidationFailed(format!(
                "The audiobook has {} chapter marks instead of {}.",
                info.chapters.len(),
                req.chapters.len()
            )));
        }
        let slack = (total / 200).max(500);
        if info.duration_ms.abs_diff(total) > slack {
            return Err(AudioError::ValidationFailed(format!(
                "The audiobook is {} s long but its chapters add up to {} s.",
                info.duration_ms / 1000,
                total / 1000
            )));
        }
        if info.codec != "aac" {
            return Err(AudioError::ValidationFailed(format!(
                "The audiobook's audio is {} instead of AAC.",
                info.codec
            )));
        }
        if req.out.exists() {
            std::fs::remove_file(req.out).map_err(|e| io_err(req.out, &e))?;
        }
        promote(&part, req.out)?;
        Ok(M4bResult {
            duration_ms: info.duration_ms,
            size: info.size,
            reencoded: reencode,
        })
    })();
    cleanup();
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_escapes_special_characters_and_chains_chapters() {
        let m = ffmetadata(
            "A=B; C#D",
            "Ada",
            "",
            &[("One\\Two".into(), 1500), ("Line\nBreak".into(), 500)],
        );
        assert!(m.starts_with(";FFMETADATA1\n"));
        assert!(m.contains("title=A\\=B\\; C\\#D\n"));
        assert!(m.contains("START=0\nEND=1500\ntitle=One\\\\Two\n"));
        assert!(m.contains("START=1500\nEND=2000\ntitle=Line\\\nBreak\n"));
        assert!(m.contains("genre=Audiobook"));
        assert!(!m.contains("comment="), "empty values are left out");
    }

    #[test]
    fn concat_lines_quote_paths_with_apostrophes() {
        assert_eq!(
            concat_line(Path::new("/a/it's.m4a")),
            "file '/a/it'\\''s.m4a'\n"
        );
    }

    #[test]
    fn mixed_formats_are_re_encoded() {
        let i = |sr, ch| ProbeInfo {
            duration_ms: 1,
            codec: "aac".into(),
            sample_rate: sr,
            channels: ch,
            size: 1,
            chapters: vec![],
        };
        assert!(!needs_reencode(&[i(22050, 1), i(22050, 1)]));
        assert!(needs_reencode(&[i(22050, 1), i(16000, 1)]));
        assert!(needs_reencode(&[i(22050, 1), i(22050, 2)]));
    }
}
