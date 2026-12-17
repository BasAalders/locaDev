//! The locaDev window app. Logic that can be tested on any OS lives in `locadev-core`.

mod certs;
mod commands;
mod control_server;
mod effects;
pub mod hosts_helper;
mod open;
mod setup;
mod sys;
mod tray;
pub mod update;

use effects::RealEffects;
use locadev_core::control::authorize;
use locadev_core::paths::DataDirs;
use locadev_core::sites::Sites;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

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
    /// Why nginx did not start (busy port, missing tool), for the window.
    pub startup_error: Mutex<Option<String>>,
}

pub fn run() {
    // First, so every child process is inside the job.
    if let Err(e) = sys::job::enter_job() {
        eprintln!("locaDev: could not create the job object: {e}");
    }

    let app = tauri::Builder::default()
        // First plugin: a second start focuses the running window and exits.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        // Runs only in the first instance (the plugin above ends a second one
        // before this), so a second start never rewrites the running app's files.
        .setup(|app| {
            let dirs = DataDirs::from_env()?;
            let sites = Sites::start(dirs.clone(), RealEffects::new(dirs.clone()))
                .map_err(|e| format!("locaDev could not read its settings: {e}"))?;
            let php = sites.cfg.settings.default_php.clone();
            let sites: SharedSites = Arc::new(Mutex::new(sites));
            app.manage(AppState {
                sites: sites.clone(),
                startup_error: Mutex::new(None),
            });
            start_control_server(app.handle().clone(), sites);
            app.manage(update::UpdateState::default());
            tray::create(app.handle())?;
            update::start_checks(app.handle().clone());
            // nginx serves the off pages while the app runs (after setup).
            if locadev_core::setup::missing_parts(&dirs, &php).is_empty() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    let r = setup::start_services(&handle);
                    let ok = r.is_ok();
                    *handle.state::<AppState>().startup_error.lock().unwrap() = r.err();
                    let resume = update::take_resume_list(&handle);
                    if ok {
                        update::resume(&handle, resume);
                        tray::refresh(&handle);
                    }
                    let _ = handle.emit("sites-changed", ());
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                first_close_notice(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::setup_status,
            commands::run_setup,
            commands::start_services,
            commands::list_sites,
            commands::add_site,
            commands::remove_site,
            commands::set_site_on,
            commands::open_site,
            commands::open_folder,
            commands::update_status,
            commands::check_update,
            commands::install_update,
        ])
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

/// The first time the window is closed: say the app is still in the tray.
/// On its own thread: the close event runs on the main thread.
fn first_close_notice(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || first_close_notice_now(&app));
}

fn first_close_notice_now(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    if sites.cfg.settings.tray_notice_shown {
        return;
    }
    sites.cfg.settings.tray_notice_shown = true;
    let _ = sites.cfg.save(&sites.dirs.config_file());
    let _ = app
        .notification()
        .builder()
        .title("locaDev is still running")
        .body("It is in the tray, next to the clock. Quit it from there.")
        .show();
}

fn start_control_server(app: tauri::AppHandle, sites: SharedSites) {
    let port = sites.lock().unwrap().cfg.settings.control_port;
    let turn_on: control_server::TurnOn = Arc::new(move |site, origin, token| {
        use axum::http::StatusCode;
        let mut s = sites.lock().unwrap_or_else(|p| p.into_inner());
        let Some(name) = authorize(&s.cfg, site, origin, token) else {
            return StatusCode::FORBIDDEN;
        };
        let r = s.set_on(&name, true);
        drop(s);
        tray::refresh(&app);
        match r {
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
