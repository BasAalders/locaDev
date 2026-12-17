//! The locaDev window app. Logic that can be tested on any OS lives in `locadev-core`.

mod certs;
mod commands;
mod control_server;
mod effects;
pub mod hosts_helper;
mod sys;

use effects::RealEffects;
use locadev_core::control::authorize;
use locadev_core::paths::DataDirs;
use locadev_core::sites::Sites;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};

/// Set by `scripts/install.ps1` and the self-update build; `dev` otherwise.
pub const VERSION: &str = match option_env!("LOCADEV_VERSION") {
    Some(v) => v,
    None => "dev",
};
pub const COMMIT: &str = match option_env!("LOCADEV_COMMIT") {
    Some(c) => c,
    None => "dev",
};

pub type SharedSites = Arc<Mutex<Sites<RealEffects>>>;

pub struct AppState {
    pub sites: SharedSites,
}

pub fn run() {
    // First, so every child process is inside the job.
    if let Err(e) = sys::job::enter_job() {
        eprintln!("locaDev: could not create the job object: {e}");
    }
    let app = tauri::Builder::default()
        // First plugin: a second start focuses the running window and exits.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // Runs only in the first instance (the plugin above ends a second one
        // before this), so a second start never rewrites the running app's files.
        .setup(|app| {
            let dirs = DataDirs::from_env()?;
            let sites = Sites::start(dirs.clone(), RealEffects::new(dirs))
                .map_err(|e| format!("locaDev could not read its settings: {e}"))?;
            let sites: SharedSites = Arc::new(Mutex::new(sites));
            app.manage(AppState {
                sites: sites.clone(),
            });
            start_control_server(app.handle().clone(), sites);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![commands::app_info])
        .build(tauri::generate_context!())
        .expect("locaDev could not start");

    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event
            && let Some(state) = app.try_state::<AppState>()
        {
            let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
            sites.effects.stop_all();
        }
    });
}

fn start_control_server(app: tauri::AppHandle, sites: SharedSites) {
    let port = sites.lock().unwrap().cfg.settings.control_port;
    let turn_on: control_server::TurnOn = Arc::new(move |site, origin, token| {
        use axum::http::StatusCode;
        let mut s = sites.lock().unwrap_or_else(|p| p.into_inner());
        let Some(name) = authorize(&s.cfg, site, origin, token) else {
            return StatusCode::FORBIDDEN;
        };
        match s.set_on(&name, true) {
            Ok(()) => {
                let _ = app.emit("sites-changed", ());
                StatusCode::NO_CONTENT
            }
            Err(e) => {
                let _ = app.emit("site-error", e.to_string());
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
    });
    tauri::async_runtime::spawn(async move {
        if let Err(e) = control_server::serve(port, turn_on).await {
            eprintln!("locaDev: {e}");
        }
    });
}
