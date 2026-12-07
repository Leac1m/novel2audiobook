//! Installed voices: install and remove managed ones, and scan managed and custom folders
//! (architecture §6.4). Only `<data>/voices/` is ever written or deleted.

use std::path::{Path, PathBuf};

use n2a_fetch::{CancelToken, Checksums, DownloadOptions, Progress, download};

use crate::catalog::{CatalogVoice, is_model_file};
use crate::engine::{TtsError, VoiceRef};
use crate::model::{ModelInfo, load_model_info};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledVoice {
    pub key: String,
    pub model: PathBuf,
    pub config: PathBuf,
    /// In the app's own voices folder (removable) rather than a custom folder.
    pub managed: bool,
    /// The parsed settings, or why the voice cannot be used.
    pub compat: Result<ModelInfo, String>,
}

impl InstalledVoice {
    pub fn voice_ref(&self) -> VoiceRef {
        VoiceRef {
            key: self.key.clone(),
            model: self.model.clone(),
            config: self.config.clone(),
        }
    }
}

fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Download a voice into `<voices>/<key>/`. The folder appears only when every file
/// verified (size and MD5 from the catalog) and the settings parse.
pub fn install_voice(
    voices: &Path,
    base_url: &str,
    voice: &CatalogVoice,
    allow_loopback_http: bool,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<InstalledVoice, TtsError> {
    if !safe_name(&voice.key) {
        return Err(TtsError::Download(format!(
            "The voice name “{}” is not valid.",
            voice.key
        )));
    }
    let final_dir = voices.join(&voice.key);
    let staging = voices.join(format!("{}.part", voice.key));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| TtsError::Io(e.to_string()))?;
    let fail = |e: TtsError| {
        let _ = std::fs::remove_dir_all(&staging);
        e
    };

    // Model, settings, and the licence card when the catalog lists one.
    let wanted: Vec<_> = voice
        .files
        .iter()
        .filter(|(p, _)| is_model_file(p) || p.ends_with("MODEL_CARD"))
        .collect();
    let total: u64 = wanted.iter().map(|(_, f)| f.size_bytes).sum();
    let mut done_before = 0u64;
    for (path, info) in wanted {
        let name = path.rsplit('/').next().unwrap_or(path);
        if !safe_name(name) && name != "MODEL_CARD" {
            return Err(fail(TtsError::Download(format!(
                "The voice file name “{name}” is not valid."
            ))));
        }
        let opts = DownloadOptions {
            checksums: Checksums {
                sha256: None,
                md5: Some(info.md5_digest.clone()),
                size: Some(info.size_bytes),
            },
            allow_loopback_http,
        };
        let offset = done_before;
        download(
            &format!("{base_url}{path}"),
            &staging.join(name),
            &opts,
            cancel,
            &mut |p| {
                on_progress(Progress {
                    downloaded: offset + p.downloaded,
                    total: Some(total),
                });
            },
        )
        .map_err(|e| fail(e.into()))?;
        done_before += info.size_bytes;
    }
    let model = staging.join(format!("{}.onnx", voice.key));
    let probe = VoiceRef::new(&voice.key, &model);
    let info = load_model_info(&probe).map_err(|e| {
        fail(match e {
            TtsError::VoiceMissing(_) => {
                TtsError::Download("The voice download was incomplete.".into())
            }
            other => other,
        })
    })?;
    let _ = std::fs::remove_dir_all(&final_dir);
    std::fs::rename(&staging, &final_dir).map_err(|e| fail(TtsError::Io(e.to_string())))?;
    let model = final_dir.join(format!("{}.onnx", voice.key));
    Ok(InstalledVoice {
        key: voice.key.clone(),
        config: PathBuf::from(format!("{}.json", model.display())),
        model,
        managed: true,
        compat: Ok(info),
    })
}

/// Delete a managed voice. Refuses names that could point outside the voices folder.
pub fn remove_voice(voices: &Path, key: &str) -> Result<bool, TtsError> {
    if !safe_name(key) {
        return Err(TtsError::Download(format!(
            "The voice name “{key}” is not valid."
        )));
    }
    let dir = voices.join(key);
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() => {
            std::fs::remove_dir_all(&dir).map_err(|e| TtsError::Io(e.to_string()))?;
            Ok(true)
        }
        Ok(_) => Err(TtsError::Io(format!(
            "{} is not a voice folder.",
            dir.display()
        ))),
        Err(_) => Ok(false),
    }
}

/// Find `*.onnx` files (with a sibling `.onnx.json`) under `dir`, up to three levels deep.
/// Symbolic links are not followed.
pub fn scan_voices(dir: &Path, managed: bool) -> Vec<InstalledVoice> {
    fn walk(dir: &Path, depth: u32, managed: bool, out: &mut Vec<InstalledVoice>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let path = e.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                if depth < 3 && !e.file_name().to_string_lossy().ends_with(".part") {
                    walk(&path, depth + 1, managed, out);
                }
            } else if meta.is_file() && path.extension().is_some_and(|x| x == "onnx") {
                let key = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let v = VoiceRef::new(&key, &path);
                let compat = load_model_info(&v).map_err(|e| e.to_string());
                out.push(InstalledVoice {
                    key,
                    model: path,
                    config: v.config,
                    managed,
                    compat,
                });
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, 0, managed, &mut out);
    out
}

/// Managed voices plus voices from the user's custom folders; a managed key wins over a
/// custom voice with the same key.
pub fn all_voices(managed_dir: &Path, custom_dirs: &[PathBuf]) -> Vec<InstalledVoice> {
    let mut out = scan_voices(managed_dir, true);
    for d in custom_dirs {
        for v in scan_voices(d, false) {
            if !out.iter().any(|o| o.key == v.key) {
                out.push(v);
            }
        }
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Catalog, CatalogFile};
    use md5::{Digest, Md5};
    use n2a_testkit::voice::write_fake_voice;
    use std::collections::BTreeMap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    fn md5(b: &[u8]) -> String {
        Md5::digest(b).iter().map(|x| format!("{x:02x}")).collect()
    }

    /// Serve `files` (path to body) for any number of requests until the process ends.
    fn serve(files: BTreeMap<String, Vec<u8>>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = l.local_addr().expect("addr").port();
        std::thread::spawn(move || {
            while let Ok((mut s, _)) = l.accept() {
                let mut r = BufReader::new(s.try_clone().expect("clone"));
                let mut first = String::new();
                let _ = r.read_line(&mut first);
                let mut line = String::new();
                while r.read_line(&mut line).map(|n| n > 2).unwrap_or(false) {
                    line.clear();
                }
                let path = first
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .trim_start_matches('/')
                    .to_string();
                match files.get(&path) {
                    Some(b) => {
                        let _ = write!(
                            s,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            b.len()
                        );
                        let _ = s.write_all(b);
                    }
                    None => {
                        let _ = write!(
                            s,
                            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        );
                    }
                }
            }
        });
        format!("http://127.0.0.1:{port}/")
    }

    struct Fixture {
        base: String,
        voice: CatalogVoice,
    }

    fn fixture(tamper: bool) -> Fixture {
        let t = tempfile::tempdir().expect("dir");
        let model_path = write_fake_voice(t.path(), "xx_XX-test-low", 22_050).expect("voice");
        let onnx = std::fs::read(&model_path).expect("read");
        let json = std::fs::read(format!("{}.json", model_path.display())).expect("read");
        let card = b"Licence: CC0".to_vec();
        let mut files = BTreeMap::new();
        let mut cat = BTreeMap::new();
        for (path, body) in [
            ("xx/xx_XX/test/low/xx_XX-test-low.onnx", &onnx),
            ("xx/xx_XX/test/low/xx_XX-test-low.onnx.json", &json),
            ("xx/xx_XX/test/low/MODEL_CARD", &card),
        ] {
            cat.insert(
                path.to_string(),
                CatalogFile {
                    size_bytes: body.len() as u64,
                    md5_digest: md5(body),
                },
            );
            let served = if tamper && path.ends_with(".onnx") {
                vec![0u8; body.len()]
            } else {
                body.clone()
            };
            files.insert(path.to_string(), served);
        }
        let voice = CatalogVoice {
            key: "xx_XX-test-low".into(),
            name: "test".into(),
            language: serde_json::from_str(
                r#"{"code":"xx_XX","family":"xx","name_english":"Xish"}"#,
            )
            .expect("lang"),
            quality: "low".into(),
            num_speakers: 1,
            files: cat,
        };
        Fixture {
            base: serve(files),
            voice,
        }
    }

    #[test]
    fn install_then_use_then_remove() {
        let f = fixture(false);
        let d = tempfile::tempdir().expect("dir");
        let voices = d.path().join("voices");
        let mut last = None;
        let v = install_voice(
            &voices,
            &f.base,
            &f.voice,
            true,
            &CancelToken::new(),
            &mut |p| last = Some(p),
        )
        .expect("install");
        assert!(v.managed && v.model.is_file() && v.config.is_file());
        assert_eq!(v.compat.as_ref().map(|i| i.sample_rate), Ok(22_050));
        assert!(voices.join("xx_XX-test-low/MODEL_CARD").is_file());
        let p = last.expect("progress");
        assert_eq!(Some(p.downloaded), p.total);
        // Used by the adapter.
        let engine = crate::PiperEngine::new(n2a_testkit::fake_piper_path().expect("fake-piper"));
        let text =
            n2a_core::PreparedText::new(1, vec![n2a_core::TextItem::Paragraph("Hello.".into())]);
        struct Count(u64);
        impl crate::PcmSink for Count {
            fn format(&mut self, _: u32, _: u16) {}
            fn write(&mut self, s: &[u8]) -> std::io::Result<()> {
                self.0 += s.len() as u64;
                Ok(())
            }
        }
        let mut c = Count(0);
        use crate::TtsEngine;
        engine
            .synthesize(
                &crate::SynthesisRequest {
                    voice: &v.voice_ref(),
                    text: &text,
                    settings: &crate::SpeechSettings::default(),
                },
                &mut c,
                &CancelToken::new(),
            )
            .expect("speak with installed voice");
        assert!(c.0 > 0);
        assert_eq!(scan_voices(&voices, true).len(), 1);
        assert!(remove_voice(&voices, "xx_XX-test-low").expect("remove"));
        assert!(!remove_voice(&voices, "xx_XX-test-low").expect("again"));
        assert!(scan_voices(&voices, true).is_empty());
    }

    #[test]
    fn a_tampered_download_is_rejected_and_leaves_nothing() {
        let f = fixture(true);
        let d = tempfile::tempdir().expect("dir");
        let err = install_voice(
            d.path(),
            &f.base,
            &f.voice,
            true,
            &CancelToken::new(),
            &mut |_| {},
        )
        .expect_err("md5");
        assert!(matches!(err, TtsError::Checksum(_)), "{err:?}");
        assert_eq!(
            std::fs::read_dir(d.path()).expect("ls").count(),
            0,
            "no staging or final folder remains"
        );
    }

    #[test]
    fn unsafe_names_never_reach_the_filesystem() {
        let d = tempfile::tempdir().expect("dir");
        let f = fixture(false);
        for bad in ["../evil", "a/b", "", ".hidden", "x y"] {
            let mut v = f.voice.clone();
            v.key = bad.into();
            assert!(
                install_voice(
                    d.path(),
                    &f.base,
                    &v,
                    true,
                    &CancelToken::new(),
                    &mut |_| {}
                )
                .is_err(),
                "{bad:?}"
            );
            assert!(remove_voice(d.path(), bad).is_err(), "{bad:?}");
        }
        let keep = d.path().join("keep");
        std::fs::create_dir(&keep).expect("mk");
        assert!(remove_voice(&d.path().join("sub"), "../keep").is_err());
        assert!(keep.exists());
    }

    #[test]
    fn external_voices_are_found_and_checked_for_compatibility() {
        let d = tempfile::tempdir().expect("dir");
        write_fake_voice(&d.path().join("a"), "good", 16_000).expect("voice");
        let bad = write_fake_voice(&d.path().join("deep/er"), "broken", 22_050).expect("voice");
        std::fs::write(format!("{}.json", bad.display()), "{}").expect("write");
        std::fs::write(d.path().join("orphan.onnx"), b"x").expect("write");
        let found = scan_voices(d.path(), false);
        let by = |k: &str| {
            found
                .iter()
                .find(|v| v.key == k)
                .unwrap_or_else(|| panic!("{k} not found"))
        };
        assert_eq!(found.len(), 3);
        assert_eq!(
            by("good").compat.as_ref().map(|i| i.sample_rate),
            Ok(16_000)
        );
        assert!(by("broken").compat.is_err() && by("orphan").compat.is_err());
        assert!(found.iter().all(|v| !v.managed));
    }

    #[test]
    fn managed_voices_win_over_custom_ones_with_the_same_key() {
        let d = tempfile::tempdir().expect("dir");
        write_fake_voice(&d.path().join("managed/k"), "k", 22_050).expect("voice");
        write_fake_voice(&d.path().join("custom"), "k", 16_000).expect("voice");
        write_fake_voice(&d.path().join("custom"), "other", 16_000).expect("voice");
        let all = all_voices(
            &d.path().join("managed"),
            &[d.path().join("custom"), d.path().join("missing")],
        );
        assert_eq!(
            all.iter()
                .map(|v| (v.key.as_str(), v.managed))
                .collect::<Vec<_>>(),
            vec![("k", true), ("other", false)]
        );
        let _ = Catalog::default();
    }
}
