use std::path::{Path, PathBuf};

use n2a_fetch::{
    CancelToken, Checksums, DownloadOptions, ExtractLimits, Progress, download, extract_tar_gz,
    extract_zip,
};

use super::manifest::{PIPER_VERSION, PiperAsset};
use crate::engine::TtsError;
use crate::piper::{Dialect, PiperEngine};

/// Where a runtime archive comes from and what it must hash to.
#[derive(Debug, Clone)]
pub struct Source {
    pub url: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub sha256: String,
    /// Executable path relative to the extracted `piper/` directory.
    pub executable: String,
    pub version: String,
    pub allow_loopback_http: bool,
}

impl From<&PiperAsset> for Source {
    fn from(a: &PiperAsset) -> Self {
        Self {
            url: a.url.into(),
            file_name: a.file_name.into(),
            size_bytes: a.size_bytes,
            sha256: a.sha256.into(),
            executable: a.executable.into(),
            version: PIPER_VERSION.into(),
            allow_loopback_http: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeStatus {
    NotInstalled,
    Installed {
        version: String,
        exe: PathBuf,
    },
    /// A folder exists but the executable is missing (for example a half-deleted install).
    Broken {
        version: String,
        reason: String,
    },
}

fn piper_root(runtimes: &Path) -> PathBuf {
    runtimes.join("piper")
}

fn exe_in(dir: &Path, executable: &str) -> PathBuf {
    dir.join("piper").join(executable)
}

/// The executable of the installed managed runtime, if there is one.
pub fn installed_exe(runtimes: &Path, executable: &str) -> Option<PathBuf> {
    match status(runtimes, executable) {
        RuntimeStatus::Installed { exe, .. } => Some(exe),
        _ => None,
    }
}

/// Inspect `runtimes/piper/<version>/`. The newest version folder wins; `.part` folders
/// (interrupted installs) are ignored.
pub fn status(runtimes: &Path, executable: &str) -> RuntimeStatus {
    let Ok(rd) = std::fs::read_dir(piper_root(runtimes)) else {
        return RuntimeStatus::NotInstalled;
    };
    let mut versions: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.ends_with(".part"))
        .collect();
    versions.sort();
    let Some(version) = versions.pop() else {
        return RuntimeStatus::NotInstalled;
    };
    let exe = exe_in(&piper_root(runtimes).join(&version), executable);
    if exe.is_file() {
        RuntimeStatus::Installed { version, exe }
    } else {
        RuntimeStatus::Broken {
            version,
            reason: format!("{} is missing", exe.display()),
        }
    }
}

/// Download, verify, unpack and smoke-test the runtime. The final folder appears only when
/// everything succeeded; any failure leaves no half-installed runtime behind.
pub fn install(
    runtimes: &Path,
    tmp: &Path,
    src: &Source,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf, TtsError> {
    let root = piper_root(runtimes);
    let final_dir = root.join(&src.version);
    let staging = root.join(format!("{}.part", src.version));
    let archive = tmp.join(&src.file_name);
    let cleanup = |archive: &Path, staging: &Path| {
        let _ = std::fs::remove_file(archive);
        let _ = std::fs::remove_dir_all(staging);
    };
    std::fs::create_dir_all(&root).map_err(|e| TtsError::Io(e.to_string()))?;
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
        extract_tar_gz(&archive, &staging, ExtractLimits::default())
    };
    if let Err(e) = unpacked {
        cleanup(&archive, &staging);
        return Err(e.into());
    }
    let staged_exe = exe_in(&staging, &src.executable);
    if !staged_exe.is_file() {
        cleanup(&archive, &staging);
        return Err(TtsError::RuntimeUnusable(
            "The downloaded Piper package does not contain the speech engine. Try installing again.".into(),
        ));
    }
    // Smoke test the staged copy before it becomes the installed one.
    if let Err(e) = PiperEngine::new(&staged_exe).dialect() {
        cleanup(&archive, &staging);
        return Err(TtsError::RuntimeUnusable(format!(
            "The installed speech engine does not start on this computer. ({e})"
        )));
    }
    let _ = std::fs::remove_dir_all(&final_dir);
    std::fs::rename(&staging, &final_dir).map_err(|e| {
        cleanup(&archive, &staging);
        TtsError::Io(e.to_string())
    })?;
    let _ = std::fs::remove_file(&archive);
    Ok(exe_in(&final_dir, &src.executable))
}

/// Remove the managed runtime (only ever inside `runtimes/piper/`).
pub fn uninstall(runtimes: &Path) -> Result<(), TtsError> {
    let root = piper_root(runtimes);
    if root.exists() {
        std::fs::remove_dir_all(&root).map_err(|e| TtsError::Io(e.to_string()))?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomRuntime {
    pub exe: PathBuf,
    pub dialect: Dialect,
}

/// Check a user-chosen executable by running `--help`. Nothing is written to its folder.
pub fn validate_custom(exe: &Path) -> Result<CustomRuntime, TtsError> {
    let meta = exe
        .metadata()
        .map_err(|_| TtsError::RuntimeMissing(exe.to_path_buf()))?;
    if !meta.is_file() {
        return Err(TtsError::RuntimeUnusable(format!(
            "{} is not a file. Choose the piper executable itself.",
            exe.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(TtsError::RuntimeUnusable(format!(
                "{} is not marked as runnable.",
                exe.display()
            )));
        }
    }
    let engine = PiperEngine::new(exe);
    let dialect = engine.dialect()?;
    // `--help` of an unrelated program also succeeds; require Piper's model flag.
    let help = engine.run_help()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&help.stdout),
        String::from_utf8_lossy(&help.stderr)
    );
    if !text.contains("--model") {
        return Err(TtsError::RuntimeUnusable(format!(
            "{} does not look like Piper (its help has no --model option).",
            exe.display()
        )));
    }
    Ok(CustomRuntime {
        exe: exe.to_path_buf(),
        dialect,
    })
}

/// A health summary with a message the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeHealth {
    pub ok: bool,
    pub code: &'static str,
    pub message: String,
}

pub fn diagnose_runtime(exe: Option<&Path>) -> RuntimeHealth {
    let Some(exe) = exe else {
        return RuntimeHealth { ok: false, code: "PIPER_MISSING", message: "The speech engine is not installed. Install it from Settings, or choose your own Piper.".into() };
    };
    match validate_custom(exe) {
        Ok(r) => RuntimeHealth {
            ok: true,
            code: "OK",
            message: format!("Piper is ready ({:?} command line).", r.dialect),
        },
        Err(e) => RuntimeHealth {
            ok: false,
            code: e.code().as_str(),
            message: e.to_string(),
        },
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    const FAKE_SCRIPT: &[u8] =
        b"#!/bin/sh\necho 'usage: piper [options]\n  -m FILE --model FILE'\n";

    fn archive(bytes_for_exe: &[u8], exe_name: &str) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let enc = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
            let mut b = tar::Builder::new(enc);
            let mut h = tar::Header::new_gnu();
            h.set_size(bytes_for_exe.len() as u64);
            h.set_mode(0o755);
            h.set_entry_type(tar::EntryType::Regular);
            b.append_data(&mut h, format!("piper/{exe_name}"), bytes_for_exe)
                .expect("append");
            b.into_inner().expect("finish").finish().expect("gz");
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
        format!("http://127.0.0.1:{port}/piper.tar.gz")
    }

    fn source(body: &[u8], sha_of: &[u8]) -> Source {
        Source {
            url: serve(body.to_vec()),
            file_name: "piper.tar.gz".into(),
            size_bytes: body.len() as u64,
            sha256: Sha256::digest(sha_of)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            executable: "piper".into(),
            version: "1.0-test".into(),
            allow_loopback_http: true,
        }
    }

    fn dirs() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().expect("dir");
        let (r, t) = (d.path().join("runtimes"), d.path().join("tmp"));
        (d, r, t)
    }

    #[test]
    fn managed_install_works_end_to_end_and_can_be_removed() {
        let (_d, runtimes, tmp) = dirs();
        let body = archive(FAKE_SCRIPT, "piper");
        let src = source(&body, &body);
        assert_eq!(status(&runtimes, "piper"), RuntimeStatus::NotInstalled);
        let mut progressed = false;
        let exe = install(&runtimes, &tmp, &src, &CancelToken::new(), &mut |_| {
            progressed = true
        })
        .expect("install");
        assert!(progressed && exe.is_file());
        assert_eq!(
            status(&runtimes, "piper"),
            RuntimeStatus::Installed {
                version: "1.0-test".into(),
                exe: exe.clone()
            }
        );
        assert!(diagnose_runtime(Some(&exe)).ok);
        assert!(
            !tmp.join("piper.tar.gz").exists(),
            "the archive is deleted after install"
        );
        uninstall(&runtimes).expect("uninstall");
        assert_eq!(status(&runtimes, "piper"), RuntimeStatus::NotInstalled);
        uninstall(&runtimes).expect("idempotent");
    }

    #[test]
    fn a_corrupted_download_is_rejected_with_a_clear_error() {
        let (_d, runtimes, tmp) = dirs();
        let body = archive(FAKE_SCRIPT, "piper");
        let src = source(&body, b"something else entirely");
        let err =
            install(&runtimes, &tmp, &src, &CancelToken::new(), &mut |_| {}).expect_err("corrupt");
        assert!(
            matches!(&err, TtsError::Checksum(m) if m.contains("checksum")),
            "{err:?}"
        );
        assert_eq!(err.code(), n2a_core::ErrorCode::ChecksumMismatch);
        assert_eq!(status(&runtimes, "piper"), RuntimeStatus::NotInstalled);
        assert!(!tmp.join("piper.tar.gz").exists());
    }

    #[test]
    fn a_package_without_the_executable_or_that_does_not_start_is_not_installed() {
        let (_d, runtimes, tmp) = dirs();
        let body = archive(b"x", "other-name");
        let err = install(
            &runtimes,
            &tmp,
            &source(&body, &body),
            &CancelToken::new(),
            &mut |_| {},
        )
        .expect_err("no exe");
        assert!(matches!(err, TtsError::RuntimeUnusable(_)));
        let body = archive(b"not a program", "piper");
        let err = install(
            &runtimes,
            &tmp,
            &source(&body, &body),
            &CancelToken::new(),
            &mut |_| {},
        )
        .expect_err("won't start");
        assert!(
            matches!(err, TtsError::RuntimeUnusable(_) | TtsError::Spawn(_)),
            "{err:?}"
        );
        assert_eq!(status(&runtimes, "piper"), RuntimeStatus::NotInstalled);
        assert!(!runtimes.join("piper/1.0-test.part").exists());
    }

    #[test]
    fn interrupted_installs_and_missing_executables_are_reported() {
        let (_d, runtimes, _) = dirs();
        std::fs::create_dir_all(runtimes.join("piper/1.0.part")).expect("mk");
        assert_eq!(status(&runtimes, "piper"), RuntimeStatus::NotInstalled);
        std::fs::create_dir_all(runtimes.join("piper/1.0/piper")).expect("mk");
        assert!(matches!(
            status(&runtimes, "piper"),
            RuntimeStatus::Broken { .. }
        ));
    }

    #[test]
    fn custom_runtime_validation_gives_actionable_errors_and_writes_nothing() {
        let d = tempfile::tempdir().expect("dir");
        assert!(matches!(
            validate_custom(&d.path().join("nope")),
            Err(TtsError::RuntimeMissing(_))
        ));
        assert!(matches!(
            validate_custom(d.path()),
            Err(TtsError::RuntimeUnusable(_))
        ));
        let other = d.path().join("other");
        std::fs::write(&other, "#!/bin/sh\necho hello\n").expect("write");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o644)).expect("chmod");
        assert!(
            matches!(validate_custom(&other), Err(TtsError::RuntimeUnusable(m)) if m.contains("runnable"))
        );
        std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert!(
            matches!(validate_custom(&other), Err(TtsError::RuntimeUnusable(m)) if m.contains("does not look like Piper"))
        );
        let before = std::fs::read_dir(d.path()).expect("ls").count();
        let good = d.path().join("good");
        std::fs::write(&good, FAKE_SCRIPT).expect("write");
        std::fs::set_permissions(&good, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert_eq!(
            validate_custom(&good).expect("valid").dialect,
            Dialect::Legacy
        );
        assert_eq!(
            std::fs::read_dir(d.path()).expect("ls").count(),
            before + 1,
            "only the file we made"
        );
        assert!(
            !diagnose_runtime(None).ok && diagnose_runtime(None).message.contains("not installed")
        );
    }
}
