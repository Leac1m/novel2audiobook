//! Startup recovery (kill -9 during a chapter) and reconciliation against disk.
#![allow(clippy::expect_used)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::*;
use n2a_core::{ChapterMap, ItemStatus, JobStatus};
use n2a_jobs::{ItemError, JobProfile};
use n2a_store::{Job, Store};
use n2a_tts::{SpeechSettings, VoiceRef};

/// Insert a job whose items have the given statuses. Completed items get real files.
fn seed(
    store: &Store,
    map: &ChapterMap,
    out: &Path,
    status: JobStatus,
    items: &[ItemStatus],
) -> Job {
    let profile = JobProfile {
        voice: VoiceRef::new("v", "/v.onnx"),
        speech: SpeechSettings::default(),
    };
    let dir = out.join(format!("book-{}", map.book_id));
    let mut job = Job::new(
        map.book_id,
        store.next_queue_pos().expect("pos"),
        serde_json::to_value(profile).expect("json"),
        "standard",
        dir.clone(),
    );
    job.status = status;
    let rows: Vec<_> = map
        .in_output_order()
        .iter()
        .zip(items)
        .enumerate()
        .map(|(i, (s, st))| {
            let mut it = n2a_store::JobItem::pending(job.id, s.id, i as u32);
            it.status = *st;
            if *st == ItemStatus::Completed {
                let mp3 = dir
                    .join("chapters")
                    .join(format!("{:03} - Title.mp3", i + 1));
                let m4a = dir.join(".n2a/aac").join(format!("{}.m4a", s.id));
                for p in [&mp3, &m4a] {
                    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
                    std::fs::write(p, b"abc").expect("write");
                }
                it.file_name = Some(format!("{:03} - Title.mp3", i + 1));
                it.mp3_path = Some(mp3);
                it.aac_path = Some(m4a);
                it.mp3_size = Some(3);
                it.aac_size = Some(3);
                it.duration_ms = Some(1000);
                it.attempts = 1;
            }
            it
        })
        .collect();
    store.insert_job(&job, &rows).expect("insert job");
    job
}

fn job_of(r: &Rig, id: n2a_core::JobId) -> Job {
    r.engine
        .jobs()
        .expect("jobs")
        .into_iter()
        .find(|j| j.id == id)
        .expect("job")
}

#[test]
fn killed_mid_chapter_then_restart_pauses_cleans_up_and_resumes_without_regenerating() {
    let mut seeded: Option<(Job, Job, PathBuf, ChapterMap)> = None;
    let r = Rig::with_setup(|store, world, out| {
        let (m1, _, _) = map(world, &["a", "b", "c"], &[true; 3]);
        let (m2, _, _) = map(world, &["other"], &[true]);
        let j1 = seed(
            store,
            &m1,
            out,
            JobStatus::Running,
            &[
                ItemStatus::Completed,
                ItemStatus::Running,
                ItemStatus::Pending,
            ],
        );
        let j2 = seed(store, &m2, out, JobStatus::Queued, &[ItemStatus::Pending]);
        let tmp = j1.output_dir.join(".n2a/tmp");
        std::fs::create_dir_all(&tmp).expect("mkdir");
        std::fs::write(tmp.join("x.wav"), b"half a chapter").expect("write");
        std::fs::write(tmp.join("y.mp3.part"), b"half").expect("write");
        std::fs::write(j1.output_dir.join("chapters/notes.txt"), b"mine").expect("write");
        seeded = Some((j1, j2, tmp, m1));
    });
    let (j1, j2, tmp, _) = seeded.expect("seeded");

    let job = job_of(&r, j1.id);
    assert_eq!((job.status, job.interrupted), (JobStatus::Paused, true));
    let items = r.engine.items(j1.id).expect("items");
    assert_eq!(
        items.iter().map(|i| i.status).collect::<Vec<_>>(),
        vec![
            ItemStatus::Completed,
            ItemStatus::Pending,
            ItemStatus::Pending
        ]
    );
    assert_eq!(
        std::fs::read_dir(&tmp).expect("ls").count(),
        0,
        "scratch files are gone"
    );
    assert!(
        j1.output_dir.join("chapters/notes.txt").is_file(),
        "files the database does not know are never deleted"
    );
    assert!(
        r.engine.queue_paused().is_some(),
        "nothing resumes by itself"
    );
    assert_eq!(job_of(&r, j2.id).status, JobStatus::Queued);
    std::thread::sleep(Duration::from_millis(400));
    assert!(
        r.world.renders.lock().expect("lock").is_empty(),
        "no work starts at launch"
    );

    r.engine.resume(j1.id).expect("resume");
    wait("both finished", || {
        job_of(&r, j1.id).status == JobStatus::Completed
            && job_of(&r, j2.id).status == JobStatus::Completed
    });
    assert_eq!(
        r.world.render_count("a"),
        0,
        "the finished chapter was not regenerated"
    );
    assert_eq!(r.world.render_count("b"), 1);
    assert_eq!(r.world.render_count("c"), 1);
    assert!(!job_of(&r, j1.id).interrupted);
}

#[test]
fn missing_or_changed_outputs_are_made_again_and_nothing_else() {
    let mut seeded: Option<Job> = None;
    let r = Rig::with_setup(|store, world, out| {
        let (m, _, _) = map(world, &["a", "b", "c"], &[true; 3]);
        let j = seed(
            store,
            &m,
            out,
            JobStatus::Paused,
            &[ItemStatus::Completed; 3],
        );
        let items = store.list_items(j.id).expect("items");
        std::fs::remove_file(items[0].mp3_path.as_ref().expect("mp3")).expect("rm");
        std::fs::write(
            items[1].aac_path.as_ref().expect("aac"),
            b"a different size",
        )
        .expect("write");
        seeded = Some(j);
    });
    let j = seeded.expect("seeded");
    let items = r.engine.items(j.id).expect("items");
    assert_eq!(
        items.iter().map(|i| i.status).collect::<Vec<_>>(),
        vec![
            ItemStatus::Pending,
            ItemStatus::Pending,
            ItemStatus::Completed
        ]
    );
    let note = ItemError::decode(items[0].last_error.as_deref().expect("note")).expect("decodes");
    assert_eq!(note.code, "MISSING_OUTPUT");
    assert!(!note.message.is_empty());

    r.engine.resume(j.id).expect("resume");
    wait("finished", || {
        job_of(&r, j.id).status == JobStatus::Completed
    });
    assert_eq!(
        (
            r.world.render_count("a"),
            r.world.render_count("b"),
            r.world.render_count("c")
        ),
        (1, 1, 0)
    );
    let overwrite: Vec<bool> = r
        .world
        .renders
        .lock()
        .expect("lock")
        .iter()
        .map(|(_, o)| *o)
        .collect();
    assert_eq!(
        overwrite,
        vec![true, true],
        "our own earlier outputs may be replaced"
    );
}

#[test]
fn files_deleted_while_paused_are_noticed_on_resume() {
    let r = rig();
    let (m, _, _) = map(&r.world, &["a [[SLOW]]"], &[true]);
    // Seed through the public path: a completed chapter whose file vanishes after startup.
    let store = r.world.store.lock().expect("lock").clone().expect("store");
    let j = seed(
        &store,
        &m,
        &r.out,
        JobStatus::Paused,
        &[ItemStatus::Completed],
    );
    let items = store.list_items(j.id).expect("items");
    std::fs::remove_file(items[0].mp3_path.as_ref().expect("mp3")).expect("rm");
    r.world
        .texts
        .lock()
        .expect("lock")
        .insert(items[0].section_id, "a".into());
    r.engine.resume(j.id).expect("resume");
    wait("finished", || {
        job_of(&r, j.id).status == JobStatus::Completed
    });
    assert_eq!(r.world.render_count("a"), 1);
}

#[test]
fn nothing_to_recover_is_a_quiet_start() {
    let r = Rig::with_setup(|_, _, _| {});
    assert!(r.engine.queue_paused().is_none());
    assert!(r.engine.jobs().expect("jobs").is_empty());
    let _ = Arc::strong_count(&r.world);
}
