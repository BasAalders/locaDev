//! The locaDev window app. Logic that can be tested on any OS lives in `locadev-core`.

mod certs;
mod commands;
mod control_server;
mod databases;
mod doctor;
mod dumps;
mod effects;
mod envedit;
mod git;
pub mod hosts_helper;
mod install;
mod logs;
mod newsite;
mod open;
pub mod path_helper;
mod pathcmd;
mod php;
mod proxy;
mod setup;
mod share;
mod shortcuts;
mod sitebackups;
mod sitecmds;
mod snapshots;
mod sys;
mod tray;
pub mod update;
mod usage;
mod wordpress;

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
    /// Problems at start that don't stop the app, shown on the Sites page.
    pub warnings: Mutex<Vec<String>>,
    /// The last Install run per site.
    pub installs: install::Installs,
    /// The Commands tab's last command per site.
    pub commands: sitecmds::Commands,
    /// The database snapshot job, one at a time.
    pub snapshots: snapshots::SnapJob,
    /// The New Laravel site job, while it runs and until the window dismisses it.
    pub new_site: newsite::JobSlot,
    /// New site and Update: one at a time.
    pub gate: std::sync::Arc<locadev_core::gate::Gate>,
    /// False once the control server failed to start (Settings' port list).
    pub control_up: std::sync::atomic::AtomicBool,
    /// Per WordPress site, the last Bring in that can be put back.
    pub wp_restores: wordpress::Restores,
}

fn job_warning(e: &str) -> String {
    format!(
        "Windows did not let locaDev keep its servers together ({e}). If locaDev is ended abruptly, nginx and PHP may keep running: end them in Task Manager."
    )
}

fn startup_failure_text(e: &str) -> String {
    format!(
        "{e}\n\nIf this is about the settings, fix or rename config.json in %LOCALAPPDATA%\\locaDev, then start locaDev again."
    )
}

/// Adds a warning for the Sites page and tells the window to look again.
pub fn warn(app: &tauri::AppHandle, text: String) {
    if let Some(state) = app.try_state::<AppState>() {
        let mut all = state.warnings.lock().unwrap();
        if !all.contains(&text) {
            all.push(text);
        }
    }
    let _ = app.emit("sites-changed", ());
}

pub fn run() {
    // First, so every child process is inside the job.
    let job_problem = sys::job::enter_job().err().map(|e| job_warning(&e));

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
                warnings: Mutex::new(job_problem.into_iter().collect()),
                installs: Default::default(),
                commands: Default::default(),
                snapshots: Default::default(),
                new_site: Default::default(),
                gate: Default::default(),
                control_up: std::sync::atomic::AtomicBool::new(true),
                wp_restores: Default::default(),
            });
            #[cfg(windows)]
            if let Some(Ok(hwnd)) = app.get_webview_window("main").map(|w| w.hwnd()) {
                sys::elevate::set_owner_window(hwnd.0 as isize);
            }
            start_control_server(app.handle().clone(), sites);
            app.manage(update::UpdateState::default());
            app.manage(php::PhpState::default());
            app.manage(usage::UsageState::default());
            usage::start_sampler(app.handle().clone());
            if let Some(dir) = std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(|p| p.to_path_buf()))
            {
                std::thread::spawn(move || update::remove_old_exes(&dir));
            }
            php::refresh_ca(app.handle(), &dirs);
            {
                let handle = app.handle().clone();
                std::thread::spawn(move || php::refresh_shims(&handle));
            }
            tray::create(app.handle())?;
            // The window starts hidden; Start with Windows (`--autostart`)
            // leaves it in the tray, any other start shows it.
            if !std::env::args().any(|a| a == "--autostart") {
                tray::show_window(app.handle());
            }
            update::start_checks(app.handle().clone());
            sitebackups::start_cleanup(app.handle().clone(), dirs.clone());
            // nginx serves the off pages while the app runs (after the first
            // setup; tools a later update adds don't hold it back).
            if !locadev_core::setup::first_run(&locadev_core::setup::missing_parts(&dirs, &php)) {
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
            usage::dashboard,
            databases::db_status,
            databases::db_start,
            databases::db_leave,
            databases::db_databases,
            databases::db_tables,
            databases::db_rows,
            databases::db_update,
            databases::db_insert,
            databases::db_delete,
            commands::get_settings,
            commands::setup_status,
            commands::run_setup,
            commands::start_services,
            commands::list_sites,
            commands::site_details,
            commands::site_output,
            commands::install_deps,
            commands::open_mail_inbox,
            commands::add_site,
            commands::add_sites,
            commands::look_inside,
            commands::remove_site,
            commands::set_site_on,
            commands::set_site_kind,
            commands::set_site_mariadb,
            commands::set_env_switch,
            git::git_overview,
            git::git_status,
            git::git_pull,
            git::git_fetch,
            snapshots::snapshot_list,
            snapshots::snapshot_take,
            snapshots::snapshot_restore,
            snapshots::snapshot_delete,
            sitebackups::backup_list,
            sitebackups::backup_take,
            sitebackups::backup_preview,
            sitebackups::backup_restore,
            sitebackups::backup_keep,
            sitebackups::backup_delete,
            envedit::env_open,
            envedit::env_save,
            envedit::env_create,
            sitecmds::site_scripts,
            sitecmds::run_site_command,
            sitecmds::stop_site_command,
            sitecmds::set_site_scheduler,
            commands::open_site,
            commands::open_folder,
            commands::set_projects_dir,
            commands::set_start_with_windows,
            commands::open_data_folder,
            commands::open_logs_folder,
            share::share_site,
            share::stop_share,
            share::share_notice_needed,
            share::share_notice_seen,
            shortcuts::open_terminal,
            shortcuts::open_in_phpstorm,
            commands::update_status,
            commands::check_update,
            commands::install_update,
            newsite::new_site_options,
            newsite::new_site_check,
            newsite::create_new_site,
            newsite::new_node_check,
            newsite::create_new_node_app,
            newsite::new_wp_check,
            newsite::create_new_wordpress,
            wordpress::wp_import_preview,
            wordpress::wp_bring_in,
            wordpress::wp_restore,
            wordpress::wp_restore_dismiss,
            wordpress::wp_fix_address,
            wordpress::open_wp_admin,
            newsite::new_site_status,
            newsite::new_site_output,
            newsite::cancel_new_site,
            newsite::new_site_delete_folder,
            newsite::new_site_add_anyway,
            newsite::new_site_dismiss,
            php::php_overview,
            php::php_versions,
            php::php_install,
            php::php_update,
            php::php_remove,
            php::php_set_default,
            php::set_site_php,
            php::php_ini,
            php::php_ini_set,
            php::php_extension_set,
            php::php_set_xdebug,
            dumps::set_site_dumps,
            dumps::dumps_list,
            dumps::dumps_clear,
            php::php_xdebug,
            php::php_ini_edit,
            php::php_restart,
            php::build_shims,
            pathcmd::path_status,
            pathcmd::path_switch_on,
            pathcmd::path_fix_system,
            pathcmd::path_restore,
            doctor::doctor_checks,
            doctor::doctor_fix,
            logs::site_log,
            logs::clear_site_log,
            logs::open_site_log,
            proxy::proxy_check,
            proxy::add_proxy_site,
            proxy::set_proxy_port,
        ])
        .build(tauri::generate_context!());
    // The app has no console: a failure here must be shown, not printed.
    let app = match app {
        Ok(app) => app,
        Err(e) => {
            sys::message::error_box(
                "locaDev could not start",
                &startup_failure_text(&e.to_string()),
            );
            std::process::exit(1);
        }
    };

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
    let app2 = app.clone();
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
            app2.state::<AppState>()
                .control_up
                .store(false, std::sync::atomic::Ordering::Relaxed);
            warn(
                &app2,
                format!(
                    "{e}. The Turn on button on off pages won't work; turn sites on here instead."
                ),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settings_problem_at_start_says_which_file_to_fix() {
        let t = startup_failure_text("locaDev could not read its settings: expected `,` at line 3");
        assert!(t.contains("line 3"), "{t}");
        assert!(t.contains("config.json"), "{t}");
    }

    #[test]
    fn a_failed_job_says_what_it_means() {
        let w = job_warning("access denied");
        assert!(
            w.contains("access denied") && w.contains("keep running"),
            "{w}"
        );
    }
}
