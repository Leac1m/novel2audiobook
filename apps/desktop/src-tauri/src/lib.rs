//! Thin Tauri layer: commands call `n2a-app`, events are forwarded to the webview.
//! This is the only crate in the workspace that depends on Tauri.

#![allow(clippy::result_large_err)]

mod update;

use std::path::PathBuf;
use std::sync::Arc;

use n2a_app::api_dto::*;
use n2a_app::dto::{
    AppErrorDto, BookDto, ChapterEditDto, ChapterMapDto, ImportResultDto, PreparedTextDto,
    SectionPreviewDto, SelectionOpDto,
};
use n2a_app::events::{AppEvent, EventSink};
use n2a_app::service::AppService;
use tauri::{AppHandle, Emitter, Manager, State};

/// Forwards backend events to the webview.
struct TauriSink(AppHandle);

impl EventSink for TauriSink {
    fn emit(&self, event: AppEvent) {
        let _ = self.0.emit(event.channel(), &event);
    }
}

struct AppState(Arc<AppService>);

type Res<T> = Result<T, AppErrorDto>;

// The crates are synchronous (architecture §2), so these calls block a runtime worker for their
// duration. That is fine for library and chapter calls; long work (TTS, FFmpeg) will run in the
// job thread instead.

#[tauri::command]
async fn list_books(state: State<'_, AppState>) -> Res<Vec<BookDto>> {
    state.0.list_books()
}

#[tauri::command]
async fn get_book(state: State<'_, AppState>, id: String) -> Res<BookDto> {
    state.0.get_book(&id)
}

#[tauri::command]
async fn import_epub(
    state: State<'_, AppState>,
    path: String,
    allow_duplicate: bool,
) -> Res<ImportResultDto> {
    state.0.import_epub(&PathBuf::from(path), allow_duplicate)
}

#[tauri::command]
async fn output_root(state: State<'_, AppState>) -> Res<Option<String>> {
    state.0.output_root()
}

#[tauri::command]
async fn set_output_root(state: State<'_, AppState>, path: Option<String>) -> Res<()> {
    state.0.set_output_root(path.as_deref())
}

#[tauri::command]
async fn set_book_output_root(
    state: State<'_, AppState>,
    id: String,
    path: Option<String>,
) -> Res<BookDto> {
    state.0.set_book_output_root(&id, path.as_deref())
}

#[tauri::command]
async fn data_dir(state: State<'_, AppState>) -> Res<String> {
    Ok(state.0.data_dir())
}

#[tauri::command]
async fn remove_book(state: State<'_, AppState>, id: String) -> Res<()> {
    state.0.remove_book(&id)
}

#[tauri::command]
async fn get_chapter_map(state: State<'_, AppState>, book_id: String) -> Res<ChapterMapDto> {
    state.0.get_chapter_map(&book_id)
}

#[tauri::command]
async fn edit_chapter_map(
    state: State<'_, AppState>,
    book_id: String,
    edit: ChapterEditDto,
) -> Res<ChapterMapDto> {
    state.0.edit_chapter_map(&book_id, edit)
}

#[tauri::command]
async fn apply_selection(
    state: State<'_, AppState>,
    book_id: String,
    op: SelectionOpDto,
) -> Res<ChapterMapDto> {
    state.0.apply_selection(&book_id, op)
}

#[tauri::command]
async fn redetect_chapters(state: State<'_, AppState>, book_id: String) -> Res<ChapterMapDto> {
    state.0.redetect_chapters(&book_id)
}

#[tauri::command]
async fn preview_section(
    state: State<'_, AppState>,
    book_id: String,
    section_id: String,
    announce_title: bool,
) -> Res<PreparedTextDto> {
    state
        .0
        .preview_section(&book_id, &section_id, announce_title)
}

#[tauri::command]
async fn preview_with_anchors(
    state: State<'_, AppState>,
    book_id: String,
    section_id: String,
    announce_title: bool,
) -> Res<SectionPreviewDto> {
    state
        .0
        .preview_with_anchors(&book_id, &section_id, announce_title)
}

/// Run a blocking service call off the async runtime (downloads, TTS, FFmpeg).
async fn blocking<T: Send + 'static>(
    state: &State<'_, AppState>,
    f: impl FnOnce(&AppService) -> Res<T> + Send + 'static,
) -> Res<T> {
    let svc = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || f(&svc))
        .await
        .map_err(|e| AppErrorDto {
            code: "INTERNAL".into(),
            message: "Something went wrong inside the app.".into(),
            detail: Some(e.to_string()),
            book_id: None,
            section_id: None,
            recoverable: true,
        })?
}

#[tauri::command]
async fn speech_setup(state: State<'_, AppState>) -> Res<SetupDto> {
    blocking(&state, |s| s.speech_setup()).await
}
#[tauri::command]
async fn set_piper_exe(state: State<'_, AppState>, exe: Option<String>) -> Res<SetupDto> {
    blocking(&state, move |s| s.set_piper_exe(exe)).await
}
#[tauri::command]
async fn install_runtime(state: State<'_, AppState>) -> Res<SetupDto> {
    blocking(&state, |s| s.install_runtime()).await
}
#[tauri::command]
async fn uninstall_runtime(state: State<'_, AppState>) -> Res<SetupDto> {
    blocking(&state, |s| s.uninstall_runtime()).await
}
#[tauri::command]
async fn set_ffmpeg_path(state: State<'_, AppState>, path: Option<String>) -> Res<SetupDto> {
    blocking(&state, move |s| s.set_ffmpeg_path(path)).await
}
#[tauri::command]
async fn install_ffmpeg(state: State<'_, AppState>) -> Res<SetupDto> {
    blocking(&state, |s| s.install_ffmpeg()).await
}
#[tauri::command]
async fn cancel_task(state: State<'_, AppState>, name: String) -> Res<()> {
    state.0.cancel_task(&name);
    Ok(())
}
#[tauri::command]
async fn set_voice_dirs(state: State<'_, AppState>, dirs: Vec<String>) -> Res<SetupDto> {
    blocking(&state, move |s| s.set_voice_dirs(dirs)).await
}
#[tauri::command]
async fn set_speech_settings(
    state: State<'_, AppState>,
    settings: SpeechSettingsDto,
) -> Res<SetupDto> {
    blocking(&state, move |s| s.set_speech_settings(settings)).await
}
#[tauri::command]
async fn set_audio_preset(
    state: State<'_, AppState>,
    preset: String,
    mp3_kbps: u32,
    aac_kbps: u32,
) -> Res<SetupDto> {
    blocking(&state, move |s| {
        s.set_audio_preset(&preset, mp3_kbps, aac_kbps)
    })
    .await
}
#[tauri::command]
async fn set_stop_after_current(state: State<'_, AppState>, on: bool) -> Res<()> {
    state.0.set_stop_after_current(on);
    Ok(())
}
#[tauri::command]
async fn move_job(state: State<'_, AppState>, job_id: String, new_index: u32) -> Res<()> {
    blocking(&state, move |s| s.move_job(&job_id, new_index)).await
}
#[tauri::command]
async fn refresh_catalog(state: State<'_, AppState>) -> Res<()> {
    blocking(&state, |s| s.refresh_catalog()).await
}
#[tauri::command]
async fn search_catalog(
    state: State<'_, AppState>,
    query: VoiceQueryDto,
) -> Res<Vec<CatalogVoiceDto>> {
    blocking(&state, move |s| s.search_catalog(query)).await
}
#[tauri::command]
async fn installed_voices(state: State<'_, AppState>) -> Res<Vec<InstalledVoiceDto>> {
    blocking(&state, |s| s.installed_voices()).await
}
#[tauri::command]
async fn install_voice(state: State<'_, AppState>, key: String) -> Res<Vec<InstalledVoiceDto>> {
    blocking(&state, move |s| s.install_voice(&key)).await
}
#[tauri::command]
async fn remove_voice(state: State<'_, AppState>, key: String) -> Res<Vec<InstalledVoiceDto>> {
    blocking(&state, move |s| s.remove_voice(&key)).await
}
#[tauri::command]
async fn use_voice(state: State<'_, AppState>, key: String) -> Res<SetupDto> {
    blocking(&state, move |s| s.use_voice(&key)).await
}
#[tauri::command]
async fn voice_sample(state: State<'_, AppState>, key: String) -> Res<String> {
    blocking(&state, move |s| s.voice_sample(&key)).await
}
#[tauri::command]
async fn test_section(
    state: State<'_, AppState>,
    book_id: String,
    section_id: String,
    voice_key: String,
    max_chars: u32,
) -> Res<String> {
    blocking(&state, move |s| {
        s.test_section(&book_id, &section_id, &voice_key, max_chars)
    })
    .await
}
#[tauri::command]
async fn queue(state: State<'_, AppState>) -> Res<QueueDto> {
    blocking(&state, |s| s.queue()).await
}
#[tauri::command]
async fn enqueue_book(
    state: State<'_, AppState>,
    book_id: String,
    voice_key: Option<String>,
) -> Res<JobDto> {
    blocking(&state, move |s| s.enqueue_book(&book_id, voice_key)).await
}
#[tauri::command]
async fn job_items(state: State<'_, AppState>, job_id: String) -> Res<Vec<JobItemDto>> {
    blocking(&state, move |s| s.job_items(&job_id)).await
}
#[tauri::command]
async fn pause_job(state: State<'_, AppState>, job_id: String) -> Res<()> {
    blocking(&state, move |s| s.pause_job(&job_id)).await
}
#[tauri::command]
async fn resume_job(state: State<'_, AppState>, job_id: String) -> Res<()> {
    blocking(&state, move |s| s.resume_job(&job_id)).await
}
#[tauri::command]
async fn cancel_job(state: State<'_, AppState>, job_id: String) -> Res<()> {
    blocking(&state, move |s| s.cancel_job(&job_id)).await
}
#[tauri::command]
async fn resume_queue(state: State<'_, AppState>) -> Res<()> {
    state.0.resume_queue();
    Ok(())
}
#[tauri::command]
async fn retry_job(state: State<'_, AppState>, job_id: String, sections: Vec<String>) -> Res<u32> {
    blocking(&state, move |s| s.retry_job(&job_id, sections)).await
}
#[tauri::command]
async fn regenerate(state: State<'_, AppState>, job_id: String, sections: Vec<String>) -> Res<u32> {
    blocking(&state, move |s| s.regenerate(&job_id, sections)).await
}
#[tauri::command]
async fn book_output(
    state: State<'_, AppState>,
    app: AppHandle,
    book_id: String,
) -> Res<BookOutputDto> {
    let out = blocking(&state, move |s| s.book_output(&book_id)).await?;
    // Let the player read this book's folder (and nothing wider).
    if let Some(dir) = &out.output_dir {
        let _ = app.asset_protocol_scope().allow_directory(dir, true);
    }
    Ok(out)
}
#[tauri::command]
async fn build_m4b(state: State<'_, AppState>, book_id: String) -> Res<M4bDto> {
    blocking(&state, move |s| s.build_m4b(&book_id)).await
}
#[tauri::command]
async fn diagnostics(state: State<'_, AppState>) -> Res<DiagnosticsDto> {
    blocking(&state, |s| s.diagnostics()).await
}
/// Stop the worker and exit (after the user confirmed leaving a running conversion).
#[tauri::command]
async fn quit_app(state: State<'_, AppState>, app: AppHandle) -> Res<()> {
    state.0.shutdown();
    app.exit(0);
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let service = AppService::open_default(Arc::new(TauriSink(app.handle().clone())))
                .map_err(|e| format!("{}: {}", e.code, e.detail.unwrap_or(e.message)))?;
            service.clear_update_download();
            app.manage(AppState(Arc::new(service)));
            app.manage(update::UpdateState::default());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if state.0.is_converting() {
                    // The page asks the user, then calls `quit_app`.
                    api.prevent_close();
                    let _ = window.emit("app://close-requested", ());
                } else {
                    state.0.shutdown();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_books,
            get_book,
            import_epub,
            remove_book,
            output_root,
            set_output_root,
            set_book_output_root,
            data_dir,
            get_chapter_map,
            edit_chapter_map,
            apply_selection,
            redetect_chapters,
            preview_section,
            preview_with_anchors,
            speech_setup,
            set_piper_exe,
            install_runtime,
            uninstall_runtime,
            set_ffmpeg_path,
            install_ffmpeg,
            cancel_task,
            set_voice_dirs,
            set_speech_settings,
            set_audio_preset,
            set_stop_after_current,
            move_job,
            refresh_catalog,
            search_catalog,
            installed_voices,
            install_voice,
            remove_voice,
            use_voice,
            voice_sample,
            test_section,
            queue,
            enqueue_book,
            job_items,
            pause_job,
            resume_job,
            cancel_job,
            resume_queue,
            retry_job,
            regenerate,
            diagnostics,
            book_output,
            build_m4b,
            quit_app,
            update::update_info,
            update::set_update_auto_check,
            update::check_for_update,
            update::download_update,
            update::install_update,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            eprintln!("error while running novel2audiobook: {err}");
            std::process::exit(1);
        });
}
