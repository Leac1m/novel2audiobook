//! A structured diagnostics report (ADR-010): versions, paths and runtime status. Piper and
//! FFmpeg status are filled in by later tasks; everything here is plain data.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::db::Store;
use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeState {
    /// Nobody has looked yet.
    NotChecked,
    Ok,
    Missing,
    /// Present but unusable (wrong version, missing encoder, will not start).
    Broken,
}

impl RuntimeState {
    fn label(self) -> &'static str {
        match self {
            RuntimeState::NotChecked => "not checked",
            RuntimeState::Ok => "ok",
            RuntimeState::Missing => "missing",
            RuntimeState::Broken => "broken",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeStatus {
    pub state: RuntimeState,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub detail: Option<String>,
}

impl RuntimeStatus {
    pub fn not_checked() -> Self {
        Self {
            state: RuntimeState::NotChecked,
            path: None,
            version: None,
            detail: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostics {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub data_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub library_db: PathBuf,
    pub schema_version: u32,
    pub book_count: u64,
    pub piper: RuntimeStatus,
    pub ffmpeg: RuntimeStatus,
    /// Free-form additions from other crates (voice counts, output root, and so on).
    pub extra: BTreeMap<String, String>,
}

impl Diagnostics {
    /// Gather what the store knows. Runtime status starts as `NotChecked`.
    pub fn collect(store: &Store, app_version: &str) -> Result<Self> {
        let book_count = store.list_books()?.len() as u64;
        Ok(Self {
            app_version: app_version.to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            data_dir: store.dirs().data().to_path_buf(),
            logs_dir: store.dirs().logs(),
            library_db: store.dirs().library_db(),
            schema_version: store.schema_version()?,
            book_count,
            piper: RuntimeStatus::not_checked(),
            ffmpeg: RuntimeStatus::not_checked(),
            extra: BTreeMap::new(),
        })
    }

    /// A text summary for "Copy diagnostics". Pass the user's home directory to replace it
    /// with `~` so the text can be shared without revealing the account name.
    pub fn to_text(&self, home: Option<&Path>) -> String {
        let mut s = String::new();
        let mut line = |k: &str, v: String| s.push_str(&format!("{k}: {v}\n"));
        line("novel2audiobook", self.app_version.clone());
        line("system", format!("{} {}", self.os, self.arch));
        line("data folder", self.data_dir.display().to_string());
        line("logs folder", self.logs_dir.display().to_string());
        line(
            "library",
            format!(
                "{} (schema {}, {} books)",
                self.library_db.display(),
                self.schema_version,
                self.book_count
            ),
        );
        for (name, r) in [("piper", &self.piper), ("ffmpeg", &self.ffmpeg)] {
            let mut v = r.state.label().to_string();
            if let Some(ver) = &r.version {
                v.push_str(&format!(", version {ver}"));
            }
            if let Some(p) = &r.path {
                v.push_str(&format!(", {}", p.display()));
            }
            if let Some(d) = &r.detail {
                v.push_str(&format!(" ({d})"));
            }
            line(name, v);
        }
        for (k, v) in &self.extra {
            line(k, v.clone());
        }
        redact_home(&s, home)
    }
}

/// Replace every occurrence of the home directory path with `~`.
pub fn redact_home(text: &str, home: Option<&Path>) -> String {
    match home.and_then(Path::to_str).filter(|h| h.len() > 1) {
        Some(h) => text.replace(h, "~"),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::books::test_support::{sample_book, temp_store};

    #[test]
    fn collect_reads_the_store() {
        let (_t, s) = temp_store();
        s.insert_book(&sample_book("d")).expect("book");
        let d = Diagnostics::collect(&s, "0.1.0").expect("collect");
        assert_eq!((d.schema_version, d.book_count), (1, 1));
        assert_eq!(d.library_db, s.dirs().library_db());
        assert_eq!(d.piper, RuntimeStatus::not_checked());
        assert_eq!(d.os, std::env::consts::OS);
    }

    #[test]
    fn text_lists_status_and_redacts_the_home_directory() {
        let (t, s) = temp_store();
        let mut d = Diagnostics::collect(&s, "0.1.0").expect("collect");
        d.piper = RuntimeStatus {
            state: RuntimeState::Ok,
            path: Some(t.path().join("runtimes").join("piper").join("piper")),
            version: Some("2023.11.14-2".into()),
            detail: None,
        };
        d.ffmpeg = RuntimeStatus {
            state: RuntimeState::Missing,
            path: None,
            version: None,
            detail: Some("not on PATH".into()),
        };
        d.extra.insert("voices installed".into(), "3".into());
        let text = d.to_text(Some(t.path()));
        assert!(text.contains("novel2audiobook: 0.1.0"));
        let sep = std::path::MAIN_SEPARATOR;
        assert!(
            text.contains(&format!(
                "piper: ok, version 2023.11.14-2, ~{sep}runtimes{sep}piper{sep}piper"
            )),
            "{text}"
        );
        assert!(text.contains("ffmpeg: missing (not on PATH)"));
        assert!(text.contains("voices installed: 3"));
        assert!(
            !text.contains(t.path().to_str().expect("utf8")),
            "home path must not leak:\n{text}"
        );
        assert!(d.to_text(None).contains(t.path().to_str().expect("utf8")));
    }

    #[test]
    fn redaction_ignores_empty_or_root_homes() {
        assert_eq!(redact_home("/a/b", Some(Path::new("/"))), "/a/b");
        assert_eq!(redact_home("/a/b", Some(Path::new(""))), "/a/b");
        assert_eq!(
            redact_home("/home/x/y /home/x", Some(Path::new("/home/x"))),
            "~/y ~"
        );
    }

    #[test]
    fn serialises_for_the_ui() {
        let (_t, s) = temp_store();
        let d = Diagnostics::collect(&s, "0.1.0").expect("collect");
        let json = serde_json::to_value(&d).expect("json");
        assert_eq!(json["piper"]["state"], "not_checked");
        assert_eq!(
            serde_json::from_value::<Diagnostics>(json).expect("back"),
            d
        );
    }
}
