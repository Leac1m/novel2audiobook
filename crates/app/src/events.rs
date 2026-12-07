//! Events the backend pushes to whoever is listening. The desktop app forwards them to the
//! webview; the CLI prints them.

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AppEvent {
    /// A book was added, removed or changed.
    LibraryChanged,
    /// A book's chapter map or selection changed.
    ChaptersChanged {
        book_id: String,
    },
    /// A download or other long task moved; `percent` is unknown when the size is.
    TaskProgress {
        task: String,
        percent: Option<f32>,
    },
    /// A job or item changed state; refetch the lists.
    JobsChanged,
    JobProgress {
        job_id: String,
        book_id: String,
        item_index: u32,
        total: u32,
        current_title: String,
        percent: f32,
        eta_seconds: Option<u32>,
    },
    /// The whole queue stopped (or started again); `reason` is plain text.
    QueuePaused {
        reason: String,
    },
    QueueResumed,
}

impl AppEvent {
    /// The webview event name, for example `library://changed`.
    pub fn channel(&self) -> &'static str {
        match self {
            AppEvent::LibraryChanged => "library://changed",
            AppEvent::ChaptersChanged { .. } => "chapters://changed",
            AppEvent::TaskProgress { .. } => "task://progress",
            AppEvent::JobsChanged => "jobs://changed",
            AppEvent::JobProgress { .. } => "jobs://progress",
            AppEvent::QueuePaused { .. } | AppEvent::QueueResumed => "jobs://queue",
        }
    }
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: AppEvent);
}

/// Drops every event.
pub struct NullSink;

impl EventSink for NullSink {
    fn emit(&self, _event: AppEvent) {}
}

/// Prints events as JSON lines on stdout (used by the CLI).
pub struct StdoutSink;

impl EventSink for StdoutSink {
    fn emit(&self, event: AppEvent) {
        if let Ok(line) = serde_json::to_string(&event) {
            println!("{line}");
        }
    }
}

/// Collects events, for tests.
#[derive(Default)]
pub struct RecordingSink(pub std::sync::Mutex<Vec<AppEvent>>);

impl EventSink for RecordingSink {
    fn emit(&self, event: AppEvent) {
        if let Ok(mut v) = self.0.lock() {
            v.push(event);
        }
    }
}
