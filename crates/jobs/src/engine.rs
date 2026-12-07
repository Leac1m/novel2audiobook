//! The conversion engine: one worker thread, sequential chapters, immediate pause and
//! cancel, and the failure policy (architecture §8).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use n2a_audio::{AudioError, CancelToken, Tags};
use n2a_core::naming::{chapter_file_stem, unique_file_name};
use n2a_core::{BookId, ChapterMap, ErrorCode, ItemStatus, JobId, JobStatus, SectionId, text_hash};
use n2a_store::{Job, JobItem, Store, StoreError, now_unix};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::env::{Env, JobEvent, JobProfile, JobSink, Progress, RenderRequest, preset_from_name};
use crate::machine::{ItemCmd, JobCmd, TransitionError, item_next, job_next};
use crate::pipeline::PipelineError;

/// Three failures in a row with the same signature mean the runtime is broken (§8.4).
pub const ESCALATION_THRESHOLD: usize = 3;
const IDLE_POLL: Duration = Duration::from_millis(500);

#[derive(Debug, Error)]
pub enum JobError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("{0}")]
    Transition(#[from] TransitionError),
    #[error("That conversion was not found.")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error("Select at least one chapter to convert.")]
    NothingSelected,
}

impl JobError {
    pub fn code(&self) -> ErrorCode {
        match self {
            JobError::Store(e) => e.code(),
            JobError::Transition(_) | JobError::Invalid(_) => ErrorCode::JobInvalidState,
            JobError::NotFound => ErrorCode::JobNotFound,
            JobError::NothingSelected => ErrorCode::SelectionEmpty,
        }
    }
}

pub type Result<T> = std::result::Result<T, JobError>;

/// How a failed chapter is recorded in `job_items.last_error`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemError {
    pub code: String,
    pub message: String,
    pub detail: String,
}

impl ItemError {
    pub fn from_pipeline(e: &PipelineError) -> Self {
        Self {
            code: e.code().as_str().to_string(),
            message: e.to_string(),
            detail: e.detail(),
        }
    }

    pub fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| self.message.clone())
    }

    pub fn decode(s: &str) -> Option<Self> {
        serde_json::from_str(s).ok()
    }
}

pub struct EnqueueRequest<'a> {
    pub book_id: BookId,
    /// Only sections with `selected == true` become items (CH-05).
    pub map: &'a ChapterMap,
    pub profile: JobProfile,
    /// `standard` or `high`.
    pub preset: String,
    pub output_dir: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Interrupt {
    Pause,
    Cancel,
}

struct Inner {
    running: Option<JobId>,
    interrupt: Option<Interrupt>,
    token: CancelToken,
    queue_paused: Option<String>,
    /// Pause the whole queue once the running job ends (JOB-13).
    stop_after: bool,
    stop: bool,
}

struct Core {
    store: Arc<Store>,
    env: Arc<dyn Env>,
    sink: Arc<dyn JobSink>,
    m: Mutex<Inner>,
    cv: Condvar,
}

impl Core {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.m.lock().unwrap_or_else(|p| p.into_inner())
    }
}

pub struct Engine {
    core: Arc<Core>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn job_event(j: &Job) -> JobEvent {
    JobEvent::JobChanged {
        job_id: j.id,
        book_id: j.book_id,
        status: j.status,
    }
}

impl Engine {
    /// Recover from an earlier stop, then start the worker. An interrupted job comes back
    /// Paused and the queue stays paused until the user resumes (ADR-007).
    pub fn start(store: Arc<Store>, env: Arc<dyn Env>, sink: Arc<dyn JobSink>) -> Engine {
        let report = crate::recover::recover(&store).unwrap_or_else(|e| {
            tracing::error!("recovery failed: {e}");
            crate::recover::RecoveryReport::default()
        });
        let core = Arc::new(Core {
            store,
            env,
            sink,
            m: Mutex::new(Inner {
                running: None,
                interrupt: None,
                token: CancelToken::new(),
                queue_paused: None,
                stop_after: false,
                stop: false,
            }),
            cv: Condvar::new(),
        });
        if !report.interrupted.is_empty() {
            let reason =
                "The app was closed during a conversion. Resume when you are ready.".to_string();
            core.lock().queue_paused = Some(reason.clone());
            core.sink.emit(JobEvent::QueuePaused { reason });
        }
        let c = core.clone();
        let handle = std::thread::Builder::new()
            .name("n2a-worker".into())
            .spawn(move || worker_loop(&c))
            .ok();
        Engine {
            core,
            thread: Mutex::new(handle),
        }
    }

    /// Stop the worker, interrupting any running chapter. Progress is already saved.
    pub fn shutdown(&self) {
        {
            let mut g = self.core.lock();
            g.stop = true;
            g.token.cancel();
        }
        self.core.cv.notify_all();
        if let Ok(mut t) = self.thread.lock()
            && let Some(h) = t.take()
        {
            let _ = h.join();
        }
    }

    /// Ask the queue to pause as soon as the book being converted is finished.
    pub fn set_stop_after_current(&self, on: bool) {
        self.core.lock().stop_after = on;
    }

    pub fn stop_after_current(&self) -> bool {
        self.core.lock().stop_after
    }

    pub fn queue_paused(&self) -> Option<String> {
        self.core.lock().queue_paused.clone()
    }

    pub fn enqueue(&self, req: EnqueueRequest<'_>) -> Result<Job> {
        let selected = req.map.selected_sections();
        if selected.is_empty() {
            return Err(JobError::NothingSelected);
        }
        let _g = self.core.lock();
        let store = &self.core.store;
        let profile =
            serde_json::to_value(&req.profile).map_err(|e| JobError::Invalid(e.to_string()))?;
        let mut job = Job::new(
            req.book_id,
            store.next_queue_pos()?,
            profile,
            &req.preset,
            req.output_dir,
        );
        let items: Vec<JobItem> = selected
            .iter()
            .enumerate()
            .map(|(i, s)| JobItem::pending(job.id, s.id, i as u32))
            .collect();
        store.insert_job(&job, &items)?;
        job.status = JobStatus::Queued;
        self.core.sink.emit(job_event(&job));
        self.core.cv.notify_all();
        Ok(job)
    }

    fn load(&self, id: JobId) -> Result<Job> {
        self.core.store.get_job(id)?.ok_or(JobError::NotFound)
    }

    fn save(&self, j: &Job) -> Result<()> {
        self.core.store.update_job(j)?;
        self.core.sink.emit(job_event(j));
        Ok(())
    }

    /// Stop now: the current chapter's process is killed and its partial output discarded.
    pub fn pause(&self, id: JobId) -> Result<()> {
        self.stop_job(id, Interrupt::Pause)
    }

    /// Like pause, but the job leaves the active queue. Finished chapters are kept.
    pub fn cancel(&self, id: JobId) -> Result<()> {
        self.stop_job(id, Interrupt::Cancel)
    }

    fn stop_job(&self, id: JobId, how: Interrupt) -> Result<()> {
        let mut g = self.core.lock();
        if g.running == Some(id) {
            g.interrupt = Some(how);
            g.token.cancel();
            return Ok(());
        }
        let mut j = self.load(id)?;
        j.status = job_next(
            j.status,
            if how == Interrupt::Pause {
                JobCmd::Pause
            } else {
                JobCmd::Cancel
            },
        )?;
        if how == Interrupt::Cancel {
            j.finished_at = Some(now_unix());
        }
        self.save(&j)
    }

    /// Put a paused, blocked or cancelled job back in the queue. Resuming also lifts a
    /// queue-wide pause, since the user has had the chance to fix its cause.
    pub fn resume(&self, id: JobId) -> Result<()> {
        let mut g = self.core.lock();
        let mut j = self.load(id)?;
        j.status = job_next(j.status, JobCmd::Resume)?;
        crate::recover::reconcile(&self.core.store, &j)?;
        j.block_reason = None;
        j.interrupted = false;
        j.finished_at = None;
        self.save(&j)?;
        if g.queue_paused.take().is_some() {
            self.core.sink.emit(JobEvent::QueueResumed);
        }
        drop(g);
        self.core.cv.notify_all();
        Ok(())
    }

    /// Lift a queue-wide pause without picking a job.
    pub fn resume_queue(&self) {
        if self.core.lock().queue_paused.take().is_some() {
            self.core.sink.emit(JobEvent::QueueResumed);
        }
        self.core.cv.notify_all();
    }

    /// Re-queue failed chapters (all of them, or the given ones).
    pub fn retry(&self, id: JobId, only: Option<&[SectionId]>) -> Result<usize> {
        self.reopen(id, only, ItemStatus::Failed, ItemCmd::Retry)
    }

    /// The only way to replace finished audio: explicit, per chapter.
    pub fn regenerate(&self, id: JobId, sections: &[SectionId]) -> Result<usize> {
        if sections.is_empty() {
            return Err(JobError::Invalid(
                "Choose the chapters to regenerate.".into(),
            ));
        }
        self.reopen(
            id,
            Some(sections),
            ItemStatus::Completed,
            ItemCmd::Regenerate,
        )
    }

    fn reopen(
        &self,
        id: JobId,
        only: Option<&[SectionId]>,
        from: ItemStatus,
        cmd: ItemCmd,
    ) -> Result<usize> {
        let g = self.core.lock();
        if g.running == Some(id) {
            return Err(JobError::Invalid("Pause the conversion first.".into()));
        }
        let mut j = self.load(id)?;
        let mut n = 0;
        for mut it in self.core.store.list_items(id)? {
            if it.status != from || only.is_some_and(|o| !o.contains(&it.section_id)) {
                continue;
            }
            it.status = item_next(it.status, cmd)?;
            it.last_error = None;
            self.core.store.update_item(&it)?;
            n += 1;
        }
        if n == 0 {
            return Err(JobError::Invalid("There is nothing to redo.".into()));
        }
        if matches!(
            j.status,
            JobStatus::Completed | JobStatus::CompletedWithFailures
        ) {
            j.status = job_next(j.status, JobCmd::Requeue)?;
            j.finished_at = None;
            self.save(&j)?;
        }
        drop(g);
        self.core.cv.notify_all();
        Ok(n)
    }

    /// Move a queued job to a new position in the queue (0 is first).
    pub fn reorder(&self, id: JobId, new_index: usize) -> Result<()> {
        let _g = self.core.lock();
        let mut active = self.core.store.list_active_jobs()?;
        let from = active
            .iter()
            .position(|j| j.id == id)
            .ok_or(JobError::NotFound)?;
        let job = active.remove(from);
        active.insert(new_index.min(active.len()), job);
        for (pos, mut j) in active.into_iter().enumerate() {
            if j.queue_pos != pos as i64 {
                j.queue_pos = pos as i64;
                self.core.store.update_job(&j)?;
            }
        }
        Ok(())
    }

    pub fn jobs(&self) -> Result<Vec<Job>> {
        Ok(self.core.store.list_jobs()?)
    }

    pub fn items(&self, id: JobId) -> Result<Vec<JobItem>> {
        Ok(self.core.store.list_items(id)?)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn worker_loop(core: &Arc<Core>) {
    loop {
        let job = {
            let mut g = core.lock();
            loop {
                if g.stop {
                    return;
                }
                if g.queue_paused.is_none()
                    && let Ok(active) = core.store.list_active_jobs()
                    && let Some(j) = active.into_iter().find(|j| j.status == JobStatus::Queued)
                {
                    break claim(core, &mut g, j);
                }
                g = core
                    .cv
                    .wait_timeout(g, IDLE_POLL)
                    .map(|(g, _)| g)
                    .unwrap_or_else(|p| p.into_inner().0);
            }
        };
        if let Some(job) = job {
            run_job(core, job);
        }
    }
}

/// Queued to Running, atomically with respect to commands (the caller holds the lock).
fn claim(core: &Core, g: &mut Inner, mut j: Job) -> Option<Job> {
    j.status = job_next(j.status, JobCmd::Start).ok()?;
    j.started_at.get_or_insert_with(now_unix);
    j.finished_at = None;
    j.block_reason = None;
    j.interrupted = false;
    core.store.update_job(&j).ok()?;
    g.running = Some(j.id);
    g.interrupt = None;
    g.token = CancelToken::new();
    core.sink.emit(job_event(&j));
    Some(j)
}

enum JobEnd {
    Finished {
        failures: bool,
    },
    Paused,
    Cancelled,
    Blocked(String),
    /// Runtime-fatal: pause the job and the whole queue.
    Stopped(String),
}

fn run_job(core: &Arc<Core>, mut job: Job) {
    let end = run_items(core, &mut job);
    let mut g = core.lock();
    g.running = None;
    g.interrupt = None;
    let (cmd, reason) = match &end {
        JobEnd::Finished { failures } => (
            JobCmd::Finish {
                failures: *failures,
            },
            None,
        ),
        JobEnd::Paused => (JobCmd::Pause, None),
        JobEnd::Cancelled => (JobCmd::Cancel, None),
        JobEnd::Blocked(r) => (JobCmd::Block, Some(r.clone())),
        JobEnd::Stopped(r) => (JobCmd::Pause, Some(r.clone())),
    };
    if let Ok(next) = job_next(job.status, cmd) {
        job.status = next;
        job.block_reason = reason;
        if matches!(end, JobEnd::Finished { .. } | JobEnd::Cancelled) {
            job.finished_at = Some(now_unix());
        }
        if let Err(e) = core.store.update_job(&job) {
            tracing::error!(job_id = %job.id, "could not save the job state: {e}");
        }
        core.sink.emit(job_event(&job));
    }
    if let JobEnd::Stopped(reason) = end {
        g.queue_paused = Some(reason.clone());
        core.sink.emit(JobEvent::QueuePaused { reason });
    } else if std::mem::take(&mut g.stop_after) && g.queue_paused.is_none() {
        let reason = "The queue stopped after the book, as you asked.".to_string();
        g.queue_paused = Some(reason.clone());
        core.sink.emit(JobEvent::QueuePaused { reason });
    }
}

fn pending_interrupt(core: &Core) -> Option<Interrupt> {
    let g = core.lock();
    if g.stop {
        Some(Interrupt::Pause)
    } else {
        g.interrupt
    }
}

fn run_items(core: &Arc<Core>, job: &mut Job) -> JobEnd {
    let renderer = match core.env.renderer() {
        Ok(r) => r,
        Err(e) => return JobEnd::Stopped(e.to_string()),
    };
    let book = match core.env.open_book(job.book_id) {
        Ok(b) => b,
        Err(e) => return JobEnd::Blocked(e.message),
    };
    let profile: JobProfile = match serde_json::from_value(job.tts_profile.clone()) {
        Ok(p) => p,
        Err(e) => {
            return JobEnd::Blocked(format!(
                "The saved voice settings for this conversion could not be read: {e}"
            ));
        }
    };
    let profile_hash = profile.hash();
    let tmp_dir = job.output_dir.join(".n2a").join("tmp");
    for d in [
        job.output_dir.join("chapters"),
        job.output_dir.join(".n2a").join("aac"),
        tmp_dir.clone(),
    ] {
        if let Err(e) = std::fs::create_dir_all(&d) {
            return JobEnd::Blocked(format!("Cannot write to {}: {e}", d.display()));
        }
    }
    let mut items = match core.store.list_items(job.id) {
        Ok(i) => i,
        Err(e) => return JobEnd::Stopped(e.to_string()),
    };
    // Titles, texts and sizes, once per run.
    let mut plans = Vec::with_capacity(items.len());
    for it in &items {
        match book.section(it.section_id) {
            Ok(p) => plans.push(p),
            Err(e) => return JobEnd::Blocked(e.message),
        }
    }
    let total = items.len();
    let total_chars: u64 = plans
        .iter()
        .map(|p| p.text.char_count as u64)
        .sum::<u64>()
        .max(1);
    let mut taken: HashSet<String> = items
        .iter()
        .filter_map(|i| i.file_name.as_ref().map(|n| n.to_lowercase()))
        .collect();
    let mut done_chars: u64 = items
        .iter()
        .zip(&plans)
        .filter(|(i, _)| i.status == ItemStatus::Completed)
        .map(|(_, p)| p.text.char_count as u64)
        .sum();
    let mut session_chars = 0u64;
    let mut session_items = 0usize;
    let session_start = Instant::now();
    let mut streak: Vec<String> = Vec::new();
    let preset = preset_from_name(&job.audio_preset);
    let (book_title, authors) = (book.title(), book.authors());

    for idx in 0..items.len() {
        if items[idx].status != ItemStatus::Pending {
            continue;
        }
        match pending_interrupt(core) {
            Some(Interrupt::Cancel) => return JobEnd::Cancelled,
            Some(Interrupt::Pause) => return JobEnd::Paused,
            None => {}
        }
        let plan = &plans[idx];
        let section_id = items[idx].section_id;
        // Start: persist before any work so a crash leaves a clear trail.
        let first_attempt = items[idx].file_name.is_none();
        let file_name = match items[idx].file_name.clone() {
            Some(n) => n,
            None => unique_file_name(
                &chapter_file_stem(idx + 1, total, &plan.title),
                "mp3",
                &mut taken,
            ),
        };
        let was_completed_before = items[idx].mp3_path.is_some();
        {
            let it = &mut items[idx];
            let Ok(next) = item_next(it.status, ItemCmd::Start) else {
                continue;
            };
            it.status = next;
            it.attempts += 1;
            it.started_at = Some(now_unix());
            it.finished_at = None;
            it.file_name = Some(file_name.clone());
            if let Err(e) = core.store.update_item(it) {
                return JobEnd::Stopped(e.to_string());
            }
        }
        core.sink.emit(JobEvent::ItemChanged {
            job_id: job.id,
            section_id,
        });
        let eta = eta(
            session_chars,
            session_items,
            session_start.elapsed(),
            total_chars - done_chars,
        );
        core.sink.emit(JobEvent::Progress(Progress {
            job_id: job.id,
            book_id: job.book_id,
            item_index: idx + 1,
            total,
            current_title: plan.title.clone(),
            percent: percent(done_chars, total_chars),
            eta_seconds: eta,
        }));

        let id = section_id.to_string();
        let req = RenderRequest {
            voice: profile.voice.clone(),
            text: plan.text.clone(),
            speech: profile.speech.clone(),
            preset,
            tags: Tags {
                title: plan.title.clone(),
                album: book_title.clone(),
                artist: authors.clone(),
                track: Some((idx as u32 + 1, total as u32)),
            },
            wav: tmp_dir.join(format!("{id}.wav")),
            mp3: job.output_dir.join("chapters").join(&file_name),
            m4a: job
                .output_dir
                .join(".n2a")
                .join("aac")
                .join(format!("{id}.m4a")),
            tmp_dir: tmp_dir.clone(),
            id,
            // Only our own earlier attempt, or an explicit regenerate, may be replaced.
            overwrite: !first_attempt || was_completed_before,
        };
        let token = core.lock().token.clone();
        let result = if plan.text.is_empty() {
            Err(PipelineError::Tts(n2a_tts::TtsError::TextEmpty))
        } else {
            renderer.render(&req, &token)
        };

        let it = &mut items[idx];
        it.finished_at = Some(now_unix());
        match result {
            Ok(audio) => {
                streak.clear();
                it.status = item_next(it.status, ItemCmd::Succeed).unwrap_or(ItemStatus::Completed);
                it.last_error = None;
                it.mp3_path = Some(req.mp3.clone());
                it.aac_path = Some(req.m4a.clone());
                it.mp3_size = Some(audio.mp3_size);
                it.aac_size = Some(audio.aac_size);
                it.duration_ms = Some(audio.duration_ms);
                it.char_count = Some(plan.text.char_count as u64);
                it.text_hash = Some(text_hash(&plan.text, &profile_hash));
                done_chars += plan.text.char_count as u64;
                session_chars += plan.text.char_count as u64;
                session_items += 1;
                if let Err(e) = core.store.update_item(it) {
                    return JobEnd::Stopped(e.to_string());
                }
                core.sink.emit(JobEvent::ItemChanged {
                    job_id: job.id,
                    section_id,
                });
            }
            Err(e) if e.is_cancelled() => {
                it.status = item_next(it.status, ItemCmd::Abort).unwrap_or(ItemStatus::Pending);
                let _ = core.store.update_item(it);
                core.sink.emit(JobEvent::ItemChanged {
                    job_id: job.id,
                    section_id,
                });
                return match pending_interrupt(core) {
                    Some(Interrupt::Cancel) => JobEnd::Cancelled,
                    _ => JobEnd::Paused,
                };
            }
            Err(e) if e.is_fatal() => {
                it.status = item_next(it.status, ItemCmd::Abort).unwrap_or(ItemStatus::Pending);
                let _ = core.store.update_item(it);
                core.sink.emit(JobEvent::ItemChanged {
                    job_id: job.id,
                    section_id,
                });
                return JobEnd::Stopped(fatal_message(&e));
            }
            Err(e) => {
                let record = ItemError::from_pipeline(&e);
                it.status = item_next(it.status, ItemCmd::Fail).unwrap_or(ItemStatus::Failed);
                it.last_error = Some(record.encode());
                if let Err(se) = core.store.update_item(it) {
                    return JobEnd::Stopped(se.to_string());
                }
                core.sink.emit(JobEvent::ItemChanged {
                    job_id: job.id,
                    section_id,
                });
                streak.push(e.signature());
                if streak.len() >= ESCALATION_THRESHOLD
                    && streak
                        .iter()
                        .rev()
                        .take(ESCALATION_THRESHOLD)
                        .all(|s| *s == streak[streak.len() - 1])
                {
                    return JobEnd::Stopped(format!(
                        "{ESCALATION_THRESHOLD} chapters in a row failed the same way, so the conversion was paused. {}",
                        record.message
                    ));
                }
            }
        }
    }
    let failures = items.iter().any(|i| i.status == ItemStatus::Failed);
    JobEnd::Finished { failures }
}

fn fatal_message(e: &PipelineError) -> String {
    match e {
        PipelineError::Audio(AudioError::Io { .. }) => {
            format!("{e} Free some space or fix the folder, then resume.")
        }
        _ => e.to_string(),
    }
}

fn percent(done: u64, total: u64) -> f32 {
    (done as f64 * 100.0 / total.max(1) as f64).min(100.0) as f32
}

/// Seconds left from this session's characters per second, once there are at least 2 chapters
/// or 3 minutes of data (architecture §8.5).
pub fn eta(
    session_chars: u64,
    session_items: usize,
    elapsed: Duration,
    remaining_chars: u64,
) -> Option<u64> {
    if session_chars == 0 || (session_items < 2 && elapsed < Duration::from_secs(180)) {
        return None;
    }
    let rate = session_chars as f64 / elapsed.as_secs_f64().max(0.001);
    Some((remaining_chars as f64 / rate).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eta_needs_enough_data() {
        assert_eq!(eta(0, 0, Duration::from_secs(500), 1000), None);
        assert_eq!(eta(1000, 1, Duration::from_secs(60), 1000), None);
        assert_eq!(eta(1000, 2, Duration::from_secs(10), 3000), Some(30));
        assert_eq!(eta(1000, 1, Duration::from_secs(200), 1000), Some(200));
    }

    #[test]
    fn percent_is_by_characters() {
        assert_eq!(percent(25, 100), 25.0);
        assert_eq!(percent(200, 100), 100.0);
        assert_eq!(percent(0, 0), 0.0);
    }

    #[test]
    fn item_errors_round_trip() {
        let e = ItemError {
            code: "PIPER_CRASHED".into(),
            message: "m".into(),
            detail: "d\n".into(),
        };
        assert_eq!(ItemError::decode(&e.encode()), Some(e));
        assert_eq!(ItemError::decode("plain text"), None);
    }
}
