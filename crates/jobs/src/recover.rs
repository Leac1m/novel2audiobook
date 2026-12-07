//! Startup recovery and reconciliation against disk (architecture §8.3).

use n2a_core::{ItemStatus, JobId, JobStatus, SectionId};
use n2a_store::{Job, Store, StoreError};

use crate::engine::ItemError;

/// What recovery changed, for the "interrupted" banner and the log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    /// Jobs that were running when the app stopped; now Paused with the interrupted flag.
    pub interrupted: Vec<JobId>,
    /// Chapters that were mid-way and are Pending again.
    pub reverted_items: usize,
    /// Completed chapters whose files were missing or the wrong size.
    pub missing_outputs: usize,
    pub tmp_files_removed: usize,
}

/// Run once at startup, before the worker starts. Never resumes anything by itself (ADR-007).
pub fn recover(store: &Store) -> Result<RecoveryReport, StoreError> {
    let mut report = RecoveryReport::default();
    for mut job in store.list_active_jobs()? {
        if job.status == JobStatus::Running {
            job.status = JobStatus::Paused;
            job.interrupted = true;
            store.update_job(&job)?;
            report.interrupted.push(job.id);
        }
        for mut item in store.list_items(job.id)? {
            if item.status == ItemStatus::Running {
                item.status = ItemStatus::Pending;
                store.update_item(&item)?;
                report.reverted_items += 1;
            }
        }
        report.tmp_files_removed += clear_tmp(&job);
        report.missing_outputs += reconcile(store, &job)?.len();
    }
    Ok(report)
}

/// Delete scratch files of a job's output folder. Only `.n2a/tmp` is touched.
fn clear_tmp(job: &Job) -> usize {
    let dir = job.output_dir.join(".n2a").join("tmp");
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return 0;
    };
    let mut n = 0;
    for e in rd.flatten() {
        let p = e.path();
        let removed = if p.is_dir() {
            std::fs::remove_dir_all(&p).is_ok()
        } else {
            std::fs::remove_file(&p).is_ok()
        };
        n += usize::from(removed);
    }
    n
}

/// Check every Completed chapter's MP3 and AAC file (present, recorded size). Chapters that
/// fail go back to Pending with a note; files the database does not know about are never
/// touched. Returns the affected sections.
pub fn reconcile(store: &Store, job: &Job) -> Result<Vec<SectionId>, StoreError> {
    let mut reverted = Vec::new();
    for mut item in store.list_items(job.id)? {
        if item.status != ItemStatus::Completed {
            continue;
        }
        let ok = |p: &Option<std::path::PathBuf>, size: Option<u64>| match (p, size) {
            (Some(p), Some(size)) => p
                .metadata()
                .map(|m| m.is_file() && m.len() == size)
                .unwrap_or(false),
            _ => false,
        };
        if ok(&item.mp3_path, item.mp3_size) && ok(&item.aac_path, item.aac_size) {
            continue;
        }
        item.status = ItemStatus::Pending;
        item.last_error = Some(
            ItemError {
                code: "MISSING_OUTPUT".into(),
                message: "The audio file for this chapter was missing or changed, so it will be made again.".into(),
                detail: String::new(),
            }
            .encode(),
        );
        store.update_item(&item)?;
        reverted.push(item.section_id);
    }
    Ok(reverted)
}
