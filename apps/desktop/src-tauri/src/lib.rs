//! Thin Tauri layer: commands call `n2a-app`, events are forwarded to the webview.
//! This is the only crate in the workspace that depends on Tauri.

#![allow(clippy::result_large_err)]

use std::path::PathBuf;
use std::sync::Arc;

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

struct AppState(AppService);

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

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let service = AppService::open_default(Arc::new(TauriSink(app.handle().clone())))
                .map_err(|e| format!("{}: {}", e.code, e.detail.unwrap_or(e.message)))?;
            app.manage(AppState(service));
            Ok(())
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
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            eprintln!("error while running novel2audiobook: {err}");
            std::process::exit(1);
        });
}
