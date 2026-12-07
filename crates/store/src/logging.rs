//! Application logging (ERR-04, JOB-15): JSON lines under `<data>/logs/` with daily rotation
//! and 14-day retention, plus an optional human-readable stderr layer for development.
//!
//! # Span field conventions
//!
//! Every unit of work runs inside a span carrying whichever of these fields apply, so a log
//! line can be traced to its book, job and section:
//!
//! * `book_id`: the [`n2a_core::BookId`]
//! * `job_id`: the [`n2a_core::JobId`]
//! * `section_id`: the [`n2a_core::SectionId`]
//! * `stage`: one of [`Stage`]: `parse|detect|extract|synth|encode|validate|assemble`
//!
//! Use [`work_span`] to create such a span. Child spans and events inherit the fields and the
//! JSON output lists them under `spans`.

use std::path::{Path, PathBuf};

use n2a_core::{BookId, JobId, SectionId};
use tracing::Span;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, Registry};

use crate::error::{Result, StoreError};

/// Number of daily log files kept.
pub const LOG_RETENTION_DAYS: usize = 14;
/// Environment variable that overrides the log filter (standard `EnvFilter` syntax).
pub const LOG_FILTER_ENV: &str = "N2A_LOG";
pub const DEFAULT_FILTER: &str = "info,n2a=debug";

/// Names of the span fields. Keep in sync with the module documentation.
pub mod fields {
    pub const BOOK_ID: &str = "book_id";
    pub const JOB_ID: &str = "job_id";
    pub const SECTION_ID: &str = "section_id";
    pub const STAGE: &str = "stage";
}

/// The pipeline stage a span belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    Parse,
    Detect,
    Extract,
    Synth,
    Encode,
    Validate,
    Assemble,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Parse => "parse",
            Stage::Detect => "detect",
            Stage::Extract => "extract",
            Stage::Synth => "synth",
            Stage::Encode => "encode",
            Stage::Validate => "validate",
            Stage::Assemble => "assemble",
        }
    }
}

/// A span named `work` carrying the standard fields. Absent ids are left out of the output.
pub fn work_span(
    stage: Stage,
    book: Option<BookId>,
    job: Option<JobId>,
    section: Option<SectionId>,
) -> Span {
    let span = tracing::info_span!(
        "work",
        stage = stage.as_str(),
        book_id = tracing::field::Empty,
        job_id = tracing::field::Empty,
        section_id = tracing::field::Empty,
    );
    if let Some(b) = book {
        span.record(fields::BOOK_ID, tracing::field::display(b));
    }
    if let Some(j) = job {
        span.record(fields::JOB_ID, tracing::field::display(j));
    }
    if let Some(s) = section {
        span.record(fields::SECTION_ID, tracing::field::display(s));
    }
    span
}

#[derive(Debug, Clone)]
pub struct LogConfig {
    /// Directory for `app.YYYY-MM-DD.log`.
    pub dir: PathBuf,
    /// Also print human-readable lines to stderr (development).
    pub stderr: bool,
    /// Overrides `N2A_LOG` and the default filter.
    pub filter: Option<String>,
}

impl LogConfig {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            stderr: false,
            filter: None,
        }
    }
}

/// Keeps the background writer alive; dropping it flushes pending log lines.
pub struct LogGuard {
    _guard: WorkerGuard,
}

fn filter_for(cfg: &LogConfig) -> EnvFilter {
    let text = cfg
        .filter
        .clone()
        .or_else(|| std::env::var(LOG_FILTER_ENV).ok())
        .unwrap_or_else(|| DEFAULT_FILTER.to_string());
    EnvFilter::try_new(&text).unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER))
}

/// Build the subscriber without installing it (tests use this with `with_default`).
pub fn build_subscriber(
    cfg: &LogConfig,
) -> Result<(impl tracing::Subscriber + Send + Sync, LogGuard)> {
    std::fs::create_dir_all(&cfg.dir)?;
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("app")
        .filename_suffix("log")
        .max_log_files(LOG_RETENTION_DAYS)
        .build(&cfg.dir)
        .map_err(|e| StoreError::InvalidData(format!("cannot open the log file: {e}")))?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let file_layer = tracing_subscriber::fmt::layer()
        .json()
        .with_current_span(true)
        .with_span_list(true)
        .with_ansi(false)
        .with_writer(writer);
    let stderr_layer = cfg.stderr.then(|| {
        tracing_subscriber::fmt::layer()
            .with_writer(std::io::stderr)
            .compact()
    });
    let subscriber = Registry::default()
        .with(file_layer.boxed())
        .with(stderr_layer)
        .with(filter_for(cfg));
    Ok((subscriber, LogGuard { _guard: guard }))
}

/// Install the global subscriber. Call once at startup and keep the guard until exit.
pub fn init_logging(cfg: &LogConfig) -> Result<LogGuard> {
    let (subscriber, guard) = build_subscriber(cfg)?;
    subscriber
        .try_init()
        .map_err(|e| StoreError::InvalidData(format!("logging is already initialised: {e}")))?;
    Ok(guard)
}

/// Path of today's log file would be `dir/app.<date>.log`; this lists the files present.
pub fn log_files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("app.") && n.ends_with(".log"))
        })
        .collect();
    v.sort();
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_lines(dir: &Path) -> Vec<serde_json::Value> {
        log_files(dir)
            .expect("files")
            .iter()
            .flat_map(|p| {
                std::fs::read_to_string(p)
                    .expect("read")
                    .lines()
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .map(|l| serde_json::from_str(&l).unwrap_or_else(|e| panic!("not JSON: {l}: {e}")))
            .collect()
    }

    #[test]
    fn json_lines_carry_the_span_fields() {
        let t = tempfile::tempdir().expect("tempdir");
        let cfg = LogConfig::new(t.path().join("logs"));
        let (sub, guard) = build_subscriber(&cfg).expect("subscriber");
        let (book, job, section) = (BookId::new(), JobId::new(), SectionId::new());
        tracing::subscriber::with_default(sub, || {
            let span = work_span(Stage::Synth, Some(book), Some(job), Some(section));
            let _e = span.enter();
            tracing::info!(chars = 42, "synthesising");
            tracing::warn!("piper was slow");
        });
        drop(guard);
        let lines = read_lines(&cfg.dir);
        assert_eq!(lines.len(), 2, "{lines:?}");
        let first = &lines[0];
        assert_eq!(first["level"], "INFO");
        assert_eq!(first["fields"]["message"], "synthesising");
        assert_eq!(first["fields"]["chars"], 42);
        assert!(first["timestamp"].as_str().is_some_and(|t| t.contains('T')));
        let span = &first["span"];
        assert_eq!(span["name"], "work");
        assert_eq!(span["stage"], "synth");
        assert_eq!(span["book_id"], book.to_string());
        assert_eq!(span["job_id"], job.to_string());
        assert_eq!(span["section_id"], section.to_string());
        assert_eq!(first["spans"][0]["stage"], "synth");
        assert_eq!(lines[1]["level"], "WARN");
    }

    #[test]
    fn missing_ids_are_omitted() {
        let t = tempfile::tempdir().expect("tempdir");
        let cfg = LogConfig::new(t.path());
        let (sub, guard) = build_subscriber(&cfg).expect("subscriber");
        tracing::subscriber::with_default(sub, || {
            let span = work_span(Stage::Parse, Some(BookId::new()), None, None);
            let _e = span.enter();
            tracing::info!("opened");
        });
        drop(guard);
        let span = read_lines(t.path())[0]["span"].clone();
        assert_eq!(span["stage"], "parse");
        assert!(span.get("book_id").is_some());
        assert!(span.get("job_id").is_none() && span.get("section_id").is_none());
    }

    #[test]
    fn the_filter_controls_what_is_written() {
        let t = tempfile::tempdir().expect("tempdir");
        let mut cfg = LogConfig::new(t.path());
        cfg.filter = Some("warn".into());
        let (sub, guard) = build_subscriber(&cfg).expect("subscriber");
        tracing::subscriber::with_default(sub, || {
            tracing::info!("dropped");
            tracing::error!("kept");
        });
        drop(guard);
        let lines = read_lines(t.path());
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0]["fields"]["message"], "kept");
    }

    #[test]
    fn a_bad_filter_falls_back_to_the_default() {
        let t = tempfile::tempdir().expect("tempdir");
        let mut cfg = LogConfig::new(t.path());
        cfg.filter = Some("=== not a filter ===".into());
        let (sub, guard) = build_subscriber(&cfg).expect("subscriber");
        tracing::subscriber::with_default(sub, || tracing::info!("still logging"));
        drop(guard);
        assert_eq!(read_lines(t.path()).len(), 1);
    }

    #[test]
    fn the_file_is_named_by_day() {
        let t = tempfile::tempdir().expect("tempdir");
        let cfg = LogConfig::new(t.path());
        let (sub, guard) = build_subscriber(&cfg).expect("subscriber");
        tracing::subscriber::with_default(sub, || tracing::info!("x"));
        drop(guard);
        let files = log_files(t.path()).expect("files");
        assert_eq!(files.len(), 1);
        let name = files[0]
            .file_name()
            .and_then(|n| n.to_str())
            .expect("name")
            .to_string();
        // app.YYYY-MM-DD.log
        assert!(
            name.len() == "app.2026-12-07.log".len()
                && name.starts_with("app.20")
                && name.ends_with(".log"),
            "{name}"
        );
    }

    #[test]
    fn stages_have_stable_names() {
        let all = [
            Stage::Parse,
            Stage::Detect,
            Stage::Extract,
            Stage::Synth,
            Stage::Encode,
            Stage::Validate,
            Stage::Assemble,
        ];
        let names: Vec<_> = all.iter().map(|s| s.as_str()).collect();
        assert_eq!(
            names,
            [
                "parse", "detect", "extract", "synth", "encode", "validate", "assemble"
            ]
        );
    }
}
