//! The per-book, human-readable `logs/conversion.log` in the output folder (JOB-15): job
//! start and end, failures with reasons, and M4B builds.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::error::{Result, StoreError};
use crate::logging::Stage;

pub const CONVERSION_LOG_NAME: &str = "conversion.log";
/// The log is rotated to `conversion.log.1` when it exceeds this size at open time.
pub const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn tag(self) -> &'static str {
        match self {
            Level::Info => "INFO ",
            Level::Warn => "WARN ",
            Level::Error => "ERROR",
        }
    }
}

pub struct ConversionLog {
    path: PathBuf,
    file: Mutex<File>,
}

/// `<output folder>/logs/conversion.log`.
pub fn conversion_log_path(book_output_dir: &Path) -> PathBuf {
    book_output_dir.join("logs").join(CONVERSION_LOG_NAME)
}

fn timestamp() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "unknown-time".into())
}

/// One log line: `<time> LEVEL [stage] message`. Continuation lines are indented so that
/// multi-line messages (such as a Piper stderr tail) stay attached to their entry.
pub fn format_line(time: &str, level: Level, stage: Option<Stage>, message: &str) -> String {
    let stage = stage
        .map(|s| format!("[{}] ", s.as_str()))
        .unwrap_or_default();
    let mut lines = message.trim_end().lines();
    let mut out = format!(
        "{time} {} {stage}{}\n",
        level.tag(),
        lines.next().unwrap_or("")
    );
    for l in lines {
        out.push_str("    ");
        out.push_str(l);
        out.push('\n');
    }
    out
}

impl ConversionLog {
    /// Open (creating the folder) for appending, rotating an oversized previous log.
    pub fn open(book_output_dir: &Path) -> Result<Self> {
        let path = conversion_log_path(book_output_dir);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
            let rotated = path.with_extension("log.1");
            let _ = std::fs::remove_file(&rotated);
            std::fs::rename(&path, rotated)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            path,
            file: Mutex::new(file),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn log(&self, level: Level, stage: Option<Stage>, message: &str) -> Result<()> {
        let line = format_line(&timestamp(), level, stage, message);
        let mut f = self.file.lock().map_err(|_| StoreError::Poisoned)?;
        f.write_all(line.as_bytes())?;
        f.flush()?;
        Ok(())
    }

    pub fn info(&self, stage: Option<Stage>, message: &str) -> Result<()> {
        self.log(Level::Info, stage, message)
    }
    pub fn warn(&self, stage: Option<Stage>, message: &str) -> Result<()> {
        self.log(Level::Warn, stage, message)
    }
    pub fn error(&self, stage: Option<Stage>, message: &str) -> Result<()> {
        self.log(Level::Error, stage, message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_have_time_level_stage_and_message() {
        let l = format_line(
            "2026-12-07T10:00:00Z",
            Level::Error,
            Some(Stage::Synth),
            "Piper crashed",
        );
        assert_eq!(l, "2026-12-07T10:00:00Z ERROR [synth] Piper crashed\n");
        let l = format_line("T", Level::Info, None, "Job started");
        assert_eq!(l, "T INFO  Job started\n");
    }

    #[test]
    fn multi_line_messages_are_indented() {
        let l = format_line(
            "T",
            Level::Warn,
            Some(Stage::Encode),
            "ffmpeg failed\nline two\nline three\n",
        );
        assert_eq!(
            l,
            "T WARN  [encode] ffmpeg failed\n    line two\n    line three\n"
        );
    }

    #[test]
    fn writes_to_logs_conversion_log_and_appends_across_opens() {
        let t = tempfile::tempdir().expect("tempdir");
        let dir = t.path().join("Book");
        {
            let log = ConversionLog::open(&dir).expect("open");
            assert_eq!(log.path(), dir.join("logs").join("conversion.log"));
            log.info(None, "Job started: 12 sections").expect("log");
            log.error(
                Some(Stage::Synth),
                "Chapter 3 failed: Piper exited with 1\nstderr tail here",
            )
            .expect("log");
        }
        ConversionLog::open(&dir)
            .expect("reopen")
            .info(Some(Stage::Assemble), "M4B built")
            .expect("log");
        let text = std::fs::read_to_string(dir.join("logs/conversion.log")).expect("read");
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert!(lines[0].ends_with("INFO  Job started: 12 sections"));
        assert!(lines[1].contains("ERROR [synth] Chapter 3 failed: Piper exited with 1"));
        assert_eq!(lines[2], "    stderr tail here");
        assert!(lines[3].contains("[assemble] M4B built"));
        // RFC 3339 UTC timestamp at the start of each entry.
        assert!(
            lines[0]
                .split(' ')
                .next()
                .is_some_and(|t| t.ends_with('Z') && t.contains('T'))
        );
    }

    #[test]
    fn an_oversized_log_is_rotated() {
        let t = tempfile::tempdir().expect("tempdir");
        let path = conversion_log_path(t.path());
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, vec![b'x'; (MAX_LOG_BYTES + 1) as usize]).expect("write");
        let log = ConversionLog::open(t.path()).expect("open");
        log.info(None, "fresh").expect("log");
        assert!(path.with_extension("log.1").is_file());
        assert!(
            std::fs::read_to_string(&path)
                .expect("read")
                .contains("fresh")
        );
        assert!(std::fs::metadata(&path).expect("meta").len() < 1000);
    }

    #[test]
    fn concurrent_writers_do_not_interleave_lines() {
        let t = tempfile::tempdir().expect("tempdir");
        let log = std::sync::Arc::new(ConversionLog::open(t.path()).expect("open"));
        let handles: Vec<_> = (0..4)
            .map(|n| {
                let log = log.clone();
                std::thread::spawn(move || {
                    for i in 0..50 {
                        log.info(None, &format!("thread {n} message {i}"))
                            .expect("log");
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().expect("join");
        }
        let text = std::fs::read_to_string(log.path()).expect("read");
        assert_eq!(text.lines().count(), 200);
        assert!(
            text.lines()
                .all(|l| l.contains(" INFO  thread ") && l.contains(" message "))
        );
    }
}
