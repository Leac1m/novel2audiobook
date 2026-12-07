//! App data directories, SQLite with embedded migrations, repositories and project
//! snapshots. SQLite is the source of truth; `project.json` is a recovery aid (ADR-003).
//!
//! Rule: depends only on `n2a-core`. All APIs are synchronous.

mod books;
mod builds;
mod chapters;
mod conversion_log;
mod db;
mod diagnostics;
mod error;
mod fs;
mod jobs;
mod logging;
mod paths;
mod settings;
mod snapshot;

pub use books::{Book, SourceInfo, hash_file};
pub use builds::M4bBuild;
pub use conversion_log::{ConversionLog, Level, conversion_log_path};
pub use db::Store;
pub use diagnostics::{Diagnostics, RuntimeState, RuntimeStatus, redact_home};
pub use error::StoreError;
pub use fs::atomic_write;
pub use jobs::{Job, JobItem};
pub use logging::{
    LogConfig, LogGuard, Stage, build_subscriber, fields as log_fields, init_logging, log_files,
    work_span,
};
pub use paths::{AppDirs, DATA_DIR_ENV};
pub use rusqlite;
pub use settings::keys as setting_keys;
pub use snapshot::{JobSnapshot, ProjectSnapshot, SNAPSHOT_SCHEMA_VERSION};

/// Seconds since the Unix epoch.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
