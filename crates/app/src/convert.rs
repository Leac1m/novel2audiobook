//! Wiring the job engine to the app: the real `Env` (Piper, FFmpeg, EPUB texts) and the
//! helpers that build a conversion from a library book.

use std::path::PathBuf;
use std::sync::Arc;

use n2a_audio::AudioError;
use n2a_core::naming::book_folder_name;
use n2a_core::{BookId, ChapterMap, SectionId, TextItem};
use n2a_epub::{BookContent, PrepareOptions, prepare_text};
use n2a_jobs::env::{BookError, Env, OpenBook, PipelineRenderer, Renderer, SectionPlan};
use n2a_jobs::pipeline::PipelineError;
use n2a_jobs::{Engine, JobProfile, JobSink};
use n2a_store::{Book, Store, setting_keys};
use n2a_tts::TtsError;

use crate::library::Library;
use crate::speech::{Speech, SpeechError};

fn to_pipeline(e: SpeechError) -> PipelineError {
    match e {
        SpeechError::Tts(e) => PipelineError::Tts(e),
        SpeechError::Audio(e) => PipelineError::Audio(e),
        SpeechError::Pipeline(p) => p,
        SpeechError::NotFound(m) => PipelineError::Tts(TtsError::VoiceMissing(PathBuf::from(m))),
        SpeechError::NoAsset(_) | SpeechError::Store(_) => {
            PipelineError::Audio(AudioError::FfmpegMissing)
        }
    }
}

/// The real environment of the job engine.
pub struct AppEnv {
    store: Arc<Store>,
    /// Speak each chapter's title before its text.
    pub announce_title: bool,
}

impl AppEnv {
    pub fn new(store: Arc<Store>) -> Self {
        Self {
            store,
            announce_title: true,
        }
    }
}

struct AppBook {
    book: Book,
    content: BookContent,
    map: ChapterMap,
    announce_title: bool,
}

impl OpenBook for AppBook {
    fn title(&self) -> String {
        self.book.title.clone()
    }

    fn authors(&self) -> String {
        self.book.authors.join(", ")
    }

    fn section(&self, id: SectionId) -> Result<SectionPlan, BookError> {
        let s = self.map.section(id).ok_or_else(|| {
            BookError::new(
                "A chapter of this book no longer exists. Review the chapters and start again.",
            )
        })?;
        let text = prepare_text(
            &self.content,
            s.range,
            s.title(),
            PrepareOptions {
                announce_title: self.announce_title,
            },
        );
        Ok(SectionPlan {
            title: s.title().to_string(),
            text,
        })
    }
}

impl Env for AppEnv {
    fn renderer(&self) -> Result<Arc<dyn Renderer>, PipelineError> {
        let speech = Speech::new(&self.store);
        let engine = speech.engine().map_err(to_pipeline)?;
        let (ffmpeg, _) = speech.ffmpeg().map_err(to_pipeline)?;
        Ok(Arc::new(PipelineRenderer {
            engine: Arc::new(engine),
            ffmpeg,
        }))
    }

    fn open_book(&self, book: BookId) -> Result<Box<dyn OpenBook>, BookError> {
        let o = Library::from_shared(self.store.clone())
            .open_book(book)
            .map_err(|e| BookError::new(format!("The book could not be opened: {e}")))?;
        Ok(Box::new(AppBook {
            book: o.book,
            content: o.content,
            map: o.map,
            announce_title: self.announce_title,
        }))
    }
}

/// Start the engine on this store (recovery runs first).
pub fn start_engine(store: Arc<Store>, sink: Arc<dyn JobSink>) -> Engine {
    Engine::start(store.clone(), Arc::new(AppEnv::new(store)), sink)
}

/// Where a book's audio goes: its own folder, or `<default root>/<book title>`.
pub fn output_dir_for(
    store: &Store,
    book: &Book,
    root_override: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(r) = root_override {
        return Some(r.join(book_folder_name(&book.title)));
    }
    if let Some(r) = &book.output_root {
        return Some(r.join(book_folder_name(&book.title)));
    }
    let root: Option<String> = store.get_setting(setting_keys::OUTPUT_ROOT).ok().flatten();
    root.map(|r| PathBuf::from(r).join(book_folder_name(&book.title)))
}

/// The voice and speech settings to snapshot for a new conversion.
pub fn profile_for(store: &Store, voice_key: Option<&str>) -> Result<JobProfile, SpeechError> {
    let sp = Speech::new(store);
    let key = match voice_key {
        Some(k) => k.to_string(),
        None => sp
            .last_voice()?
            .or_else(|| {
                sp.installed_voices()
                    .ok()
                    .and_then(|v| v.into_iter().find(|v| v.compat.is_ok()).map(|v| v.key))
            })
            .ok_or_else(|| {
                SpeechError::NotFound("No voice is installed. Install one first.".into())
            })?,
    };
    let voice = sp.find_voice(&key)?;
    if let Err(why) = &voice.compat {
        return Err(TtsError::VoiceIncompatible(why.clone()).into());
    }
    sp.set_last_voice(&key)?;
    Ok(JobProfile {
        voice: voice.voice_ref(),
        speech: sp.speech_settings()?,
    })
}

/// Number of characters in a section's prepared text (for estimates before a job exists).
pub fn section_chars(
    content: &BookContent,
    map: &ChapterMap,
    id: SectionId,
    announce_title: bool,
) -> usize {
    map.section(id)
        .map(|s| {
            prepare_text(
                content,
                s.range,
                s.title(),
                PrepareOptions { announce_title },
            )
            .items
            .iter()
            .map(|i| match i {
                TextItem::Title(t) | TextItem::Paragraph(t) => t.chars().count(),
                TextItem::SceneBreak => 0,
            })
            .sum()
        })
        .unwrap_or(0)
}

/// The hash a chapter would get if it were converted now with a job's profile, or `None`
/// when the section no longer exists. Compared with the stored hash to flag stale audio.
pub fn current_text_hash(
    o: &crate::library::OpenedBook,
    id: SectionId,
    profile_hash: &str,
) -> Option<String> {
    let s = o.map.section(id)?;
    let t = prepare_text(
        &o.content,
        s.range,
        s.title(),
        PrepareOptions {
            announce_title: true,
        },
    );
    Some(n2a_core::text_hash(&t, profile_hash))
}
