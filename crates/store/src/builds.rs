//! M4B build records.

use std::path::PathBuf;

use n2a_core::{BookId, BuildId, BuildStatus, JobId};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::db::{Store, path_text};
use crate::error::{Result, StoreError};
use crate::now_unix;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M4bBuild {
    pub id: BuildId,
    pub job_id: JobId,
    pub status: BuildStatus,
    pub path: Option<PathBuf>,
    pub error: Option<String>,
    pub created_at: i64,
    pub finished_at: Option<i64>,
}

impl M4bBuild {
    pub fn started(job_id: JobId) -> Self {
        Self {
            id: BuildId::new(),
            job_id,
            status: BuildStatus::Running,
            path: None,
            error: None,
            created_at: now_unix(),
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

const COLUMNS: &str = "m4b_builds.id, m4b_builds.job_id, m4b_builds.status, m4b_builds.path, \
                       m4b_builds.error, m4b_builds.created_at, m4b_builds.finished_at";

fn row_to_build(r: &Row<'_>) -> rusqlite::Result<M4bBuild> {
    let id: String = r.get(0)?;
    let job: String = r.get(1)?;
    let status: String = r.get(2)?;
    let path: Option<String> = r.get(3)?;
    Ok(M4bBuild {
        id: BuildId::parse(&id).ok_or_else(|| bad("build id", &id))?,
        job_id: JobId::parse(&job).ok_or_else(|| bad("job id", &job))?,
        status: BuildStatus::parse(&status).ok_or_else(|| bad("build status", &status))?,
        path: path.map(PathBuf::from),
        error: r.get(4)?,
        created_at: r.get(5)?,
        finished_at: r.get(6)?,
    })
}

impl Store {
    pub fn insert_build(&self, b: &M4bBuild) -> Result<()> {
        let path = b.path.as_deref().map(path_text).transpose()?;
        self.with_conn(|c| {
            c.execute(
                "INSERT INTO m4b_builds (id, job_id, status, path, error, created_at, finished_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![b.id.to_string(), b.job_id.to_string(), b.status.as_str(), path, b.error, b.created_at, b.finished_at],
            )?;
            Ok(())
        })
    }

    pub fn update_build(&self, b: &M4bBuild) -> Result<()> {
        let path = b.path.as_deref().map(path_text).transpose()?;
        let n =
            self.with_conn(|c| {
                Ok(c.execute(
                "UPDATE m4b_builds SET status=?2, path=?3, error=?4, finished_at=?5 WHERE id=?1",
                params![b.id.to_string(), b.status.as_str(), path, b.error, b.finished_at],
            )?)
            })?;
        if n == 0 {
            Err(StoreError::NotFound(format!("build {}", b.id)))
        } else {
            Ok(())
        }
    }

    pub fn builds_for_job(&self, job: JobId) -> Result<Vec<M4bBuild>> {
        self.with_conn(|c| {
            let mut st = c.prepare(&format!(
                "SELECT {COLUMNS} FROM m4b_builds WHERE job_id = ?1 ORDER BY created_at, id"
            ))?;
            let rows = st
                .query_map(params![job.to_string()], row_to_build)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
    }

    /// The most recent build for any job of the book.
    pub fn latest_build_for_book(&self, book: BookId) -> Result<Option<M4bBuild>> {
        self.with_conn(|c| {
            Ok(c.query_row(
                &format!(
                    "SELECT {COLUMNS} FROM m4b_builds JOIN jobs ON jobs.id = m4b_builds.job_id \
                     WHERE jobs.book_id = ?1 ORDER BY m4b_builds.created_at DESC, m4b_builds.id DESC LIMIT 1"
                ),
                params![book.to_string()],
                row_to_build,
            )
            .optional()?)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::books::test_support::{sample_book, temp_store};
    use crate::jobs::Job;

    fn setup() -> (tempfile::TempDir, Store, BookId, Job) {
        let (t, s) = temp_store();
        let b = sample_book("b");
        s.insert_book(&b).expect("book");
        let job = Job::new(
            b.id,
            0,
            serde_json::json!({}),
            "standard",
            PathBuf::from("/o"),
        );
        s.insert_job(&job, &[]).expect("job");
        (t, s, b.id, job)
    }

    #[test]
    fn build_lifecycle_round_trip() {
        let (_t, s, _book, job) = setup();
        let mut b = M4bBuild::started(job.id);
        s.insert_build(&b).expect("insert");
        assert_eq!(s.builds_for_job(job.id).expect("list"), vec![b.clone()]);
        b.status = BuildStatus::Completed;
        b.path = Some(PathBuf::from("/o/Book/Book.m4b"));
        b.finished_at = Some(b.created_at + 5);
        s.update_build(&b).expect("update");
        assert_eq!(s.builds_for_job(job.id).expect("list"), vec![b.clone()]);

        let mut failed = M4bBuild::started(job.id);
        failed.status = BuildStatus::Failed;
        failed.error = Some("ffmpeg exited with 1".into());
        assert!(matches!(
            s.update_build(&failed),
            Err(StoreError::NotFound(_))
        ));
    }

    #[test]
    fn latest_build_spans_jobs_of_the_book() {
        let (_t, s, book, job) = setup();
        let mut older = M4bBuild::started(job.id);
        older.created_at = 100;
        let mut newer = M4bBuild::started(job.id);
        newer.created_at = 200;
        s.insert_build(&older).expect("insert");
        s.insert_build(&newer).expect("insert");
        assert_eq!(
            s.latest_build_for_book(book).expect("latest").map(|b| b.id),
            Some(newer.id)
        );
        assert_eq!(
            s.latest_build_for_book(BookId::new()).expect("latest"),
            None
        );
    }

    #[test]
    fn builds_go_with_their_job() {
        let (_t, s, _book, job) = setup();
        s.insert_build(&M4bBuild::started(job.id)).expect("insert");
        s.delete_job(job.id).expect("delete");
        let n: i64 = s
            .with_conn(|c| Ok(c.query_row("SELECT count(*) FROM m4b_builds", [], |r| r.get(0))?))
            .expect("count");
        assert_eq!(n, 0);
    }
}
