//! Jobs and job items (architecture §8). The state machine lives in `n2a-jobs`; this module
//! only persists rows and enforces "one active job per book".

use std::path::PathBuf;

use n2a_core::{BookId, ItemStatus, JobId, JobStatus, SectionId};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::db::{Store, path_text};
use crate::error::{Result, StoreError};
use crate::now_unix;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: JobId,
    pub book_id: BookId,
    pub status: JobStatus,
    pub queue_pos: i64,
    /// Snapshot of the TTS profile taken when the job was enqueued.
    pub tts_profile: serde_json::Value,
    pub audio_preset: String,
    pub output_dir: PathBuf,
    pub block_reason: Option<String>,
    /// Set when the app stopped while the job was running.
    pub interrupted: bool,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

impl Job {
    pub fn new(
        book_id: BookId,
        queue_pos: i64,
        tts_profile: serde_json::Value,
        audio_preset: &str,
        output_dir: PathBuf,
    ) -> Self {
        Self {
            id: JobId::new(),
            book_id,
            status: JobStatus::Queued,
            queue_pos,
            tts_profile,
            audio_preset: audio_preset.to_string(),
            output_dir,
            block_reason: None,
            interrupted: false,
            created_at: now_unix(),
            started_at: None,
            finished_at: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobItem {
    pub job_id: JobId,
    pub section_id: SectionId,
    pub ord: u32,
    pub status: ItemStatus,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub file_name: Option<String>,
    pub mp3_path: Option<PathBuf>,
    pub aac_path: Option<PathBuf>,
    pub mp3_size: Option<u64>,
    pub aac_size: Option<u64>,
    pub duration_ms: Option<u64>,
    pub char_count: Option<u64>,
    pub text_hash: Option<String>,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

impl JobItem {
    pub fn pending(job_id: JobId, section_id: SectionId, ord: u32) -> Self {
        Self {
            job_id,
            section_id,
            ord,
            status: ItemStatus::Pending,
            attempts: 0,
            last_error: None,
            file_name: None,
            mp3_path: None,
            aac_path: None,
            mp3_size: None,
            aac_size: None,
            duration_ms: None,
            char_count: None,
            text_hash: None,
            started_at: None,
            finished_at: None,
        }
    }
}

fn bad(what: &str, e: impl std::fmt::Display) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        rusqlite::types::Type::Text,
        format!("{what}: {e}").into(),
    )
}

const JOB_COLUMNS: &str = "id, book_id, status, queue_pos, tts_profile, audio_preset, output_dir, \
                           block_reason, interrupted, created_at, started_at, finished_at";

fn row_to_job(r: &Row<'_>) -> rusqlite::Result<Job> {
    let id: String = r.get(0)?;
    let book: String = r.get(1)?;
    let status: String = r.get(2)?;
    let profile: String = r.get(4)?;
    let dir: String = r.get(6)?;
    Ok(Job {
        id: JobId::parse(&id).ok_or_else(|| bad("job id", &id))?,
        book_id: BookId::parse(&book).ok_or_else(|| bad("book id", &book))?,
        status: JobStatus::parse(&status).ok_or_else(|| bad("job status", &status))?,
        queue_pos: r.get(3)?,
        tts_profile: serde_json::from_str(&profile).map_err(|e| bad("tts_profile", e))?,
        audio_preset: r.get(5)?,
        output_dir: PathBuf::from(dir),
        block_reason: r.get(7)?,
        interrupted: r.get::<_, i64>(8)? != 0,
        created_at: r.get(9)?,
        started_at: r.get(10)?,
        finished_at: r.get(11)?,
    })
}

const ITEM_COLUMNS: &str = "job_id, section_id, ord, status, attempts, last_error, file_name, mp3_path, \
                            aac_path, mp3_size, aac_size, duration_ms, char_count, text_hash, started_at, finished_at";

fn row_to_item(r: &Row<'_>) -> rusqlite::Result<JobItem> {
    let job: String = r.get(0)?;
    let section: String = r.get(1)?;
    let status: String = r.get(3)?;
    let mp3: Option<String> = r.get(7)?;
    let aac: Option<String> = r.get(8)?;
    Ok(JobItem {
        job_id: JobId::parse(&job).ok_or_else(|| bad("job id", &job))?,
        section_id: SectionId::parse(&section).ok_or_else(|| bad("section id", &section))?,
        ord: r.get(2)?,
        status: ItemStatus::parse(&status).ok_or_else(|| bad("item status", &status))?,
        attempts: r.get(4)?,
        last_error: r.get(5)?,
        file_name: r.get(6)?,
        mp3_path: mp3.map(PathBuf::from),
        aac_path: aac.map(PathBuf::from),
        mp3_size: r.get::<_, Option<i64>>(9)?.map(|v| v as u64),
        aac_size: r.get::<_, Option<i64>>(10)?.map(|v| v as u64),
        duration_ms: r.get::<_, Option<i64>>(11)?.map(|v| v as u64),
        char_count: r.get::<_, Option<i64>>(12)?.map(|v| v as u64),
        text_hash: r.get(13)?,
        started_at: r.get(14)?,
        finished_at: r.get(15)?,
    })
}

fn is_unique_violation(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation
        && f.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE)
}

fn insert_item(c: &Connection, i: &JobItem) -> Result<()> {
    c.execute(
        &format!("INSERT INTO job_items ({ITEM_COLUMNS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)"),
        params![
            i.job_id.to_string(),
            i.section_id.to_string(),
            i.ord,
            i.status.as_str(),
            i.attempts,
            i.last_error,
            i.file_name,
            i.mp3_path.as_deref().map(path_text).transpose()?,
            i.aac_path.as_deref().map(path_text).transpose()?,
            i.mp3_size.map(|v| v as i64),
            i.aac_size.map(|v| v as i64),
            i.duration_ms.map(|v| v as i64),
            i.char_count.map(|v| v as i64),
            i.text_hash,
            i.started_at,
            i.finished_at,
        ],
    )?;
    Ok(())
}

impl Store {
    /// The next free queue position (after every existing job).
    pub fn next_queue_pos(&self) -> Result<i64> {
        self.with_conn(|c| {
            Ok(c.query_row(
                "SELECT COALESCE(MAX(queue_pos), -1) + 1 FROM jobs",
                [],
                |r| r.get(0),
            )?)
        })
    }

    /// Insert a job and its items in one transaction. Fails with `ActiveJobExists` if the
    /// book already has an active job.
    pub fn insert_job(&self, job: &Job, items: &[JobItem]) -> Result<()> {
        let dir = path_text(&job.output_dir)?;
        self.with_tx(|tx| {
            let r = tx.execute(
                &format!("INSERT INTO jobs ({JOB_COLUMNS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)"),
                params![
                    job.id.to_string(),
                    job.book_id.to_string(),
                    job.status.as_str(),
                    job.queue_pos,
                    serde_json::to_string(&job.tts_profile)?,
                    job.audio_preset,
                    dir,
                    job.block_reason,
                    job.interrupted as i64,
                    job.created_at,
                    job.started_at,
                    job.finished_at,
                ],
            );
            match r {
                Err(e) if is_unique_violation(&e) => return Err(StoreError::ActiveJobExists(job.book_id.to_string())),
                other => other.map(|_| ())?,
            }
            for i in items {
                insert_item(tx, i)?;
            }
            Ok(())
        })
    }

    /// Write every mutable field of a job.
    pub fn update_job(&self, job: &Job) -> Result<()> {
        let n = self.with_conn(|c| {
            let r = c.execute(
                "UPDATE jobs SET status=?2, queue_pos=?3, tts_profile=?4, audio_preset=?5, output_dir=?6, \
                 block_reason=?7, interrupted=?8, started_at=?9, finished_at=?10 WHERE id=?1",
                params![
                    job.id.to_string(),
                    job.status.as_str(),
                    job.queue_pos,
                    serde_json::to_string(&job.tts_profile)?,
                    job.audio_preset,
                    path_text(&job.output_dir)?,
                    job.block_reason,
                    job.interrupted as i64,
                    job.started_at,
                    job.finished_at,
                ],
            );
            match r {
                Err(e) if is_unique_violation(&e) => Err(StoreError::ActiveJobExists(job.book_id.to_string())),
                other => Ok(other?),
            }
        })?;
        if n == 0 {
            Err(StoreError::NotFound(format!("job {}", job.id)))
        } else {
            Ok(())
        }
    }

    pub fn get_job(&self, id: JobId) -> Result<Option<Job>> {
        self.with_conn(|c| {
            Ok(c.query_row(
                &format!("SELECT {JOB_COLUMNS} FROM jobs WHERE id = ?1"),
                params![id.to_string()],
                row_to_job,
            )
            .optional()?)
        })
    }

    pub fn jobs_for_book(&self, book: BookId) -> Result<Vec<Job>> {
        self.query_jobs(
            "WHERE book_id = ?1 ORDER BY created_at, id",
            Some(book.to_string()),
        )
    }

    /// Jobs that are not finished, in queue order.
    pub fn list_active_jobs(&self) -> Result<Vec<Job>> {
        self.query_jobs("WHERE status IN ('queued','running','paused','blocked') ORDER BY queue_pos, created_at", None)
    }

    pub fn list_jobs(&self) -> Result<Vec<Job>> {
        self.query_jobs("ORDER BY created_at DESC, id", None)
    }

    fn query_jobs(&self, tail: &str, arg: Option<String>) -> Result<Vec<Job>> {
        self.with_conn(|c| {
            let mut st = c.prepare(&format!("SELECT {JOB_COLUMNS} FROM jobs {tail}"))?;
            let rows = match arg {
                Some(a) => st
                    .query_map(params![a], row_to_job)?
                    .collect::<rusqlite::Result<Vec<_>>>()?,
                None => st
                    .query_map([], row_to_job)?
                    .collect::<rusqlite::Result<Vec<_>>>()?,
            };
            Ok(rows)
        })
    }

    pub fn delete_job(&self, id: JobId) -> Result<()> {
        let n = self.with_conn(|c| {
            Ok(c.execute("DELETE FROM jobs WHERE id = ?1", params![id.to_string()])?)
        })?;
        if n == 0 {
            Err(StoreError::NotFound(format!("job {id}")))
        } else {
            Ok(())
        }
    }

    pub fn list_items(&self, job: JobId) -> Result<Vec<JobItem>> {
        self.with_conn(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {ITEM_COLUMNS} FROM job_items WHERE job_id = ?1 ORDER BY ord"
            ))?;
            let rows = st
                .query_map(params![job.to_string()], row_to_item)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
    }

    /// Add items to an existing job (for "update job from selection").
    pub fn insert_items(&self, items: &[JobItem]) -> Result<()> {
        self.with_tx(|tx| items.iter().try_for_each(|i| insert_item(tx, i)))
    }

    /// Write every mutable field of an item.
    pub fn update_item(&self, i: &JobItem) -> Result<()> {
        let n = self.with_conn(|c| {
            Ok(c.execute(
                "UPDATE job_items SET ord=?3, status=?4, attempts=?5, last_error=?6, file_name=?7, mp3_path=?8, \
                 aac_path=?9, mp3_size=?10, aac_size=?11, duration_ms=?12, char_count=?13, text_hash=?14, \
                 started_at=?15, finished_at=?16 WHERE job_id=?1 AND section_id=?2",
                params![
                    i.job_id.to_string(),
                    i.section_id.to_string(),
                    i.ord,
                    i.status.as_str(),
                    i.attempts,
                    i.last_error,
                    i.file_name,
                    i.mp3_path.as_deref().map(path_text).transpose()?,
                    i.aac_path.as_deref().map(path_text).transpose()?,
                    i.mp3_size.map(|v| v as i64),
                    i.aac_size.map(|v| v as i64),
                    i.duration_ms.map(|v| v as i64),
                    i.char_count.map(|v| v as i64),
                    i.text_hash,
                    i.started_at,
                    i.finished_at,
                ],
            )?)
        })?;
        if n == 0 {
            Err(StoreError::NotFound(format!("job item {}", i.section_id)))
        } else {
            Ok(())
        }
    }

    pub fn delete_item(&self, job: JobId, section: SectionId) -> Result<()> {
        let n = self.with_conn(|c| {
            Ok(c.execute(
                "DELETE FROM job_items WHERE job_id = ?1 AND section_id = ?2",
                params![job.to_string(), section.to_string()],
            )?)
        })?;
        if n == 0 {
            Err(StoreError::NotFound(format!("job item {section}")))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::books::test_support::{sample_book, temp_store};
    use serde_json::json;

    fn job_for(book: BookId, pos: i64) -> Job {
        Job::new(
            book,
            pos,
            json!({"voice": "v", "speed": 1.1}),
            "standard",
            PathBuf::from("/out/Book"),
        )
    }

    fn setup() -> (tempfile::TempDir, Store, BookId) {
        let (t, s) = temp_store();
        let b = sample_book("j");
        s.insert_book(&b).expect("book");
        (t, s, b.id)
    }

    #[test]
    fn job_and_items_round_trip() {
        let (_t, s, book) = setup();
        let job = job_for(book, 0);
        let items: Vec<_> = (0..3)
            .map(|i| JobItem::pending(job.id, SectionId::new(), i))
            .collect();
        s.insert_job(&job, &items).expect("insert");
        assert_eq!(s.get_job(job.id).expect("get"), Some(job.clone()));
        assert_eq!(s.list_items(job.id).expect("items"), items);
        assert_eq!(s.get_job(JobId::new()).expect("get"), None);
    }

    #[test]
    fn updates_persist_every_field() {
        let (_t, s, book) = setup();
        let mut job = job_for(book, 0);
        let mut item = JobItem::pending(job.id, SectionId::new(), 0);
        s.insert_job(&job, std::slice::from_ref(&item))
            .expect("insert");

        job.status = JobStatus::Blocked;
        job.block_reason = Some("output folder is read-only".into());
        job.interrupted = true;
        job.started_at = Some(10);
        s.update_job(&job).expect("update");
        assert_eq!(s.get_job(job.id).expect("get"), Some(job.clone()));

        item.status = ItemStatus::Completed;
        item.attempts = 2;
        item.file_name = Some("001 - Intro.mp3".into());
        item.mp3_path = Some(PathBuf::from("/out/Book/chapters/001 - Intro.mp3"));
        item.aac_path = Some(PathBuf::from("/out/Book/.n2a/aac/x.m4a"));
        item.mp3_size = Some(1234);
        item.aac_size = Some(2345);
        item.duration_ms = Some(61_000);
        item.char_count = Some(4200);
        item.text_hash = Some("abc".into());
        item.started_at = Some(11);
        item.finished_at = Some(12);
        s.update_item(&item).expect("update item");
        assert_eq!(s.list_items(job.id).expect("items"), vec![item.clone()]);

        let ghost = JobItem::pending(job.id, SectionId::new(), 9);
        assert!(matches!(
            s.update_item(&ghost),
            Err(StoreError::NotFound(_))
        ));
        assert!(matches!(
            s.update_job(&job_for(book, 5)),
            Err(StoreError::NotFound(_))
        ));
    }

    #[test]
    fn items_come_back_in_order() {
        let (_t, s, book) = setup();
        let job = job_for(book, 0);
        let items = vec![
            JobItem::pending(job.id, SectionId::new(), 2),
            JobItem::pending(job.id, SectionId::new(), 0),
            JobItem::pending(job.id, SectionId::new(), 1),
        ];
        s.insert_job(&job, &items).expect("insert");
        let ords: Vec<_> = s
            .list_items(job.id)
            .expect("items")
            .iter()
            .map(|i| i.ord)
            .collect();
        assert_eq!(ords, vec![0, 1, 2]);
    }

    #[test]
    fn only_one_active_job_per_book() {
        let (_t, s, book) = setup();
        let first = job_for(book, 0);
        s.insert_job(&first, &[]).expect("insert");
        assert!(matches!(
            s.insert_job(&job_for(book, 1), &[]),
            Err(StoreError::ActiveJobExists(_))
        ));

        // Terminal jobs free the slot.
        let mut done = first.clone();
        done.status = JobStatus::Completed;
        s.update_job(&done).expect("complete");
        s.insert_job(&job_for(book, 1), &[])
            .expect("a new job is allowed now");

        // And resuming the finished one while another is active is refused.
        let mut revived = done.clone();
        revived.status = JobStatus::Queued;
        assert!(matches!(
            s.update_job(&revived),
            Err(StoreError::ActiveJobExists(_))
        ));
    }

    #[test]
    fn a_failed_insert_leaves_no_items_behind() {
        let (_t, s, book) = setup();
        s.insert_job(&job_for(book, 0), &[]).expect("insert");
        let second = job_for(book, 1);
        let items = [JobItem::pending(second.id, SectionId::new(), 0)];
        assert!(s.insert_job(&second, &items).is_err());
        let n: i64 = s
            .with_conn(|c| Ok(c.query_row("SELECT count(*) FROM job_items", [], |r| r.get(0))?))
            .expect("count");
        assert_eq!(n, 0);
    }

    #[test]
    fn active_jobs_are_listed_in_queue_order() {
        let (_t, s, a) = setup();
        let b = sample_book("j2");
        let c = sample_book("j3");
        s.insert_book(&b).expect("book");
        s.insert_book(&c).expect("book");
        let (ja, jb, jc) = (job_for(a, 2), job_for(b.id, 0), job_for(c.id, 1));
        for j in [&ja, &jb, &jc] {
            s.insert_job(j, &[]).expect("insert");
        }
        let mut done = jc.clone();
        done.status = JobStatus::Cancelled;
        s.update_job(&done).expect("update");
        let ids: Vec<_> = s
            .list_active_jobs()
            .expect("active")
            .iter()
            .map(|j| j.id)
            .collect();
        assert_eq!(ids, vec![jb.id, ja.id]);
        assert_eq!(s.list_jobs().expect("all").len(), 3);
        assert_eq!(s.jobs_for_book(c.id).expect("book jobs").len(), 1);
        assert_eq!(s.next_queue_pos().expect("pos"), 3);
    }

    #[test]
    fn next_queue_pos_starts_at_zero() {
        let (_t, s) = temp_store();
        assert_eq!(s.next_queue_pos().expect("pos"), 0);
    }

    #[test]
    fn items_can_be_added_and_removed_after_creation() {
        let (_t, s, book) = setup();
        let job = job_for(book, 0);
        s.insert_job(&job, &[]).expect("insert");
        let extra = JobItem::pending(job.id, SectionId::new(), 0);
        s.insert_items(std::slice::from_ref(&extra)).expect("add");
        assert_eq!(s.list_items(job.id).expect("items").len(), 1);
        s.delete_item(job.id, extra.section_id).expect("remove");
        assert!(matches!(
            s.delete_item(job.id, extra.section_id),
            Err(StoreError::NotFound(_))
        ));
    }

    #[test]
    fn deleting_a_job_cascades_to_items_and_a_book_with_an_active_job_cannot_be_removed() {
        let (_t, s, book) = setup();
        let job = job_for(book, 0);
        s.insert_job(&job, &[JobItem::pending(job.id, SectionId::new(), 0)])
            .expect("insert");
        assert!(matches!(
            s.delete_book(book),
            Err(StoreError::ActiveJobExists(_))
        ));
        assert!(s.has_active_job(book).expect("active"));
        s.delete_job(job.id).expect("delete");
        assert!(!s.has_active_job(book).expect("active"));
        let n: i64 = s
            .with_conn(|c| Ok(c.query_row("SELECT count(*) FROM job_items", [], |r| r.get(0))?))
            .expect("count");
        assert_eq!(n, 0);
        s.delete_book(book).expect("book can go now");
    }
}
