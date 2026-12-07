//! The voice catalog (architecture §6.4, ADR-018): `voices.json` from `rhasspy/piper-voices`,
//! a bundled snapshot for offline use, and an ETag refresh cached in the data directory.

use std::collections::BTreeMap;
use std::path::Path;

use n2a_fetch::{Fetched, get_if_changed};
use serde::Deserialize;

use crate::engine::TtsError;

pub const CATALOG_URL: &str =
    "https://huggingface.co/rhasspy/piper-voices/resolve/main/voices.json";
pub const VOICE_BASE_URL: &str = "https://huggingface.co/rhasspy/piper-voices/resolve/main/";
const BUNDLED: &str = include_str!("../data/voices.json");
const CACHE_FILE: &str = "voices.json";
const ETAG_FILE: &str = "voices.etag";
const MAX_CATALOG_BYTES: u64 = 16 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Language {
    pub code: String,
    pub family: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub name_native: String,
    pub name_english: String,
    #[serde(default)]
    pub country_english: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CatalogFile {
    pub size_bytes: u64,
    pub md5_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CatalogVoice {
    pub key: String,
    pub name: String,
    pub language: Language,
    pub quality: String,
    #[serde(default = "one")]
    pub num_speakers: u32,
    /// Path under the repository root, for example `en/en_US/lessac/low/en_US-lessac-low.onnx`.
    pub files: BTreeMap<String, CatalogFile>,
}

fn one() -> u32 {
    1
}

impl CatalogVoice {
    /// Total bytes of the model and its settings file (what an install downloads).
    pub fn download_size(&self) -> u64 {
        self.files
            .iter()
            .filter(|(p, _)| is_model_file(p))
            .map(|(_, f)| f.size_bytes)
            .sum()
    }

    /// The licence information for this voice, shown before download.
    pub fn model_card_url(&self) -> Option<String> {
        self.files
            .keys()
            .find(|p| p.ends_with("MODEL_CARD"))
            .map(|p| format!("{VOICE_BASE_URL}{p}"))
    }
}

pub(crate) fn is_model_file(path: &str) -> bool {
    path.ends_with(".onnx") || path.ends_with(".onnx.json")
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub voices: Vec<CatalogVoice>,
}

#[derive(Debug, Clone, Default)]
pub struct Query {
    /// Matches the name, key and the English or native language name, case-insensitively.
    pub text: String,
    /// A language family such as `en`.
    pub family: Option<String>,
    pub quality: Option<String>,
    pub multi_speaker: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshOutcome {
    Updated { voices: usize },
    UpToDate,
}

impl Catalog {
    pub fn parse(json: &str) -> Result<Catalog, TtsError> {
        let map: BTreeMap<String, CatalogVoice> = serde_json::from_str(json)
            .map_err(|e| TtsError::Download(format!("The voice list is not valid: {e}")))?;
        let voices: Vec<CatalogVoice> = map.into_values().collect();
        if voices.is_empty() {
            return Err(TtsError::Download("The voice list is empty.".into()));
        }
        Ok(Catalog { voices })
    }

    /// The snapshot shipped with the app.
    pub fn bundled() -> Catalog {
        Catalog::parse(BUNDLED).unwrap_or_default()
    }

    /// The cached catalog if there is a valid one, otherwise the bundled snapshot.
    pub fn load(cache_dir: &Path) -> Catalog {
        std::fs::read_to_string(cache_dir.join(CACHE_FILE))
            .ok()
            .and_then(|t| Catalog::parse(&t).ok())
            .unwrap_or_else(Catalog::bundled)
    }

    pub fn get(&self, key: &str) -> Option<&CatalogVoice> {
        self.voices.iter().find(|v| v.key == key)
    }

    /// Distinct language families with their English names, for the filter control.
    pub fn languages(&self) -> Vec<(String, String)> {
        let mut m: BTreeMap<String, String> = BTreeMap::new();
        for v in &self.voices {
            m.entry(v.language.family.clone())
                .or_insert_with(|| v.language.name_english.clone());
        }
        m.into_iter().collect()
    }

    pub fn search(&self, q: &Query) -> Vec<&CatalogVoice> {
        let needle = q.text.trim().to_lowercase();
        self.voices
            .iter()
            .filter(|v| {
                q.family
                    .as_deref()
                    .is_none_or(|f| v.language.family.eq_ignore_ascii_case(f))
                    && q.quality
                        .as_deref()
                        .is_none_or(|x| v.quality.eq_ignore_ascii_case(x))
                    && q.multi_speaker.is_none_or(|m| (v.num_speakers > 1) == m)
                    && (needle.is_empty()
                        || [
                            &v.name,
                            &v.key,
                            &v.language.name_english,
                            &v.language.name_native,
                            &v.language.country_english,
                            &v.language.code,
                        ]
                        .iter()
                        .any(|f| f.to_lowercase().contains(&needle)))
            })
            .collect()
    }

    /// Re-download the catalog if it changed (ETag), validating it before it replaces the cache.
    pub fn refresh(
        cache_dir: &Path,
        url: &str,
        allow_loopback_http: bool,
    ) -> Result<RefreshOutcome, TtsError> {
        std::fs::create_dir_all(cache_dir).map_err(|e| TtsError::Io(e.to_string()))?;
        let etag_path = cache_dir.join(ETAG_FILE);
        let cache_path = cache_dir.join(CACHE_FILE);
        // An ETag is only meaningful alongside the file it describes.
        let etag = if cache_path.is_file() {
            std::fs::read_to_string(&etag_path).ok()
        } else {
            None
        };
        match get_if_changed(
            url,
            etag.as_deref().map(str::trim),
            MAX_CATALOG_BYTES,
            allow_loopback_http,
        )? {
            Fetched::NotModified => Ok(RefreshOutcome::UpToDate),
            Fetched::Body { bytes, etag } => {
                let text = String::from_utf8(bytes)
                    .map_err(|_| TtsError::Download("The voice list is not valid text.".into()))?;
                let catalog = Catalog::parse(&text)?;
                let part = cache_dir.join("voices.json.part");
                std::fs::write(&part, &text).map_err(|e| TtsError::Io(e.to_string()))?;
                std::fs::rename(&part, &cache_path).map_err(|e| TtsError::Io(e.to_string()))?;
                match etag {
                    Some(e) => {
                        std::fs::write(&etag_path, e).map_err(|e| TtsError::Io(e.to_string()))?
                    }
                    None => {
                        let _ = std::fs::remove_file(&etag_path);
                    }
                }
                Ok(RefreshOutcome::Updated {
                    voices: catalog.voices.len(),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    fn keys(v: Vec<&CatalogVoice>) -> Vec<String> {
        v.into_iter().map(|v| v.key.clone()).collect()
    }

    #[test]
    fn the_bundled_snapshot_parses() {
        let c = Catalog::bundled();
        assert_eq!(c.voices.len(), 190);
        let v = c.get("en_US-lessac-low").expect("lessac");
        assert_eq!(
            (
                v.quality.as_str(),
                v.num_speakers,
                v.language.family.as_str()
            ),
            ("low", 1, "en")
        );
        assert_eq!(v.download_size(), 63_201_294 + 4_882);
        assert!(
            v.model_card_url()
                .expect("card")
                .ends_with("en/en_US/lessac/low/MODEL_CARD")
        );
        assert!(
            c.languages()
                .iter()
                .any(|(f, n)| f == "en" && n == "English")
        );
    }

    #[test]
    fn search_covers_name_key_language_and_filters() {
        let c = Catalog::bundled();
        let by_name = keys(c.search(&Query {
            text: "LESSAC".into(),
            ..Query::default()
        }));
        assert!(
            by_name.contains(&"en_US-lessac-low".to_string())
                && by_name.iter().all(|k| k.contains("lessac"))
        );
        assert!(
            !c.search(&Query {
                text: "german".into(),
                ..Query::default()
            })
            .is_empty()
        );
        let en_high = c.search(&Query {
            family: Some("en".into()),
            quality: Some("high".into()),
            ..Query::default()
        });
        assert!(
            !en_high.is_empty()
                && en_high
                    .iter()
                    .all(|v| v.language.family == "en" && v.quality == "high")
        );
        let multi = c.search(&Query {
            multi_speaker: Some(true),
            ..Query::default()
        });
        assert!(!multi.is_empty() && multi.iter().all(|v| v.num_speakers > 1));
        assert!(
            c.search(&Query {
                text: "zzzz-no-such-voice".into(),
                ..Query::default()
            })
            .is_empty()
        );
        assert_eq!(c.search(&Query::default()).len(), 190);
    }

    #[test]
    fn invalid_catalogs_are_rejected_and_the_cache_falls_back_to_the_snapshot() {
        assert!(Catalog::parse("{}").is_err());
        assert!(Catalog::parse("[1]").is_err());
        let d = tempfile::tempdir().expect("dir");
        assert_eq!(Catalog::load(d.path()).voices.len(), 190);
        std::fs::write(d.path().join("voices.json"), "garbage").expect("write");
        assert_eq!(Catalog::load(d.path()).voices.len(), 190);
    }

    fn serve_catalog(body: &'static str, requests: usize) -> String {
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = l.local_addr().expect("addr").port();
        std::thread::spawn(move || {
            for _ in 0..requests {
                let Ok((mut s, _)) = l.accept() else { return };
                let mut r = BufReader::new(s.try_clone().expect("clone"));
                let (mut line, mut inm) = (String::new(), false);
                while r.read_line(&mut line).map(|n| n > 2).unwrap_or(false) {
                    inm |= line
                        .to_ascii_lowercase()
                        .starts_with("if-none-match: \"e1\"");
                    line.clear();
                }
                let _ = if inm {
                    write!(s, "HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n")
                } else {
                    write!(
                        s,
                        "HTTP/1.1 200 OK\r\nETag: \"e1\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                };
            }
        });
        format!("http://127.0.0.1:{port}/voices.json")
    }

    const TINY: &str = r#"{"x-a-low":{"key":"x-a-low","name":"a","language":{"code":"xx","family":"xx","name_english":"Xish"},"quality":"low","files":{}}}"#;

    #[test]
    fn refresh_caches_with_an_etag_and_then_reports_up_to_date() {
        let d = tempfile::tempdir().expect("dir");
        let url = serve_catalog(TINY, 2);
        assert_eq!(
            Catalog::refresh(d.path(), &url, true).expect("first"),
            RefreshOutcome::Updated { voices: 1 }
        );
        assert_eq!(Catalog::load(d.path()).voices.len(), 1);
        assert_eq!(
            Catalog::refresh(d.path(), &url, true).expect("second"),
            RefreshOutcome::UpToDate
        );
    }

    #[test]
    fn a_bad_refresh_keeps_the_previous_cache() {
        let d = tempfile::tempdir().expect("dir");
        let ok = serve_catalog(TINY, 1);
        Catalog::refresh(d.path(), &ok, true).expect("seed");
        let bad = serve_catalog("not json", 1);
        std::fs::remove_file(d.path().join("voices.etag")).expect("rm etag");
        assert!(Catalog::refresh(d.path(), &bad, true).is_err());
        assert_eq!(Catalog::load(d.path()).voices.len(), 1);
        assert!(!d.path().join("voices.json.part").exists());
    }
}
