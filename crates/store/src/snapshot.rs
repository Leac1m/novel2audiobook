//! `project.json`: a portable, informational snapshot written next to a book's outputs.
//! SQLite stays authoritative; reconciliation never reads this file (ADR-003).

use std::path::{Path, PathBuf};

use n2a_core::{BookId, ChapterMap};
use serde::{Deserialize, Serialize};

use crate::books::Book;
use crate::builds::M4bBuild;
use crate::db::Store;
use crate::error::Result;
use crate::fs::atomic_write;
use crate::jobs::{Job, JobItem};
use crate::now_unix;

pub const SNAPSHOT_SCHEMA_VERSION: u32 = 1;
pub const SNAPSHOT_FILE_NAME: &str = "project.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobSnapshot {
    pub job: Job,
    pub items: Vec<JobItem>,
    pub builds: Vec<M4bBuild>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSnapshot {
    pub schema_version: u32,
    pub generated_at: i64,
    pub book: Book,
    pub chapter_map: Option<ChapterMap>,
    pub jobs: Vec<JobSnapshot>,
}

impl Store {
    pub fn build_snapshot(&self, book_id: BookId) -> Result<ProjectSnapshot> {
        let book = self.require_book(book_id)?;
        let chapter_map = self.load_chapter_map(book_id)?;
        let mut jobs = Vec::new();
        for job in self.jobs_for_book(book_id)? {
            let items = self.list_items(job.id)?;
            let builds = self.builds_for_job(job.id)?;
            jobs.push(JobSnapshot { job, items, builds });
        }
        Ok(ProjectSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            generated_at: now_unix(),
            book,
            chapter_map,
            jobs,
        })
    }

    /// Write `<dir>/project.json` atomically and return its path.
    pub fn write_project_snapshot(&self, book_id: BookId, dir: &Path) -> Result<PathBuf> {
        let snap = self.build_snapshot(book_id)?;
        let path = dir.join(SNAPSHOT_FILE_NAME);
        atomic_write(&path, &serde_json::to_vec_pretty(&snap)?)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::books::test_support::{sample_book, temp_store};
    use n2a_core::{
        ChapterMap, ContentPos, ContentRange, Detected, JobStatus, Section, SectionKind,
    };

    fn populated() -> (tempfile::TempDir, Store, BookId) {
        let (t, s) = temp_store();
        let b = sample_book("snap");
        s.insert_book(&b).expect("book");
        let sections = (0..2u32)
            .map(|i| {
                Section::new(
                    i,
                    ContentRange::new(ContentPos::new(i, 0), ContentPos::new(i + 1, 0)),
                    Detected::new(format!("C{i}"), SectionKind::Chapter),
                )
            })
            .collect();
        let map = ChapterMap::new(b.id, sections, 1, 1).expect("map");
        s.save_chapter_map(&map).expect("save");
        let job = Job::new(
            b.id,
            0,
            serde_json::json!({"voice": "v"}),
            "standard",
            PathBuf::from("/out"),
        );
        let items = map
            .sections
            .iter()
            .map(|x| JobItem::pending(job.id, x.id, x.order))
            .collect::<Vec<_>>();
        s.insert_job(&job, &items).expect("job");
        s.insert_build(&M4bBuild::started(job.id)).expect("build");
        (t, s, b.id)
    }

    #[test]
    fn snapshot_contains_book_map_jobs_and_builds() {
        let (_t, s, id) = populated();
        let snap = s.build_snapshot(id).expect("snapshot");
        assert_eq!(snap.schema_version, 1);
        assert_eq!(snap.book.id, id);
        assert_eq!(snap.chapter_map.as_ref().map(|m| m.sections.len()), Some(2));
        assert_eq!(snap.jobs.len(), 1);
        assert_eq!(snap.jobs[0].items.len(), 2);
        assert_eq!(snap.jobs[0].builds.len(), 1);
        assert_eq!(snap.jobs[0].job.status, JobStatus::Queued);
    }

    #[test]
    fn written_file_parses_back_to_the_same_snapshot() {
        let (t, s, id) = populated();
        let dir = t.path().join("out").join("Book");
        let path = s.write_project_snapshot(id, &dir).expect("write");
        assert_eq!(path, dir.join("project.json"));
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(text.contains("\"schema_version\": 1"));
        let back: ProjectSnapshot = serde_json::from_str(&text).expect("parse");
        assert_eq!(back.book, s.require_book(id).expect("book"));
        assert_eq!(back.chapter_map, s.load_chapter_map(id).expect("map"));
        assert_eq!(back.jobs.len(), 1);
    }

    #[test]
    fn rewriting_replaces_the_file_and_leaves_no_temp_files() {
        let (t, s, id) = populated();
        let dir = t.path().join("out");
        s.write_project_snapshot(id, &dir).expect("write");
        s.write_project_snapshot(id, &dir).expect("rewrite");
        let names: Vec<_> = std::fs::read_dir(&dir)
            .expect("dir")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("project.json")]);
    }

    #[test]
    fn unknown_book_is_an_error() {
        let (t, s) = temp_store();
        assert!(s.write_project_snapshot(BookId::new(), t.path()).is_err());
    }
}
