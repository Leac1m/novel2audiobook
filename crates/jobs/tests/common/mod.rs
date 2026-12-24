//! Shared fakes and helpers for the engine tests.
#![allow(clippy::expect_used, dead_code, unused_imports)]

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
pub struct World {
    pub store: Mutex<Option<Arc<Store>>>,
    pub texts: Mutex<HashMap<SectionId, String>>,
    pub requested: Mutex<Vec<SectionId>>,
    pub renders: Mutex<Vec<(String, bool)>>,
    pub fail_once: Mutex<Vec<String>>,
    pub broken_books: Mutex<Vec<BookId>>,
    pub events: Mutex<Vec<JobEvent>>,
}

impl World {
    pub fn render_count(&self, text: &str) -> usize {
        self.renders
            .lock()
            .expect("lock")
            .iter()
            .filter(|(t, _)| t == text)
            .count()
    }
}

pub struct Fake(Arc<World>);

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

pub struct Book(Arc<World>);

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

pub struct FakeEnv(Arc<World>);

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

pub struct Sink(Arc<World>);

impl JobSink for Sink {
    fn emit(&self, e: JobEvent) {
        self.0.events.lock().expect("lock").push(e);
    }
}

pub struct Rig {
    pub _dir: tempfile::TempDir,
    pub out: PathBuf,
    pub world: Arc<World>,
    pub engine: Engine,
}

pub fn rig() -> Rig {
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
pub fn map(
    world: &World,
    texts: &[&str],
    selected: &[bool],
) -> (ChapterMap, Vec<SectionId>, BookId) {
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

pub fn enqueue(r: &Rig, map: &ChapterMap) -> Job {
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

pub fn wait(what: &str, cond: impl FnMut() -> bool) {
    wait_up_to(Duration::from_secs(15), what, cond);
}

pub fn wait_up_to(limit: Duration, what: &str, mut cond: impl FnMut() -> bool) {
    let t = Instant::now();
    while !cond() {
        assert!(t.elapsed() < limit, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub fn status(r: &Rig, j: &Job) -> JobStatus {
    r.engine
        .jobs()
        .expect("jobs")
        .into_iter()
        .find(|x| x.id == j.id)
        .expect("job")
        .status
}

pub fn item_statuses(r: &Rig, j: &Job) -> Vec<ItemStatus> {
    r.engine
        .items(j.id)
        .expect("items")
        .iter()
        .map(|i| i.status)
        .collect()
}

impl Rig {
    /// Like `rig()`, but lets the test prepare the database (and files) before the engine
    /// starts, which is how a crash is simulated: the engine never saw the previous run.
    pub fn with_setup(setup: impl FnOnce(&Arc<Store>, &Arc<World>, &std::path::Path)) -> Rig {
        let dir = tempfile::tempdir().expect("dir");
        let store = Arc::new(Store::open(AppDirs::at(dir.path().join("data"))).expect("store"));
        let world = Arc::new(World::default());
        *world.store.lock().expect("lock") = Some(store.clone());
        let out = dir.path().join("out");
        setup(&store, &world, &out);
        let engine = Engine::start(
            store,
            Arc::new(FakeEnv(world.clone())),
            Arc::new(Sink(world.clone())),
        );
        Rig {
            out,
            _dir: dir,
            world,
            engine,
        }
    }
}
