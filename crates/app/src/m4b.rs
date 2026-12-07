//! Building a book's M4B from its finished chapters (the `n2a m4b` command and the Output tab).

use std::collections::HashMap;
use std::path::PathBuf;

use n2a_audio::{AudioError, CancelToken, M4bChapter, M4bRequest, build_m4b};
use n2a_core::naming::sanitize_component;
use n2a_core::{BookId, BuildStatus, ItemStatus, SectionId};
use n2a_store::{M4bBuild, Store};

use crate::library::Library;
use crate::speech::{Speech, SpeechError};

#[derive(Debug, Clone)]
pub struct M4bOutcome {
    pub path: PathBuf,
    pub duration_ms: u64,
    pub size: u64,
    pub chapters: usize,
    pub reencoded: bool,
}

/// The finished AAC copy of each section, newest conversion winning, in the current output order.
fn chapters_for(
    store: &Store,
    lib: &Library,
    book: BookId,
) -> Result<(Vec<M4bChapter>, n2a_store::Job), SpeechError> {
    let mut jobs = store.jobs_for_book(book)?;
    jobs.sort_by_key(|j| j.created_at);
    let latest = jobs
        .last()
        .cloned()
        .ok_or_else(|| SpeechError::NotFound("This book has not been converted yet.".into()))?;
    let mut done: HashMap<SectionId, PathBuf> = HashMap::new();
    for j in &jobs {
        for i in store.list_items(j.id)? {
            if let (ItemStatus::Completed, Some(p)) = (i.status, i.aac_path)
                && p.is_file()
            {
                done.insert(i.section_id, p);
            }
        }
    }
    let opened = lib
        .open_book(book)
        .map_err(|e| SpeechError::NotFound(e.to_string()))?;
    let chapters = opened
        .map
        .in_output_order()
        .into_iter()
        .filter(|s| s.selected)
        .filter_map(|s| {
            done.get(&s.id).map(|p| M4bChapter {
                title: s.title().to_string(),
                m4a: p.clone(),
            })
        })
        .collect();
    Ok((chapters, latest))
}

/// Build (or rebuild) the book's M4B next to its chapters. Records the attempt, so a failed
/// build is visible and can simply be run again; the MP3 files are never touched.
pub fn build_book_m4b(
    lib: &Library,
    book: BookId,
    cancel: &CancelToken,
) -> Result<M4bOutcome, SpeechError> {
    let store = lib.store();
    let (chapters, job) = chapters_for(store, lib, book)?;
    let b = store
        .get_book(book)?
        .ok_or_else(|| SpeechError::NotFound("That book is not in the library.".into()))?;
    let sp = Speech::new(store);
    let (ff, _) = sp.ffmpeg()?;
    let mut rec = M4bBuild::started(job.id);
    store.insert_build(&rec)?;
    let out = job
        .output_dir
        .join(format!("{}.m4b", sanitize_component(&b.title)));
    let cover = b
        .cover_ext
        .as_deref()
        .map(|e| store.dirs().cover(book, e))
        .filter(|p| p.is_file());
    let tmp = job.output_dir.join(".n2a").join("tmp").join("m4b");
    let r = build_m4b(
        &ff,
        &M4bRequest {
            chapters: &chapters,
            title: &b.title,
            artist: &b.authors.join(", "),
            comment: "",
            cover: cover.as_deref(),
            preset: sp.preset()?,
            out: &out,
            tmp_dir: &tmp,
        },
        cancel,
    );
    rec.finished_at = Some(crate_now());
    match r {
        Ok(res) => {
            rec.status = BuildStatus::Completed;
            rec.path = Some(out.clone());
            store.update_build(&rec)?;
            Ok(M4bOutcome {
                path: out,
                duration_ms: res.duration_ms,
                size: res.size,
                chapters: chapters.len(),
                reencoded: res.reencoded,
            })
        }
        Err(e) => {
            rec.status = BuildStatus::Failed;
            rec.error = Some(match &e {
                AudioError::Cancelled => "The build was cancelled.".into(),
                other => other.to_string(),
            });
            store.update_build(&rec)?;
            Err(e.into())
        }
    }
}

fn crate_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
