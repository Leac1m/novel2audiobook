//! HTTPS download with progress, cancel and checksum verification, plus safe archive
//! extraction (architecture §5.1 path rules, §6.3). Everything is synchronous.

mod download;
mod extract;

pub use download::{
    CancelToken, Checksums, DownloadOptions, Fetched, Progress, download, get_if_changed,
};
pub use extract::{ExtractLimits, extract_tar_gz, extract_tar_xz, extract_zip};

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FetchError {
    #[error("only https downloads are allowed: {0}")]
    InsecureUrl(String),
    #[error("the download failed: {0}")]
    Network(String),
    #[error("the server answered with status {0}")]
    Status(u16),
    #[error("the download was cancelled")]
    Cancelled,
    #[error(
        "the downloaded file is not what was expected ({what}): expected {expected}, got {actual}"
    )]
    ChecksumMismatch {
        what: &'static str,
        expected: String,
        actual: String,
    },
    #[error("the download is larger than expected ({0} bytes)")]
    TooLarge(u64),
    #[error("the archive contains an unsafe entry: {0}")]
    UnsafeEntry(String),
    #[error("the archive is too large to unpack safely: {0}")]
    ArchiveTooLarge(String),
    #[error("the archive could not be read: {0}")]
    BadArchive(String),
    #[error("could not write {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, FetchError>;

pub(crate) fn io(path: &std::path::Path, source: std::io::Error) -> FetchError {
    FetchError::Io {
        path: path.to_path_buf(),
        source,
    }
}
