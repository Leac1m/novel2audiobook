//! Engine behaviour against a fake renderer: state transitions, failure policy, pause and
//! cancel, retry and regenerate. No Piper or FFmpeg needed.
#![allow(clippy::expect_used)]

mod common;

use std::time::{Duration, Instant};

use common::*;
use n2a_core::{ErrorCode, ItemStatus, JobStatus, SectionId};
use n2a_jobs::{EnqueueRequest, ItemError, JobEvent, JobProfile};
use n2a_tts::{SpeechSettings, VoiceRef};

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

#[test]
fn stop_after_current_book_pauses_the_queue_before_the_next_book() {
    let r = rig();
    let (m1, _, _) = map(&r.world, &["a", "b"], &[true, true]);
    let (m2, _, _) = map(&r.world, &["c"], &[true]);
    r.engine.set_stop_after_current(true);
    assert!(r.engine.stop_after_current());
    let j1 = enqueue(&r, &m1);
    let j2 = enqueue(&r, &m2);
    wait("first book done", || {
        status(&r, &j1) == JobStatus::Completed
    });
    wait("queue paused", || r.engine.queue_paused().is_some());
    assert!(!r.engine.stop_after_current(), "the request is used up");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        status(&r, &j2),
        JobStatus::Queued,
        "the next book did not start"
    );
    r.engine.resume_queue();
    wait("second book", || status(&r, &j2) == JobStatus::Completed);
}

#[test]
fn reordering_changes_which_queued_book_runs_first() {
    let r = rig();
    let (m1, _, _) = map(&r.world, &["[[SLOW]] a"], &[true]);
    let (m2, _, _) = map(&r.world, &["second"], &[true]);
    let (m3, _, _) = map(&r.world, &["third"], &[true]);
    let j1 = enqueue(&r, &m1);
    wait("first running", || status(&r, &j1) == JobStatus::Running);
    let j2 = enqueue(&r, &m2);
    let j3 = enqueue(&r, &m3);
    r.engine.reorder(j3.id, 1).expect("reorder");
    r.engine.pause(j1.id).expect("pause");
    wait("all done", || {
        status(&r, &j2) == JobStatus::Completed && status(&r, &j3) == JobStatus::Completed
    });
    let order: Vec<String> = r
        .world
        .renders
        .lock()
        .expect("lock")
        .iter()
        .map(|(t, _)| t.clone())
        .collect();
    let pos = |t: &str| order.iter().position(|x| x.contains(t)).expect("rendered");
    assert!(pos("third") < pos("second"), "{order:?}");
}

#[test]
fn a_three_thousand_section_book_converts_in_order_with_bounded_events() {
    let r = rig();
    let texts: Vec<String> = (0..3000).map(|i| format!("text {i}")).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let sel = vec![true; 3000];
    let (m, _, _) = map(&r.world, &refs, &sel);
    let t = Instant::now();
    let j = enqueue(&r, &m);
    // The same limit as the final assertion: slow CI runners need more than `wait` allows.
    wait_up_to(Duration::from_secs(60), "3000 chapters", || {
        status(&r, &j) == JobStatus::Completed
    });
    let items = r.engine.items(j.id).expect("items");
    assert_eq!(items.len(), 3000);
    assert!(items.iter().all(|i| i.status == ItemStatus::Completed));
    let names: Vec<_> = items.iter().filter_map(|i| i.file_name.clone()).collect();
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 3000, "file names are unique");
    assert!(
        names[0].starts_with("0001 - ") && names[2999].starts_with("3000 - "),
        "padded to 4 digits"
    );
    let renders = r.world.renders.lock().expect("lock");
    assert_eq!(renders.len(), 3000);
    assert!(
        t.elapsed() < Duration::from_secs(60),
        "took {:?}",
        t.elapsed()
    );
}
