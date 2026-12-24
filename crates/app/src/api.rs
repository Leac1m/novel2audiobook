//! Speech setup, voices and conversion jobs as service methods (what the desktop UI calls).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use n2a_core::{ErrorCode, ItemStatus, JobStatus, SectionId};
use n2a_fetch::{CancelToken, Progress};
use n2a_jobs::env::{JobEvent, JobSink};
use n2a_jobs::{EnqueueRequest, ItemError, JobError};
use n2a_tts::catalog::Query;
use n2a_tts::engine::{ControlKey, SpeechSettings, TtsEngine};
use n2a_tts::managed::RuntimeStatus;

use crate::api_dto::*;
use crate::convert::{output_dir_for, profile_for};
use crate::dto::AppErrorDto;
use crate::events::{AppEvent, EventSink};
use crate::service::AppService;
use crate::speech::{PiperMode, PresetName, Speech, SpeechError};

type Res<T> = Result<T, AppErrorDto>;

fn speech_err(e: SpeechError) -> AppErrorDto {
    AppErrorDto::new(e.code(), e.to_string(), Some(format!("{e:?}")))
}

fn job_err(e: JobError) -> AppErrorDto {
    AppErrorDto::new(e.code(), e.to_string(), Some(format!("{e:?}")))
}

fn parse_job(s: &str) -> Res<n2a_core::JobId> {
    n2a_core::JobId::parse(s).ok_or_else(|| {
        AppErrorDto::new(
            ErrorCode::JobNotFound,
            "That conversion no longer exists.",
            Some(format!("bad job id {s:?}")),
        )
    })
}

fn store_err(e: n2a_store::StoreError) -> AppErrorDto {
    AppErrorDto::new(ErrorCode::DatabaseError, e.to_string(), None)
}

/// Turns engine events into app events.
pub struct JobEvents(pub Arc<dyn EventSink>);

impl JobSink for JobEvents {
    fn emit(&self, e: JobEvent) {
        self.0.emit(match e {
            JobEvent::JobChanged { .. } | JobEvent::ItemChanged { .. } => AppEvent::JobsChanged,
            JobEvent::Progress(p) => AppEvent::JobProgress {
                job_id: p.job_id.to_string(),
                book_id: p.book_id.to_string(),
                item_index: p.item_index as u32,
                total: p.total as u32,
                current_title: p.current_title,
                percent: p.percent,
                eta_seconds: p.eta_seconds.map(|s| s.min(u64::from(u32::MAX)) as u32),
            },
            JobEvent::QueuePaused { reason } => AppEvent::QueuePaused { reason },
            JobEvent::QueueResumed => AppEvent::QueueResumed,
        });
    }
}

/// Cancel tokens of running long tasks, by name.
#[derive(Default)]
pub struct Tasks(Mutex<Vec<(String, CancelToken)>>);

impl Tasks {
    pub(crate) fn start(&self, name: &str) -> CancelToken {
        let t = CancelToken::new();
        if let Ok(mut v) = self.0.lock() {
            v.retain(|(n, _)| n != name);
            v.push((name.to_string(), t.clone()));
        }
        t
    }

    pub(crate) fn finish(&self, name: &str) {
        if let Ok(mut v) = self.0.lock() {
            v.retain(|(n, _)| n != name);
        }
    }

    pub fn cancel(&self, name: &str) {
        if let Ok(v) = self.0.lock() {
            for (n, t) in v.iter() {
                if n == name {
                    t.cancel();
                }
            }
        }
    }
}

fn dto_settings(s: &SpeechSettings) -> SpeechSettingsDto {
    SpeechSettingsDto {
        speed: s.speed,
        sentence_pause: s.sentence_pause,
        scene_break_pause: s.scene_break_pause,
        title_pause: s.title_pause,
        speaker: s.speaker,
        volume_db: s.volume_db,
    }
}

fn control_dto(c: &n2a_tts::engine::ControlSpec) -> ControlDto {
    ControlDto {
        key: match c.key {
            ControlKey::Speed => "speed",
            ControlKey::Volume => "volume",
            ControlKey::SentencePause => "sentence_pause",
            ControlKey::Speaker => "speaker",
        }
        .into(),
        min: c.min,
        max: c.max,
        step: c.step,
        default: c.default,
        unit: c.unit.into(),
    }
}

impl AppService {
    fn speech(&self) -> Speech<'_> {
        Speech::new(self.library().store())
    }

    pub(crate) fn progress_cb<'a>(&'a self, task: &'a str) -> impl FnMut(Progress) + 'a {
        let mut last = -1.0f32;
        move |p: Progress| {
            let pct = p
                .total
                .filter(|t| *t > 0)
                .map(|t| p.downloaded as f32 * 100.0 / t as f32);
            if pct.is_none_or(|v| (v - last).abs() >= 1.0 || v >= 100.0) {
                last = pct.unwrap_or(-1.0);
                self.emit_event(AppEvent::TaskProgress {
                    task: task.into(),
                    percent: pct,
                });
            }
        }
    }

    pub fn emit_event(&self, e: AppEvent) {
        self.event_sink().emit(e);
    }

    fn prepared_section_text(
        &self,
        book_id: &str,
        section_id: &str,
    ) -> Res<(n2a_core::PreparedText, String)> {
        let id = crate::dto::parse_book(book_id)?;
        let sid = crate::dto::parse_section(section_id)?;
        let o = self
            .library()
            .open_book(id)
            .map_err(|e| AppErrorDto::from(e).with_book(id))?;
        let sec = o.map.section(sid).ok_or_else(|| {
            AppErrorDto::new(
                ErrorCode::SectionNotFound,
                "That section no longer exists.",
                None,
            )
        })?;
        let t = n2a_epub::prepare_text(
            &o.content,
            sec.range,
            sec.title(),
            n2a_epub::PrepareOptions {
                announce_title: true,
            },
        );
        Ok((t, sec.title().to_string()))
    }

    // ---- Setup ----

    pub fn speech_setup(&self) -> Res<SetupDto> {
        let sp = self.speech();
        let mode = sp.piper_mode().map_err(speech_err)?;
        let managed = match sp.managed_status().map_err(speech_err)? {
            RuntimeStatus::NotInstalled => ManagedRuntimeDto {
                state: "not_installed".into(),
                version: None,
                detail: None,
            },
            RuntimeStatus::Installed { version, .. } => ManagedRuntimeDto {
                state: "installed".into(),
                version: Some(version),
                detail: None,
            },
            RuntimeStatus::Broken { version, reason } => ManagedRuntimeDto {
                state: "broken".into(),
                version: Some(version),
                detail: Some(reason),
            },
        };
        let h = sp.runtime_health();
        let ffmpeg = match sp.ffmpeg() {
            Ok((ff, origin)) => FfmpegDto {
                ok: true,
                origin: Some(format!("{origin:?}").to_lowercase()),
                path: Some(ff.ffmpeg.display().to_string()),
                message: None,
                custom: sp
                    .ffmpeg_custom()
                    .ok()
                    .flatten()
                    .map(|p| p.display().to_string()),
            },
            Err(e) => FfmpegDto {
                ok: false,
                origin: None,
                path: None,
                message: Some(e.to_string()),
                custom: sp
                    .ffmpeg_custom()
                    .ok()
                    .flatten()
                    .map(|p| p.display().to_string()),
            },
        };
        Ok(SetupDto {
            piper_mode: if matches!(mode, PiperMode::Managed) {
                "managed"
            } else {
                "custom"
            }
            .into(),
            custom_exe: match &mode {
                PiperMode::Custom { exe } => Some(exe.display().to_string()),
                PiperMode::Managed => None,
            },
            managed,
            health: HealthDto {
                ok: h.ok,
                code: h.code.into(),
                message: h.message,
            },
            ffmpeg,
            voice_dirs: sp
                .custom_voice_dirs()
                .map_err(speech_err)?
                .iter()
                .map(|p| p.display().to_string())
                .collect(),
            last_voice: sp.last_voice().map_err(speech_err)?,
            preset: match sp.audio_preset().map_err(speech_err)? {
                PresetName::Standard => "standard",
                PresetName::High => "high",
                PresetName::Custom => "custom",
            }
            .into(),
            custom_mp3_kbps: sp.custom_kbps().map_err(speech_err)?.0,
            custom_aac_kbps: sp.custom_kbps().map_err(speech_err)?.1,
            settings: dto_settings(&sp.speech_settings().map_err(speech_err)?),
            installed_voice_count: sp.installed_voices().map_err(speech_err)?.len() as u32,
            output_root: self
                .store_ref()
                .get_setting::<String>(n2a_store::setting_keys::OUTPUT_ROOT)
                .map_err(store_err)?,
        })
    }

    /// `None` selects the managed runtime. A custom executable is validated first.
    pub fn set_piper_exe(&self, exe: Option<String>) -> Res<SetupDto> {
        let sp = self.speech();
        match exe {
            None => sp.set_piper_mode(&PiperMode::Managed).map_err(speech_err)?,
            Some(p) => {
                let p = PathBuf::from(p);
                n2a_tts::managed::validate_custom(&p).map_err(|e| speech_err(e.into()))?;
                sp.set_piper_mode(&PiperMode::Custom { exe: p })
                    .map_err(speech_err)?;
            }
        }
        self.speech_setup()
    }

    pub fn install_runtime(&self) -> Res<SetupDto> {
        let token = self.tasks().start("runtime");
        let r = self
            .speech()
            .install_runtime(&token, &mut self.progress_cb("runtime"));
        self.tasks().finish("runtime");
        r.map_err(speech_err)?;
        self.speech()
            .set_piper_mode(&PiperMode::Managed)
            .map_err(speech_err)?;
        self.speech_setup()
    }

    pub fn uninstall_runtime(&self) -> Res<SetupDto> {
        self.speech().uninstall_runtime().map_err(speech_err)?;
        self.speech_setup()
    }

    pub fn set_ffmpeg_path(&self, path: Option<String>) -> Res<SetupDto> {
        let p = path.map(PathBuf::from);
        self.speech()
            .set_ffmpeg_custom(p.as_deref())
            .map_err(speech_err)?;
        self.speech_setup()
    }

    pub fn install_ffmpeg(&self) -> Res<SetupDto> {
        let token = self.tasks().start("ffmpeg");
        let r = self
            .speech()
            .install_ffmpeg(&token, &mut self.progress_cb("ffmpeg"));
        self.tasks().finish("ffmpeg");
        r.map_err(speech_err)?;
        self.speech_setup()
    }

    pub fn cancel_task(&self, name: &str) {
        self.tasks().cancel(name);
    }

    pub fn set_voice_dirs(&self, dirs: Vec<String>) -> Res<SetupDto> {
        let v: Vec<PathBuf> = dirs.into_iter().map(PathBuf::from).collect();
        self.speech()
            .set_custom_voice_dirs(&v)
            .map_err(speech_err)?;
        self.speech_setup()
    }

    pub fn set_speech_settings(&self, s: SpeechSettingsDto) -> Res<SetupDto> {
        self.speech()
            .set_speech_settings(&SpeechSettings {
                speed: s.speed,
                sentence_pause: s.sentence_pause,
                scene_break_pause: s.scene_break_pause,
                title_pause: s.title_pause,
                speaker: s.speaker,
                volume_db: s.volume_db,
            })
            .map_err(speech_err)?;
        self.speech_setup()
    }

    pub fn set_audio_preset(&self, preset: &str, mp3_kbps: u32, aac_kbps: u32) -> Res<SetupDto> {
        let p = match preset {
            "high" => PresetName::High,
            "custom" => PresetName::Custom,
            _ => PresetName::Standard,
        };
        let sp = self.speech();
        if p == PresetName::Custom {
            sp.set_custom_kbps(mp3_kbps, aac_kbps).map_err(speech_err)?;
        }
        sp.set_audio_preset(p).map_err(speech_err)?;
        self.speech_setup()
    }

    /// Pause the queue once the running book is finished (or the next one, if idle).
    pub fn set_stop_after_current(&self, on: bool) {
        self.engine().set_stop_after_current(on);
    }

    /// Move a waiting or running job to a new place in the queue.
    pub fn move_job(&self, id: &str, new_index: u32) -> Res<()> {
        self.engine()
            .reorder(parse_job(id)?, new_index as usize)
            .map_err(job_err)
    }

    // ---- Voices ----

    pub fn refresh_catalog(&self) -> Res<()> {
        self.speech()
            .refresh_catalog()
            .map(|_| ())
            .map_err(speech_err)
    }

    pub fn search_catalog(&self, q: VoiceQueryDto) -> Res<Vec<CatalogVoiceDto>> {
        let sp = self.speech();
        let installed: Vec<String> = sp
            .installed_voices()
            .map_err(speech_err)?
            .into_iter()
            .map(|v| v.key)
            .collect();
        let query = Query {
            text: q.text,
            family: q.family,
            quality: q.quality,
            multi_speaker: None,
        };
        Ok(sp
            .search_catalog(&query)
            .into_iter()
            .map(|v| {
                let dir = v
                    .files
                    .keys()
                    .find(|p| p.ends_with(".onnx"))
                    .and_then(|p| p.rsplit_once('/').map(|(d, _)| d.to_string()))
                    .unwrap_or_default();
                CatalogVoiceDto {
                    installed: installed.contains(&v.key),
                    card_url: format!(
                        "https://huggingface.co/rhasspy/piper-voices/tree/main/{dir}"
                    ),
                    key: v.key.clone(),
                    name: v.name.clone(),
                    language: v.language.name_english.clone(),
                    family: v.language.family.clone(),
                    quality: v.quality.clone(),
                    num_speakers: v.num_speakers,
                    size_mb: v.download_size() as f32 / 1_048_576.0,
                }
            })
            .collect())
    }

    pub fn installed_voices(&self) -> Res<Vec<InstalledVoiceDto>> {
        let sp = self.speech();
        let engine = sp.engine().ok();
        Ok(sp
            .installed_voices()
            .map_err(speech_err)?
            .into_iter()
            .map(|v| {
                let (num_speakers, quality, sample_rate, problem) = match &v.compat {
                    Ok(m) => (m.num_speakers, m.quality.clone(), m.sample_rate, None),
                    Err(e) => (1, None, 0, Some(e.clone())),
                };
                let controls = match (&engine, &problem) {
                    (Some(e), None) => e
                        .capabilities(&v.voice_ref())
                        .controls
                        .iter()
                        .map(control_dto)
                        .collect(),
                    _ => vec![],
                };
                InstalledVoiceDto {
                    key: v.key,
                    managed: v.managed,
                    num_speakers,
                    quality,
                    sample_rate,
                    problem,
                    controls,
                }
            })
            .collect())
    }

    pub fn install_voice(&self, key: &str) -> Res<Vec<InstalledVoiceDto>> {
        let task = format!("voice:{key}");
        let token = self.tasks().start(&task);
        let r = self
            .speech()
            .install_voice(key, &token, &mut self.progress_cb(&task));
        self.tasks().finish(&task);
        r.map_err(speech_err)?;
        self.installed_voices()
    }

    pub fn remove_voice(&self, key: &str) -> Res<Vec<InstalledVoiceDto>> {
        self.speech().remove_voice(key).map_err(speech_err)?;
        self.installed_voices()
    }

    /// Remember this voice as the one to use (it must be installed and usable).
    pub fn use_voice(&self, key: &str) -> Res<SetupDto> {
        let sp = self.speech();
        let v = sp.find_voice(key).map_err(speech_err)?;
        if let Err(why) = &v.compat {
            return Err(speech_err(
                n2a_tts::TtsError::VoiceIncompatible(why.clone()).into(),
            ));
        }
        sp.set_last_voice(key).map_err(speech_err)?;
        self.speech_setup()
    }

    /// A short sentence in this voice; returns the MP3's path.
    pub fn voice_sample(&self, key: &str) -> Res<String> {
        let task = format!("sample:{key}");
        let token = self.tasks().start(&task);
        let r = self.speech().voice_sample(key, &token);
        self.tasks().finish(&task);
        Ok(r.map_err(speech_err)?.display().to_string())
    }

    /// The first `max_chars` characters of a section, spoken with the chosen voice.
    pub fn test_section(
        &self,
        book_id: &str,
        section_id: &str,
        voice_key: &str,
        max_chars: u32,
    ) -> Res<String> {
        let prepared = self.prepared_section_text(book_id, section_id)?;
        let task = format!("test:{section_id}");
        let token = self.tasks().start(&task);
        let r = self.speech().generate_test(
            &format!("test-{section_id}"),
            voice_key,
            &prepared.0,
            &prepared.1,
            max_chars as usize,
            &token,
        );
        self.tasks().finish(&task);
        Ok(r.map_err(speech_err)?.display().to_string())
    }

    // ---- Jobs ----

    fn job_dto(&self, j: &n2a_store::Job) -> Res<JobDto> {
        let items = self.store_ref().list_items(j.id).map_err(store_err)?;
        let title = self
            .store_ref()
            .get_book(j.book_id)
            .ok()
            .flatten()
            .map(|b| b.title)
            .unwrap_or_default();
        Ok(JobDto {
            id: j.id.to_string(),
            book_id: j.book_id.to_string(),
            book_title: title,
            status: j.status.as_str().into(),
            block_reason: j.block_reason.clone(),
            interrupted: j.interrupted,
            total: items.len() as u32,
            done: items
                .iter()
                .filter(|i| i.status == ItemStatus::Completed)
                .count() as u32,
            failed: items
                .iter()
                .filter(|i| i.status == ItemStatus::Failed)
                .count() as u32,
            output_dir: j.output_dir.display().to_string(),
            voice: j
                .tts_profile
                .pointer("/voice/key")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .into(),
            preset: j.audio_preset.clone(),
            queue_pos: j.queue_pos as i32,
        })
    }

    pub fn queue(&self) -> Res<QueueDto> {
        let jobs = self.engine().jobs().map_err(job_err)?;
        Ok(QueueDto {
            jobs: jobs.iter().map(|j| self.job_dto(j)).collect::<Res<_>>()?,
            stop_after_current: self.engine().stop_after_current(),
            paused_reason: self.engine().queue_paused(),
        })
    }

    /// Queue the included chapters of a book with the chosen (or last used) voice.
    pub fn enqueue_book(&self, book_id: &str, voice_key: Option<String>) -> Res<JobDto> {
        let id = crate::dto::parse_book(book_id)?;
        let o = self
            .library()
            .open_book(id)
            .map_err(|e| AppErrorDto::from(e).with_book(id))?;
        let store = self.library().store();
        let dir = output_dir_for(store, &o.book, None).ok_or_else(|| {
            AppErrorDto::new(
                ErrorCode::OutputNotWritable,
                "Choose an output folder first, in Settings.",
                None,
            )
            .with_book(id)
        })?;
        let profile = profile_for(store, voice_key.as_deref()).map_err(speech_err)?;
        let preset = self.speech().preset_name().map_err(speech_err)?;
        let job = self
            .engine()
            .enqueue(EnqueueRequest {
                book_id: id,
                map: &o.map,
                profile,
                preset,
                output_dir: dir,
            })
            .map_err(|e| job_err(e).with_book(id))?;
        self.job_dto(&job)
    }

    pub fn job_items(&self, job_id: &str) -> Res<Vec<JobItemDto>> {
        let jid = parse_job(job_id)?;
        let job = self
            .store_ref()
            .get_job(jid)
            .map_err(store_err)?
            .ok_or_else(|| {
                AppErrorDto::new(
                    ErrorCode::JobNotFound,
                    "That conversion no longer exists.",
                    None,
                )
            })?;
        let map = self.library().open_book(job.book_id).ok().map(|o| o.map);
        let items = self.store_ref().list_items(jid).map_err(store_err)?;
        Ok(items
            .into_iter()
            .map(|i| {
                let title = map
                    .as_ref()
                    .and_then(|m| m.section(i.section_id))
                    .map(|s| s.title().to_string())
                    .unwrap_or_else(|| i.file_name.clone().unwrap_or_default());
                let err = i.last_error.as_deref().and_then(ItemError::decode);
                JobItemDto {
                    section_id: i.section_id.to_string(),
                    title,
                    ord: i.ord,
                    status: i.status.as_str().into(),
                    attempts: i.attempts,
                    error_code: err.as_ref().map(|e| e.code.clone()),
                    error_message: err.map(|e| e.message),
                    file_name: i.file_name,
                    duration_seconds: i.duration_ms.map(|d| (d / 1000) as u32),
                }
            })
            .collect())
    }

    pub fn pause_job(&self, id: &str) -> Res<()> {
        self.engine().pause(parse_job(id)?).map_err(job_err)
    }

    pub fn resume_job(&self, id: &str) -> Res<()> {
        self.engine().resume(parse_job(id)?).map_err(job_err)
    }

    pub fn cancel_job(&self, id: &str) -> Res<()> {
        self.engine().cancel(parse_job(id)?).map_err(job_err)
    }

    pub fn resume_queue(&self) {
        self.engine().resume_queue();
    }

    /// Retry failed chapters (all of them when `sections` is empty).
    pub fn retry_job(&self, id: &str, sections: Vec<String>) -> Res<u32> {
        let ids: Vec<SectionId> = sections
            .iter()
            .map(|s| crate::dto::parse_section(s))
            .collect::<Res<_>>()?;
        let only = if ids.is_empty() {
            None
        } else {
            Some(ids.as_slice())
        };
        self.engine()
            .retry(parse_job(id)?, only)
            .map(|n| n as u32)
            .map_err(job_err)
    }

    pub fn regenerate(&self, id: &str, sections: Vec<String>) -> Res<u32> {
        let ids: Vec<SectionId> = sections
            .iter()
            .map(|s| crate::dto::parse_section(s))
            .collect::<Res<_>>()?;
        self.engine()
            .regenerate(parse_job(id)?, &ids)
            .map(|n| n as u32)
            .map_err(job_err)
    }

    pub fn is_converting(&self) -> bool {
        self.engine()
            .jobs()
            .map(|j| j.iter().any(|j| j.status == JobStatus::Running))
            .unwrap_or(false)
    }

    // ---- Output ----

    /// The finished chapter files of a book, from its most recent conversion that made any.
    pub fn book_output(&self, book_id: &str) -> Res<BookOutputDto> {
        let id = crate::dto::parse_book(book_id)?;
        let mut jobs = self.store_ref().jobs_for_book(id).map_err(store_err)?;
        jobs.sort_by_key(|j| std::cmp::Reverse(j.created_at));
        for job in jobs {
            let items = self.store_ref().list_items(job.id).map_err(store_err)?;
            if !items.iter().any(|i| i.status == ItemStatus::Completed) {
                continue;
            }
            let opened = self.library().open_book(id).ok();
            let map = opened.as_ref().map(|o| &o.map);
            let profile_hash =
                serde_json::from_value::<n2a_jobs::JobProfile>(job.tts_profile.clone())
                    .map(|p| p.hash())
                    .unwrap_or_default();
            let mut files: Vec<OutputFileDto> = items
                .into_iter()
                .filter(|i| i.status == ItemStatus::Completed)
                .filter_map(|i| {
                    let path = i.mp3_path?;
                    let title = map
                        .and_then(|m| m.section(i.section_id))
                        .map(|s| s.title().to_string())
                        .unwrap_or_default();
                    // ADR-020: flag, never regenerate on our own.
                    let stale = match (&opened, i.text_hash.as_deref()) {
                        (Some(o), Some(old)) => {
                            crate::convert::current_text_hash(o, i.section_id, &profile_hash)
                                .is_some_and(|now| now != old)
                        }
                        _ => false,
                    };
                    Some(OutputFileDto {
                        section_id: i.section_id.to_string(),
                        title,
                        file_name: i.file_name.unwrap_or_default(),
                        status: if !path.exists() {
                            "missing"
                        } else if stale {
                            "stale"
                        } else {
                            "completed"
                        }
                        .into(),
                        path: path.display().to_string(),
                        size_mb: i.mp3_size.unwrap_or(0) as f32 / 1_048_576.0,
                        duration_seconds: (i.duration_ms.unwrap_or(0) / 1000) as u32,
                    })
                })
                .collect();
            files.sort_by(|a, b| a.file_name.cmp(&b.file_name));
            return Ok(BookOutputDto {
                output_dir: Some(job.output_dir.display().to_string()),
                job_id: Some(job.id.to_string()),
                files,
                m4b: self.m4b_dto(id),
            });
        }
        Ok(BookOutputDto {
            output_dir: None,
            job_id: None,
            files: vec![],
            m4b: self.m4b_dto(id),
        })
    }

    fn m4b_dto(&self, book: n2a_core::BookId) -> M4bDto {
        let none = M4bDto {
            status: "not_built".into(),
            path: None,
            size_mb: 0.0,
            duration_seconds: 0,
            error: None,
        };
        let Ok(Some(b)) = self.store_ref().latest_build_for_book(book) else {
            return none;
        };
        let (size, secs) = match (&b.path, b.status) {
            (Some(p), n2a_core::BuildStatus::Completed) if p.is_file() => (
                std::fs::metadata(p).map_or(0, |m| m.len()),
                self.speech()
                    .ffmpeg()
                    .ok()
                    .and_then(|(ff, _)| n2a_audio::probe(&ff, p, &CancelToken::new()).ok())
                    .map_or(0, |i| i.duration_ms / 1000),
            ),
            _ => (0, 0),
        };
        let missing = matches!(b.status, n2a_core::BuildStatus::Completed) && size == 0;
        M4bDto {
            status: if missing {
                "not_built"
            } else {
                b.status.as_str()
            }
            .into(),
            path: b.path.as_ref().map(|p| p.display().to_string()),
            size_mb: size as f32 / 1_048_576.0,
            duration_seconds: secs as u32,
            error: b.error,
        }
    }

    /// Build or rebuild the M4B. The MP3s are never touched; a failure is recorded and retryable.
    pub fn build_m4b(&self, book_id: &str) -> Res<M4bDto> {
        let id = crate::dto::parse_book(book_id)?;
        let task = format!("m4b:{book_id}");
        let token = self.tasks().start(&task);
        let r = crate::m4b::build_book_m4b(self.library(), id, &token);
        self.tasks().finish(&task);
        self.emit_event(AppEvent::JobsChanged);
        r.map_err(|e| speech_err(e).with_book(id))?;
        Ok(self.m4b_dto(id))
    }

    // ---- Diagnostics ----

    pub fn diagnostics(&self) -> Res<DiagnosticsDto> {
        let store = self.library().store();
        let sp = self.speech();
        let mut d =
            n2a_store::Diagnostics::collect(store, env!("CARGO_PKG_VERSION")).map_err(store_err)?;
        d.extra.insert(
            "voices".into(),
            sp.installed_voices()
                .map(|v| v.len())
                .unwrap_or(0)
                .to_string(),
        );
        d.extra.insert("piper".into(), sp.runtime_health().message);
        d.extra.insert(
            "ffmpeg".into(),
            match sp.ffmpeg() {
                Ok((f, o)) => format!("{} ({o:?})", f.ffmpeg.display()),
                Err(e) => e.to_string(),
            },
        );
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        Ok(DiagnosticsDto {
            text: d.to_text(home.as_deref()),
            logs_dir: d.logs_dir.display().to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingSink;
    use n2a_store::{AppDirs, Store};
    use n2a_testkit::corpus;

    fn svc() -> (tempfile::TempDir, AppService) {
        let t = tempfile::tempdir().expect("dir");
        let s = AppService::new(
            Store::open(AppDirs::at(t.path().join("data"))).expect("store"),
            Arc::new(RecordingSink::default()),
        );
        (t, s)
    }

    #[test]
    fn a_fresh_profile_reports_what_is_missing_and_refuses_to_queue() {
        let (t, s) = svc();
        let setup = s.speech_setup().expect("setup");
        assert_eq!(setup.piper_mode, "managed");
        assert_eq!(setup.managed.state, "not_installed");
        assert!(!setup.health.ok);
        assert_eq!(setup.installed_voice_count, 0);
        assert!(s.installed_voices().expect("voices").is_empty());
        assert!(s.queue().expect("queue").jobs.is_empty());

        let epub = t.path().join("b.epub");
        let bytes = corpus::corpus()
            .into_iter()
            .find(|f| f.name == "epub3_basic")
            .expect("fixture")
            .bytes();
        std::fs::write(&epub, bytes).expect("write");
        let r = s.import_epub(&epub, false).expect("import");
        let e = s
            .enqueue_book(&r.book.id, None)
            .expect_err("no output folder");
        assert_eq!(e.code, "OUTPUT_NOT_WRITABLE");
        s.set_output_root(Some(t.path().join("out").to_str().expect("utf8")))
            .expect("root");
        let e = s.enqueue_book(&r.book.id, None).expect_err("no voice");
        assert_eq!(e.code, "VOICE_MISSING");
        assert!(s.queue().expect("queue").jobs.is_empty());
    }

    #[test]
    fn a_bad_custom_engine_is_refused_with_its_reason() {
        let (t, s) = svc();
        let not_piper = t.path().join("nope");
        std::fs::write(&not_piper, "x").expect("write");
        let e = s
            .set_piper_exe(Some(not_piper.display().to_string()))
            .expect_err("refuse");
        assert!(e.code.starts_with("PIPER"), "{}", e.code);
        assert_eq!(s.speech_setup().expect("setup").piper_mode, "managed");
    }

    #[test]
    fn catalog_search_marks_nothing_installed_on_a_fresh_profile() {
        let (_t, s) = svc();
        let v = s
            .search_catalog(VoiceQueryDto {
                text: "lessac".into(),
                family: Some("en".into()),
                quality: None,
            })
            .expect("search");
        assert!(!v.is_empty());
        assert!(
            v.iter()
                .all(|x| !x.installed && x.card_url.starts_with("https://huggingface.co/"))
        );
    }
}

#[cfg(test)]
mod output_tests {
    use super::*;
    use crate::events::NullSink;
    use n2a_store::{AppDirs, Store};

    #[test]
    fn a_book_with_no_conversion_has_no_output() {
        let t = tempfile::tempdir().expect("dir");
        let s = AppService::new(
            Store::open(AppDirs::at(t.path().join("data"))).expect("store"),
            Arc::new(NullSink),
        );
        let bytes = n2a_testkit::corpus::corpus()
            .into_iter()
            .find(|f| f.name == "epub3_basic")
            .expect("fx")
            .bytes();
        let p = t.path().join("b.epub");
        std::fs::write(&p, bytes).expect("write");
        let r = s.import_epub(&p, false).expect("import");
        let o = s.book_output(&r.book.id).expect("output");
        assert!(o.files.is_empty() && o.output_dir.is_none());
    }
}

#[cfg(test)]
mod stale_tests {
    use super::*;
    use crate::events::NullSink;

    use n2a_jobs::JobProfile;
    use n2a_store::{AppDirs, Job, JobItem, Store};
    use n2a_tts::{SpeechSettings, VoiceRef};

    #[test]
    fn editing_a_title_flags_the_chapter_stale_and_nothing_regenerates() {
        let t = tempfile::tempdir().expect("dir");
        let s = AppService::new(
            Store::open(AppDirs::at(t.path().join("data"))).expect("store"),
            Arc::new(NullSink),
        );
        let bytes = n2a_testkit::corpus::corpus()
            .into_iter()
            .find(|f| f.name == "epub3_basic")
            .expect("fx")
            .bytes();
        let p = t.path().join("b.epub");
        std::fs::write(&p, bytes).expect("write");
        let r = s.import_epub(&p, false).expect("import");
        let bid = crate::dto::parse_book(&r.book.id).expect("id");
        let o = s.library().open_book(bid).expect("open");
        let profile = JobProfile {
            voice: VoiceRef::new("v", "/v.onnx"),
            speech: SpeechSettings::default(),
        };
        let mut job = Job::new(
            bid,
            0,
            serde_json::to_value(&profile).expect("json"),
            "standard",
            t.path().join("out"),
        );
        job.status = JobStatus::Completed;
        let mut items = vec![];
        for (i, sec) in o.map.in_output_order().into_iter().enumerate() {
            let mp3 = t.path().join(format!("{i}.mp3"));
            std::fs::write(&mp3, b"x").expect("mp3");
            let mut it = JobItem::pending(job.id, sec.id, i as u32);
            it.status = ItemStatus::Completed;
            it.mp3_path = Some(mp3);
            it.file_name = Some(format!("{i}.mp3"));
            it.text_hash = crate::convert::current_text_hash(&o, sec.id, &profile.hash());
            items.push(it);
        }
        s.store_ref().insert_job(&job, &items).expect("insert");

        let before = s.book_output(&r.book.id).expect("output");
        assert!(
            before.files.iter().all(|f| f.status == "completed"),
            "{:?}",
            before.files
        );

        let first = o.map.in_output_order()[0].id.to_string();
        s.edit_chapter_map(
            &r.book.id,
            crate::dto::ChapterEditDto::SetTitle {
                section_id: first.clone(),
                title: "A New Name".into(),
            },
        )
        .expect("edit");
        let after = s.book_output(&r.book.id).expect("output");
        let stale: Vec<_> = after
            .files
            .iter()
            .filter(|f| f.status == "stale")
            .map(|f| f.section_id.clone())
            .collect();
        assert_eq!(stale, vec![first], "only the edited chapter is stale");
        assert!(
            s.queue()
                .expect("queue")
                .jobs
                .iter()
                .all(|j| j.status == "completed"),
            "nothing was requeued"
        );
    }
}
