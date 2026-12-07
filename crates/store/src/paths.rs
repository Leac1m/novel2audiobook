//! Resolution of the app data directory and the paths inside it (architecture §3).

use std::path::{Path, PathBuf};

use n2a_core::BookId;

use crate::error::{Result, StoreError};

/// Environment variable that overrides the data directory (tests and the CLI).
pub const DATA_DIR_ENV: &str = "N2A_DATA_DIR";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDirs {
    data: PathBuf,
}

impl AppDirs {
    /// Use an explicit data directory.
    pub fn at(data: impl Into<PathBuf>) -> Self {
        Self { data: data.into() }
    }

    /// `N2A_DATA_DIR` if set and non-empty, otherwise the platform data directory
    /// (`~/.local/share/novel2audiobook`, `%APPDATA%\novel2audiobook`).
    pub fn resolve() -> Result<Self> {
        Self::resolve_with(std::env::var_os(DATA_DIR_ENV))
    }

    fn resolve_with(over: Option<std::ffi::OsString>) -> Result<Self> {
        if let Some(v) = over.filter(|v| !v.is_empty()) {
            return Ok(Self::at(PathBuf::from(v)));
        }
        directories::ProjectDirs::from("", "", "novel2audiobook")
            .map(|d| Self::at(d.data_dir()))
            .ok_or_else(|| StoreError::InvalidData("no home directory is available".into()))
    }

    pub fn data(&self) -> &Path {
        &self.data
    }
    pub fn library_db(&self) -> PathBuf {
        self.data.join("library.db")
    }
    pub fn projects(&self) -> PathBuf {
        self.data.join("projects")
    }
    pub fn project_dir(&self, book: BookId) -> PathBuf {
        self.projects().join(book.to_string())
    }
    pub fn source_epub(&self, book: BookId) -> PathBuf {
        self.project_dir(book).join("source.epub")
    }
    pub fn cover(&self, book: BookId, ext: &str) -> PathBuf {
        self.project_dir(book).join(format!("cover.{ext}"))
    }
    pub fn runtimes(&self) -> PathBuf {
        self.data.join("runtimes")
    }
    pub fn voices(&self) -> PathBuf {
        self.data.join("voices")
    }
    pub fn catalog(&self) -> PathBuf {
        self.data.join("catalog")
    }
    pub fn tmp(&self) -> PathBuf {
        self.data.join("tmp")
    }
    pub fn logs(&self) -> PathBuf {
        self.data.join("logs")
    }

    /// Create the directory skeleton.
    pub fn ensure_created(&self) -> Result<()> {
        for d in [
            self.data.clone(),
            self.projects(),
            self.runtimes(),
            self.voices(),
            self.catalog(),
            self.tmp(),
            self.logs(),
        ] {
            std::fs::create_dir_all(d)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_wins_and_empty_is_ignored() {
        let a = AppDirs::resolve_with(Some("/tmp/x-n2a".into())).expect("dirs");
        assert_eq!(a.data(), Path::new("/tmp/x-n2a"));
        let platform = AppDirs::resolve_with(Some("".into())).expect("dirs");
        assert!(
            platform.data().ends_with("novel2audiobook")
                || platform
                    .data()
                    .to_string_lossy()
                    .contains("novel2audiobook")
        );
        assert_eq!(AppDirs::resolve_with(None).expect("dirs"), platform);
    }

    #[test]
    fn paths_follow_the_documented_layout() {
        let a = AppDirs::at("/d");
        let b = BookId::new();
        assert_eq!(a.library_db(), Path::new("/d/library.db"));
        assert_eq!(
            a.source_epub(b),
            Path::new("/d/projects")
                .join(b.to_string())
                .join("source.epub")
        );
        assert_eq!(
            a.cover(b, "png").file_name().and_then(|n| n.to_str()),
            Some("cover.png")
        );
        assert_eq!(a.voices(), Path::new("/d/voices"));
    }

    #[test]
    fn ensure_created_makes_every_directory() {
        let t = tempfile::tempdir().expect("tempdir");
        let a = AppDirs::at(t.path().join("data"));
        a.ensure_created().expect("create");
        a.ensure_created().expect("idempotent");
        for d in [
            a.projects(),
            a.runtimes(),
            a.voices(),
            a.catalog(),
            a.tmp(),
            a.logs(),
        ] {
            assert!(d.is_dir(), "{d:?}");
        }
    }
}
