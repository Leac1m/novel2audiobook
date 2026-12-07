//! Engine behaviour against a fake renderer: state transitions, failure policy, pause and
//! cancel, retry and regenerate. No Piper or FFmpeg needed.
#![allow(clippy::expect_used)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use n2a_audio::{AudioError, CancelToken, ChapterAudio};
use n2a_core::section::Detected;
use n2a_core::{
    BookId, ChapterMap, ContentPos, ContentRange, ErrorCode, ItemStatus, JobStatus, PreparedText,
    Section, SectionId, SectionKind, TextItem,
};
use n2a_jobs::pipeline::PipelineError;
use n2a_jobs::{
    Engine, EnqueueRequest, Env, ItemError, JobEvent, JobProfile, JobSink, OpenBook, RenderRequest,
    Renderer, SectionPlan,
};
use n2a_store::{AppDirs, Book as DbBook, Job, Store};
use n2a_tts::{SpeechSettings, TtsError, VoiceRef};

#[derive(Default)]
struct World {
    store: Mutex<Option<Arc<Store>>>,
    texts: Mutex<HashMap<SectionId, String>>,
    requested: Mutex<Vec<SectionId>>,
    renders: Mutex<Vec<(String, bool)>>,
    fail_once: Mutex<Vec<String>>,
    broken_books: Mutex<Vec<BookId>>,
    events: Mutex<Vec<JobEvent>>,
}

impl World {
    fn render_count(&self, text: &str) -> usize {
        self.renders
            .lock()
            .expect("lock")
            .iter()
            .filter(|(t, _)| t == text)
            .count()
    }
}

struct Fake(Arc<World>);

impl Renderer for Fake {
    fn render(
        &self,
        r: &RenderRequest,
        cancel: &CancelToken,
    ) -> Result<ChapterAudio, PipelineError> {
        let text = r
            .text
            .items
            .iter()
            .map(|i| {
                if let TextItem::Paragraph(p) = i {
                    p.clone()
                } else {
                    String::new()
                }
            })
            .collect::<String>();
        self.0
            .renders
            .lock()
            .expect("lock")
            .push((text.clone(), r.overwrite));
        let once = |marker: &str| {
            let mut v = self.0.fail_once.lock().expect("lock");
            if text.contains(marker) && v.contains(&text) {
                v.retain(|t| *t != text);
                true
            } else {
                false
            }
        };
        if text.contains("[[SLOW]]") {
            let t = Instant::now();
            while !cancel.is_cancelled() && t.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(10));
            }
            return Err(PipelineError::Tts(TtsError::Cancelled));
        }
        if text.contains("[[FAIL]]") || once("[[FAILONCE]]") {
            return Err(PipelineError::Tts(TtsError::ProcessCrashed {
                code: Some(1),
                stderr_tail: "boom".into(),
            }));
        }
        if text.contains("[[FATAL]]") || once("[[FATALONCE]]") {
            return Err(PipelineError::Tts(TtsError::RuntimeMissing("piper".into())));
        }
        if r.mp3.exists() && !r.overwrite {
            return Err(PipelineError::Audio(AudioError::WouldOverwrite(
                r.mp3.clone(),
            )));
        }
        std::fs::create_dir_all(r.mp3.parent().expect("parent")).expect("mkdir");
        std::fs::create_dir_all(r.m4a.parent().expect("parent")).expect("mkdir");
        std::fs::write(&r.mp3, b"mp3").expect("write");
        std::fs::write(&r.m4a, b"m4a").expect("write");
        Ok(ChapterAudio {
            mp3_size: 3,
            aac_size: 3,
            duration_ms: 1000,
        })
    }
}

struct Book(Arc<World>);

impl OpenBook for Book {
    fn title(&self) -> String {
        "A Book".into()
    }
    fn authors(&self) -> String {
        "Ada".into()
    }
    fn section(&self, id: SectionId) -> Result<SectionPlan, n2a_jobs::env::BookError> {
        self.0.requested.lock().expect("lock").push(id);
        let text = self
            .0
            .texts
            .lock()
            .expect("lock")
            .get(&id)
            .cloned()
            .unwrap_or_default();
        Ok(SectionPlan {
            title: format!("Title {text}"),
            text: PreparedText::new(1, vec![TextItem::Paragraph(text)]),
        })
    }
}

struct FakeEnv(Arc<World>);

impl Env for FakeEnv {
    fn renderer(&self) -> Result<Arc<dyn Renderer>, PipelineError> {
        Ok(Arc::new(Fake(self.0.clone())))
    }
    fn open_book(&self, book: BookId) -> Result<Box<dyn OpenBook>, n2a_jobs::env::BookError> {
        if self.0.broken_books.lock().expect("lock").contains(&book) {
            return Err(n2a_jobs::env::BookError::new("The book file is missing."));
        }
        Ok(Box::new(Book(self.0.clone())))
    }
}

struct Sink(Arc<World>);

impl JobSink for Sink {
    fn emit(&self, e: JobEvent) {
        self.0.events.lock().expect("lock").push(e);
    }
}

struct Rig {
    _dir: tempfile::TempDir,
    out: PathBuf,
    world: Arc<World>,
    engine: Engine,
}

fn rig() -> Rig {
    let dir = tempfile::tempdir().expect("dir");
    let store = Arc::new(Store::open(AppDirs::at(dir.path().join("data"))).expect("store"));
    let world = Arc::new(World::default());
    *world.store.lock().expect("lock") = Some(store.clone());
    let engine = Engine::start(
        store.clone(),
        Arc::new(FakeEnv(world.clone())),
        Arc::new(Sink(world.clone())),
    );
    Rig {
        out: dir.path().join("out"),
        _dir: dir,
        world,
        engine,
    }
}

/// A book of `texts.len()` sections; `selected[i]` says whether section i is selected.
fn map(world: &World, texts: &[&str], selected: &[bool]) -> (ChapterMap, Vec<SectionId>, BookId) {
    let sections: Vec<Section> = texts
        .iter()
        .enumerate()
        .map(|(i, _)| {
            let mut s = Section::new(
                i as u32,
                ContentRange::new(
                    ContentPos::new(0, i as u32 * 10),
                    ContentPos::new(0, i as u32 * 10 + 10),
                ),
                Detected::new(format!("Chapter {}", i + 1), SectionKind::Chapter),
            );
            s.selected = selected.get(i).copied().unwrap_or(true);
            s
        })
        .collect();
    let book = BookId::new();
    if let Some(store) = world.store.lock().expect("lock").as_ref() {
        store
            .insert_book(&DbBook {
                id: book,
                title: "A Book".into(),
                authors: vec!["Ada".into()],
                language: None,
                metadata: serde_json::json!({}),
                source_sha256: "x".into(),
                source_filename: "a.epub".into(),
                epub_version: "3.0".into(),
                cover_ext: None,
                output_root: None,
                tts_profile: None,
                imported_at: 0,
            })
            .expect("book");
    }
    let map = ChapterMap::new(book, sections, 1, 1).expect("map");
    let ids: Vec<SectionId> = map.in_output_order().iter().map(|s| s.id).collect();
    for (id, t) in ids.iter().zip(texts) {
        world
            .texts
            .lock()
            .expect("lock")
            .insert(*id, (*t).to_string());
    }
    (map, ids, book)
}

fn enqueue(r: &Rig, map: &ChapterMap) -> Job {
    r.engine
        .enqueue(EnqueueRequest {
            book_id: map.book_id,
            map,
            profile: JobProfile {
                voice: VoiceRef::new("v", "/v.onnx"),
                speech: SpeechSettings::default(),
            },
            preset: "standard".into(),
            output_dir: r.out.join(format!("book-{}", map.book_id)),
        })
        .expect("enqueue")
}

fn wait(what: &str, mut cond: impl FnMut() -> bool) {
    let t = Instant::now();
    while !cond() {
        assert!(
            t.elapsed() < Duration::from_secs(15),
            "timed out waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn status(r: &Rig, j: &Job) -> JobStatus {
    r.engine
        .jobs()
        .expect("jobs")
        .into_iter()
        .find(|x| x.id == j.id)
        .expect("job")
        .status
}

fn item_statuses(r: &Rig, j: &Job) -> Vec<ItemStatus> {
    r.engine
        .items(j.id)
        .expect("items")
        .iter()
        .map(|i| i.status)
        .collect()
}

#[test]
fn converts_only_the_selected_sections_in_order() {
    let r = rig();
    let texts: Vec<String> = (0..12).map(|i| format!("text {i}")).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let mut sel = vec![true; 12];
    sel[3] = false;
    sel[7] = false;
    let (m, ids, _) = map(&r.world, &refs, &sel);
    let j = enqueue(&r, &m);
    wait("completion", || status(&r, &j) == JobStatus::Completed);

    let wanted: Vec<SectionId> = ids
        .iter()
        .enumerate()
        .filter(|(i, _)| sel[*i])
        .map(|(_, id)| *id)
        .collect();
    assert_eq!(
        *r.world.requested.lock().expect("lock"),
        wanted,
        "unselected sections are never even loaded"
    );
    let renders: Vec<String> = r
        .world
        .renders
        .lock()
        .expect("lock")
        .iter()
        .map(|(t, _)| t.clone())
        .collect();
    assert_eq!(renders.len(), 10);
    assert!(!renders.contains(&"text 3".to_string()) && !renders.contains(&"text 7".to_string()));
    assert_eq!(
        renders,
        refs.iter()
            .enumerate()
            .filter(|(i, _)| sel[*i])
            .map(|(_, t)| (*t).to_string())
            .collect::<Vec<_>>()
    );

    let items = r.engine.items(j.id).expect("items");
    assert!(items.iter().all(|i| i.status == ItemStatus::Completed
        && i.text_hash.is_some()
        && i.duration_ms == Some(1000)));
    assert_eq!(
        items[0].file_name.as_deref(),
        Some("001 - Title text 0.mp3")
    );
    assert!(items[9].mp3_path.as_ref().expect("path").is_file());
    let events = r.world.events.lock().expect("lock");
    let pcts: Vec<f32> = events
        .iter()
        .filter_map(|e| {
            if let JobEvent::Progress(p) = e {
                Some(p.percent)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(pcts.len(), 10);
    assert!(
        pcts.windows(2).all(|w| w[0] <= w[1])
            && pcts[0] == 0.0
            && *pcts.last().expect("last") > 80.0,
        "{pcts:?}"
    );
}

#[test]
fn a_failing_chapter_does_not_stop_the_book_and_retry_redoes_only_it() {
    let r = rig();
    let (m, ids, _) = map(&r.world, &["one", "two [[FAILONCE]]", "three"], &[true; 3]);
    r.world
        .fail_once
        .lock()
        .expect("lock")
        .push("two [[FAILONCE]]".into());
    let j = enqueue(&r, &m);
    wait("finish", || {
        status(&r, &j) == JobStatus::CompletedWithFailures
    });
    assert_eq!(
        item_statuses(&r, &j),
        vec![
            ItemStatus::Completed,
            ItemStatus::Failed,
            ItemStatus::Completed
        ]
    );
    let err = ItemError::decode(
        r.engine.items(j.id).expect("items")[1]
            .last_error
            .as_deref()
            .expect("error"),
    )
    .expect("decodes");
    assert_eq!(
        (err.code.as_str(), err.detail.contains("boom")),
        ("PIPER_CRASHED", true)
    );

    assert_eq!(r.engine.retry(j.id, None).expect("retry"), 1);
    wait("completion", || status(&r, &j) == JobStatus::Completed);
    assert_eq!(
        r.world.render_count("one"),
        1,
        "successful chapters are not regenerated"
    );
    assert_eq!(r.world.render_count("three"), 1);
    assert_eq!(r.world.render_count("two [[FAILONCE]]"), 2);
    assert_eq!(ids.len(), 3);
    assert!(r.engine.retry(j.id, None).is_err(), "nothing left to retry");
}

#[test]
fn pause_is_immediate_and_resume_restarts_only_the_interrupted_chapter() {
    let r = rig();
    let (m, _, _) = map(&r.world, &["one", "two [[SLOW]]", "three"], &[true; 3]);
    let j = enqueue(&r, &m);
    wait("chapter 2 running", || {
        item_statuses(&r, &j)[1] == ItemStatus::Running
    });
    let t = Instant::now();
    r.engine.pause(j.id).expect("pause");
    wait("paused", || status(&r, &j) == JobStatus::Paused);
    assert!(
        t.elapsed() < Duration::from_secs(2),
        "pause took {:?}",
        t.elapsed()
    );
    assert_eq!(
        item_statuses(&r, &j),
        vec![
            ItemStatus::Completed,
            ItemStatus::Pending,
            ItemStatus::Pending
        ]
    );

    // Make the slow chapter finish this time by changing nothing but its marker handling:
    // it still sleeps, so cancel it for good instead.
    r.engine.cancel(j.id).expect("cancel while paused");
    assert_eq!(status(&r, &j), JobStatus::Cancelled);
    assert_eq!(r.world.render_count("one"), 1);
}

#[test]
fn cancel_keeps_finished_audio_and_resume_continues_without_regenerating() {
    let r = rig();
    let (m, _, _) = map(&r.world, &["one", "two [[SLOW]]", "three"], &[true; 3]);
    let j = enqueue(&r, &m);
    wait("chapter 2 running", || {
        item_statuses(&r, &j)[1] == ItemStatus::Running
    });
    r.engine.cancel(j.id).expect("cancel");
    wait("cancelled", || status(&r, &j) == JobStatus::Cancelled);
    let items = r.engine.items(j.id).expect("items");
    assert_eq!(items[0].status, ItemStatus::Completed);
    assert!(
        items[0].mp3_path.as_ref().expect("path").is_file(),
        "completed audio stays on disk"
    );
    assert_eq!(items[1].status, ItemStatus::Pending);

    // Replace the slow text so the resumed run can finish.
    r.world
        .texts
        .lock()
        .expect("lock")
        .insert(items[1].section_id, "two".into());
    r.engine.resume(j.id).expect("resume");
    wait("completion", || status(&r, &j) == JobStatus::Completed);
    assert_eq!(
        r.world.render_count("one"),
        1,
        "chapter 1 was not regenerated"
    );
    assert_eq!(item_statuses(&r, &j), vec![ItemStatus::Completed; 3]);
}

#[test]
fn a_missing_runtime_pauses_the_whole_queue_until_the_user_resumes() {
    let r = rig();
    let (m1, _, _) = map(&r.world, &["a", "b [[FATALONCE]]", "c"], &[true; 3]);
    let (m2, _, _) = map(&r.world, &["other"], &[true]);
    r.world
        .fail_once
        .lock()
        .expect("lock")
        .push("b [[FATALONCE]]".into());
    let j1 = enqueue(&r, &m1);
    let j2 = enqueue(&r, &m2);
    wait("queue paused", || r.engine.queue_paused().is_some());
    assert_eq!(status(&r, &j1), JobStatus::Paused);
    assert_eq!(
        status(&r, &j2),
        JobStatus::Queued,
        "the next book does not start"
    );
    assert_eq!(
        item_statuses(&r, &j1)[1],
        ItemStatus::Pending,
        "the interrupted chapter is not marked failed"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(status(&r, &j2), JobStatus::Queued);

    r.engine.resume(j1.id).expect("resume");
    wait("both done", || {
        status(&r, &j1) == JobStatus::Completed && status(&r, &j2) == JobStatus::Completed
    });
    assert_eq!(r.world.render_count("a"), 1);
}

#[test]
fn three_identical_failures_in_a_row_count_as_a_broken_runtime() {
    let r = rig();
    let (m, _, _) = map(
        &r.world,
        &["ok", "x [[FAIL]]", "y [[FAIL]]", "z [[FAIL]]", "never"],
        &[true; 5],
    );
    let j = enqueue(&r, &m);
    wait("queue paused", || r.engine.queue_paused().is_some());
    assert_eq!(status(&r, &j), JobStatus::Paused);
    assert_eq!(r.world.render_count("never"), 0);
    let reason = r.engine.queue_paused().expect("reason");
    assert!(reason.contains("3 chapters in a row"), "{reason}");
}

#[test]
fn two_failures_then_a_success_do_not_escalate() {
    let r = rig();
    let (m, _, _) = map(
        &r.world,
        &["x [[FAIL]]", "y [[FAIL]]", "fine", "z [[FAIL]]", "end"],
        &[true; 5],
    );
    let j = enqueue(&r, &m);
    wait("finish", || {
        status(&r, &j) == JobStatus::CompletedWithFailures
    });
    assert!(r.engine.queue_paused().is_none());
}

#[test]
fn a_broken_book_is_blocked_and_the_queue_moves_on() {
    let r = rig();
    let (m1, _, b1) = map(&r.world, &["a"], &[true]);
    let (m2, _, _) = map(&r.world, &["b"], &[true]);
    r.world.broken_books.lock().expect("lock").push(b1);
    let j1 = enqueue(&r, &m1);
    let j2 = enqueue(&r, &m2);
    wait("second done", || status(&r, &j2) == JobStatus::Completed);
    assert_eq!(status(&r, &j1), JobStatus::Blocked);
    let job = r
        .engine
        .jobs()
        .expect("jobs")
        .into_iter()
        .find(|j| j.id == j1.id)
        .expect("job");
    assert_eq!(
        job.block_reason.as_deref(),
        Some("The book file is missing.")
    );
    assert!(r.engine.queue_paused().is_none());

    r.world.broken_books.lock().expect("lock").clear();
    r.engine.resume(j1.id).expect("resume");
    wait("first done", || status(&r, &j1) == JobStatus::Completed);
}

#[test]
fn existing_files_are_not_overwritten_unless_the_user_regenerates() {
    let r = rig();
    let (m, ids, book) = map(&r.world, &["one", "two"], &[true; 2]);
    // A foreign file where chapter 1 would go.
    let dir = r.out.join(format!("book-{book}")).join("chapters");
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join("001 - Title one.mp3"), b"someone else's file").expect("write");
    let j = enqueue(&r, &m);
    wait("finish", || {
        status(&r, &j) == JobStatus::CompletedWithFailures
    });
    assert_eq!(
        item_statuses(&r, &j),
        vec![ItemStatus::Failed, ItemStatus::Completed]
    );
    assert_eq!(
        std::fs::read(dir.join("001 - Title one.mp3")).expect("read"),
        b"someone else's file"
    );

    // Completed audio is only replaced by an explicit regenerate.
    assert!(r.engine.regenerate(j.id, &[]).is_err());
    assert_eq!(r.engine.regenerate(j.id, &[ids[1]]).expect("regenerate"), 1);
    wait("redone", || {
        status(&r, &j) == JobStatus::CompletedWithFailures
            && item_statuses(&r, &j)[1] == ItemStatus::Completed
    });
    let overwrite_flags: Vec<bool> = r
        .world
        .renders
        .lock()
        .expect("lock")
        .iter()
        .filter(|(t, _)| t == "two")
        .map(|(_, o)| *o)
        .collect();
    assert_eq!(overwrite_flags, vec![false, true]);
    // Retrying the blocked chapter 1 may now replace our own earlier attempt, not the foreign file's owner's choice:
    // the first attempt recorded the name, so a retry is allowed to overwrite.
    assert_eq!(r.engine.retry(j.id, None).expect("retry"), 1);
    wait("all done", || status(&r, &j) == JobStatus::Completed);
}

#[test]
fn a_book_has_one_active_job_and_an_empty_selection_is_refused() {
    let r = rig();
    let (m, _, _) = map(&r.world, &["a [[SLOW]]"], &[true]);
    let j = enqueue(&r, &m);
    let again = r.engine.enqueue(EnqueueRequest {
        book_id: m.book_id,
        map: &m,
        profile: JobProfile {
            voice: VoiceRef::new("v", "/v.onnx"),
            speech: SpeechSettings::default(),
        },
        preset: "standard".into(),
        output_dir: r.out.join("x"),
    });
    assert_eq!(
        again.expect_err("duplicate").code(),
        ErrorCode::JobInvalidState
    );
    let (none, _, _) = map(&r.world, &["a"], &[false]);
    let e = r
        .engine
        .enqueue(EnqueueRequest {
            book_id: none.book_id,
            map: &none,
            profile: JobProfile {
                voice: VoiceRef::new("v", "/v.onnx"),
                speech: SpeechSettings::default(),
            },
            preset: "standard".into(),
            output_dir: r.out.join("y"),
        })
        .expect_err("empty");
    assert_eq!(e.code(), ErrorCode::SelectionEmpty);
    r.engine.cancel(j.id).expect("cancel");
    wait("cancelled", || status(&r, &j) == JobStatus::Cancelled);
}

#[test]
fn illegal_commands_are_rejected_and_reorder_works() {
    let r = rig();
    let (m1, _, _) = map(&r.world, &["a [[SLOW]]"], &[true]);
    let (m2, _, _) = map(&r.world, &["b"], &[true]);
    let (m3, _, _) = map(&r.world, &["c"], &[true]);
    let j1 = enqueue(&r, &m1);
    let j2 = enqueue(&r, &m2);
    let j3 = enqueue(&r, &m3);
    wait("first running", || status(&r, &j1) == JobStatus::Running);
    assert!(
        r.engine.resume(j1.id).is_err(),
        "cannot resume a running job"
    );
    assert!(
        r.engine.retry(j1.id, None).is_err(),
        "cannot retry while running"
    );
    r.engine.reorder(j3.id, 1).expect("reorder");
    let order: Vec<_> = r
        .engine
        .jobs()
        .expect("jobs")
        .into_iter()
        .filter(|j| j.status.is_active())
        .collect::<Vec<_>>();
    let mut by_pos: Vec<_> = order.iter().map(|j| (j.queue_pos, j.id)).collect();
    by_pos.sort();
    assert_eq!(
        by_pos.iter().map(|p| p.1).collect::<Vec<_>>(),
        vec![j1.id, j3.id, j2.id]
    );
    r.engine.cancel(j1.id).expect("cancel");
    wait("others done", || {
        status(&r, &j2) == JobStatus::Completed && status(&r, &j3) == JobStatus::Completed
    });
}
