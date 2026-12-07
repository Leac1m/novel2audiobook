//! Thin Tauri layer: commands call `n2a-app`, events are forwarded to the webview.
//! This is the only crate in the workspace that depends on Tauri.

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            eprintln!("error while running novel2audiobook: {err}");
            std::process::exit(1);
        });
}
