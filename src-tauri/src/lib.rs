//! The locaDev window app. Logic that can be tested on any OS lives in `locadev-core`.

mod commands;

/// Set by `scripts/install.ps1` and the self-update build; `dev` otherwise.
pub const VERSION: &str = match option_env!("LOCADEV_VERSION") {
    Some(v) => v,
    None => "dev",
};
pub const COMMIT: &str = match option_env!("LOCADEV_COMMIT") {
    Some(c) => c,
    None => "dev",
};

pub fn run() {
    tauri::Builder::default()
        // First: a second start focuses the running window and exits.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![commands::app_info])
        .run(tauri::generate_context!())
        .expect("locaDev could not start");
}
