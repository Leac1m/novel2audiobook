//! Finding FFmpeg (ADR-006): custom path, then PATH, then the managed copy.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use n2a_fetch::{
    CancelToken, Checksums, DownloadOptions, ExtractLimits, Progress, download, extract_tar_xz,
    extract_zip,
};

use crate::error::{AudioError, Result};
use crate::managed::manifest::{FFMPEG_VERSION, FfmpegAsset};
use crate::run::{command, run};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ffmpeg {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Custom,
    Path,
    Managed,
}

fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

fn is_file(p: &Path) -> bool {
    p.metadata().map(|m| m.is_file()).unwrap_or(false)
}

fn in_dir(dir: &Path) -> Option<Ffmpeg> {
    let (a, b) = (dir.join(exe_name("ffmpeg")), dir.join(exe_name("ffprobe")));
    (is_file(&a) && is_file(&b)).then_some(Ffmpeg {
        ffmpeg: a,
        ffprobe: b,
    })
}

/// Resolve FFmpeg. `custom` is the user's chosen `ffmpeg` executable; `path_var` is the `PATH`
/// value; `managed_bin` is the managed copy's `bin` directory if it is installed.
pub fn locate_in(
    custom: Option<&Path>,
    path_var: Option<OsString>,
    managed_bin: Option<&Path>,
) -> Result<(Ffmpeg, Origin)> {
    if let Some(c) = custom {
        let dir = c.parent().unwrap_or(Path::new("."));
        let probe = dir.join(exe_name("ffprobe"));
        if is_file(c) && is_file(&probe) {
            return Ok((
                Ffmpeg {
                    ffmpeg: c.to_path_buf(),
                    ffprobe: probe,
                },
                Origin::Custom,
            ));
        }
        return Err(AudioError::BadRuntime(format!(
            "The FFmpeg you chose ({}) was not found next to an ffprobe. Choose the ffmpeg executable from a full FFmpeg download.",
            c.display()
        )));
    }
    if let Some(p) = path_var {
        for dir in std::env::split_paths(&p) {
            if let Some(f) = in_dir(&dir) {
                return Ok((f, Origin::Path));
            }
        }
    }
    if let Some(f) = managed_bin.and_then(in_dir) {
        return Ok((f, Origin::Managed));
    }
    Err(AudioError::FfmpegMissing)
}

pub fn locate(custom: Option<&Path>, managed_bin: Option<&Path>) -> Result<(Ffmpeg, Origin)> {
    locate_in(custom, std::env::var_os("PATH"), managed_bin)
}

impl Ffmpeg {
    /// The first line of `-version`, for diagnostics.
    pub fn version(&self) -> Result<String> {
        let mut c = command(&self.ffmpeg);
        c.arg("-version");
        let out = run(c, &CancelToken::new())?;
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .to_string())
    }

    /// Both encoders must be present (`libmp3lame` for MP3, `aac` for M4A and M4B).
    pub fn check_encoders(&self) -> Result<()> {
        let mut c = command(&self.ffmpeg);
        c.args(["-hide_banner", "-encoders"]);
        let out = run(c, &CancelToken::new())?;
        let text = String::from_utf8_lossy(&out.stdout);
        let has = |name: &str| {
            text.lines()
                .any(|l| l.split_whitespace().nth(1) == Some(name))
        };
        for (name, what) in [("libmp3lame", "MP3"), ("aac", "AAC")] {
            if !has(name) {
                return Err(AudioError::EncoderMissing {
                    path: self.ffmpeg.clone(),
                    what,
                });
            }
        }
        Ok(())
    }
}

fn root(runtimes: &Path) -> PathBuf {
    runtimes.join("ffmpeg")
}

/// The `bin` directory of the installed managed copy, if any.
pub fn managed_bin(runtimes: &Path, bin_dir: &str) -> Option<PathBuf> {
    let rd = std::fs::read_dir(root(runtimes)).ok()?;
    let mut versions: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.ends_with(".part"))
        .collect();
    versions.sort();
    let dir = root(runtimes).join(versions.pop()?).join(bin_dir);
    in_dir(&dir).map(|_| dir)
}

/// Where a managed archive comes from.
#[derive(Debug, Clone)]
pub struct Source {
    pub url: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub bin_dir: String,
    pub version: String,
    pub allow_loopback_http: bool,
}

impl From<&FfmpegAsset> for Source {
    fn from(a: &FfmpegAsset) -> Self {
        Self {
            url: a.url.into(),
            file_name: a.file_name.into(),
            size_bytes: a.size_bytes,
            sha256: a.sha256.into(),
            bin_dir: a.bin_dir.into(),
            version: FFMPEG_VERSION.into(),
            allow_loopback_http: false,
        }
    }
}

/// Download, verify, unpack and check the encoders. The final folder appears only when all
/// of that succeeded. Returns the `bin` directory.
pub fn install_managed(
    runtimes: &Path,
    tmp: &Path,
    src: &Source,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf> {
    let io = |p: &Path, e: std::io::Error| AudioError::Io {
        path: p.to_path_buf(),
        message: e.to_string(),
    };
    let base = root(runtimes);
    let final_dir = base.join(&src.version);
    let staging = base.join(format!("{}.part", src.version));
    let archive = tmp.join(&src.file_name);
    let cleanup = || {
        let _ = std::fs::remove_file(&archive);
        let _ = std::fs::remove_dir_all(&staging);
    };
    std::fs::create_dir_all(&base).map_err(|e| io(&base, e))?;
    let _ = std::fs::remove_dir_all(&staging);
    let opts = DownloadOptions {
        checksums: Checksums {
            sha256: Some(src.sha256.clone()),
            md5: None,
            size: Some(src.size_bytes),
        },
        allow_loopback_http: src.allow_loopback_http,
    };
    download(&src.url, &archive, &opts, cancel, on_progress)?;
    let unpacked = if src.file_name.ends_with(".zip") {
        extract_zip(&archive, &staging, ExtractLimits::default())
    } else {
        extract_tar_xz(&archive, &staging, ExtractLimits::default())
    };
    if let Err(e) = unpacked {
        cleanup();
        return Err(e.into());
    }
    let staged_bin = staging.join(&src.bin_dir);
    let Some(ff) = in_dir(&staged_bin) else {
        cleanup();
        return Err(AudioError::BadRuntime("The downloaded FFmpeg package does not contain ffmpeg and ffprobe. Try installing again.".into()));
    };
    if let Err(e) = ff.check_encoders() {
        cleanup();
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&final_dir);
    std::fs::rename(&staging, &final_dir).map_err(|e| {
        cleanup();
        io(&final_dir, e)
    })?;
    let _ = std::fs::remove_file(&archive);
    Ok(final_dir.join(&src.bin_dir))
}

pub fn uninstall_managed(runtimes: &Path) -> Result<()> {
    let base = root(runtimes);
    if base.exists() {
        std::fs::remove_dir_all(&base).map_err(|e| AudioError::Io {
            path: base,
            message: e.to_string(),
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_bin(dir: &Path) {
        std::fs::create_dir_all(dir).expect("mk");
        for n in ["ffmpeg", "ffprobe"] {
            std::fs::write(dir.join(exe_name(n)), "x").expect("write");
        }
    }

    #[test]
    fn resolution_order_is_custom_then_path_then_managed() {
        let d = tempfile::tempdir().expect("dir");
        let (custom, on_path, managed) =
            (d.path().join("c"), d.path().join("p"), d.path().join("m"));
        for x in [&custom, &on_path, &managed] {
            fake_bin(x);
        }
        let path_var = std::env::join_paths([d.path().join("nothing"), on_path.clone()]).ok();
        let (f, o) = locate_in(
            Some(&custom.join(exe_name("ffmpeg"))),
            path_var.clone(),
            Some(&managed),
        )
        .expect("custom");
        assert_eq!(
            (o, f.ffprobe),
            (Origin::Custom, custom.join(exe_name("ffprobe")))
        );
        let (f, o) = locate_in(None, path_var.clone(), Some(&managed)).expect("path");
        assert_eq!(
            (o, f.ffmpeg),
            (Origin::Path, on_path.join(exe_name("ffmpeg")))
        );
        let (_, o) = locate_in(None, None, Some(&managed)).expect("managed");
        assert_eq!(o, Origin::Managed);
        assert!(matches!(
            locate_in(None, None, None),
            Err(AudioError::FfmpegMissing)
        ));
        assert!(matches!(
            locate_in(None, None, Some(&d.path().join("empty"))),
            Err(AudioError::FfmpegMissing)
        ));
    }

    #[test]
    fn a_bad_custom_choice_is_an_error_not_a_silent_fallback() {
        let d = tempfile::tempdir().expect("dir");
        std::fs::write(d.path().join(exe_name("ffmpeg")), "x").expect("write");
        let r = locate_in(Some(&d.path().join(exe_name("ffmpeg"))), None, None);
        assert!(
            matches!(&r, Err(AudioError::BadRuntime(m)) if m.contains("ffprobe")),
            "{r:?}"
        );
        assert!(r.expect_err("bad").is_fatal());
    }

    #[cfg(unix)]
    mod scripted {
        use super::*;
        use sha2::{Digest, Sha256};
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::os::unix::fs::PermissionsExt;

        fn script(encoders: &str) -> Vec<u8> {
            format!("#!/bin/sh\ncase \"$1\" in\n -version) echo 'ffmpeg version test';;\n -hide_banner) printf ' A....D {}\\n';;\nesac\n", encoders).into_bytes()
        }

        fn archive(encoders: &str) -> Vec<u8> {
            let mut out = Vec::new();
            {
                let enc = xz2::write::XzEncoder::new(&mut out, 1);
                let mut b = tar::Builder::new(enc);
                for n in ["ffmpeg", "ffprobe"] {
                    let body = script(encoders);
                    let mut h = tar::Header::new_gnu();
                    h.set_size(body.len() as u64);
                    h.set_mode(0o755);
                    h.set_entry_type(tar::EntryType::Regular);
                    b.append_data(&mut h, format!("ff-test/bin/{n}"), &body[..])
                        .expect("append");
                }
                b.into_inner().expect("finish").finish().expect("xz");
            }
            out
        }

        fn serve(body: Vec<u8>) -> String {
            let l = TcpListener::bind("127.0.0.1:0").expect("bind");
            let port = l.local_addr().expect("addr").port();
            std::thread::spawn(move || {
                if let Ok((mut s, _)) = l.accept() {
                    let mut r = BufReader::new(s.try_clone().expect("clone"));
                    let mut line = String::new();
                    while r.read_line(&mut line).map(|n| n > 2).unwrap_or(false) {
                        line.clear();
                    }
                    let _ = write!(
                        s,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(&body);
                }
            });
            format!("http://127.0.0.1:{port}/ff.tar.xz")
        }

        fn source(body: &[u8], hashed: &[u8]) -> Source {
            Source {
                url: serve(body.to_vec()),
                file_name: "ff.tar.xz".into(),
                size_bytes: body.len() as u64,
                sha256: Sha256::digest(hashed)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect(),
                bin_dir: "ff-test/bin".into(),
                version: "t1".into(),
                allow_loopback_http: true,
            }
        }

        #[test]
        fn managed_install_checks_encoders_and_rejects_corruption() {
            let d = tempfile::tempdir().expect("dir");
            let (rt, tmp) = (d.path().join("rt"), d.path().join("tmp"));
            let good = archive("libmp3lame\\n A....D aac");
            let bin = install_managed(
                &rt,
                &tmp,
                &source(&good, &good),
                &CancelToken::new(),
                &mut |_| {},
            )
            .expect("install");
            assert_eq!(managed_bin(&rt, "ff-test/bin"), Some(bin.clone()));
            let ff = in_dir(&bin).expect("bins");
            assert!(
                std::fs::metadata(&ff.ffmpeg)
                    .expect("meta")
                    .permissions()
                    .mode()
                    & 0o111
                    != 0
            );
            ff.check_encoders().expect("encoders");
            assert_eq!(ff.version().expect("version"), "ffmpeg version test");
            uninstall_managed(&rt).expect("uninstall");
            assert_eq!(managed_bin(&rt, "ff-test/bin"), None);

            let err = install_managed(
                &rt,
                &tmp,
                &source(&good, b"other"),
                &CancelToken::new(),
                &mut |_| {},
            )
            .expect_err("corrupt");
            assert!(matches!(err, AudioError::Checksum(_)), "{err:?}");
            assert_eq!(managed_bin(&rt, "ff-test/bin"), None);
        }

        #[test]
        fn a_build_without_an_encoder_is_not_installed() {
            let d = tempfile::tempdir().expect("dir");
            let (rt, tmp) = (d.path().join("rt"), d.path().join("tmp"));
            let no_aac = archive("libmp3lame");
            let err = install_managed(
                &rt,
                &tmp,
                &source(&no_aac, &no_aac),
                &CancelToken::new(),
                &mut |_| {},
            )
            .expect_err("aac");
            assert!(
                matches!(&err, AudioError::EncoderMissing { what: "AAC", .. }),
                "{err:?}"
            );
            assert!(err.is_fatal());
            assert_eq!(managed_bin(&rt, "ff-test/bin"), None);
            assert!(!rt.join("ffmpeg/t1.part").exists());
        }
    }
}
