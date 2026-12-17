//! Tauri commands the window calls. Errors are plain sentences for the owner.

use crate::{AppState, setup, tray};
use locadev_core::names::NameError;
use locadev_core::setup::missing_parts;
use locadev_core::sites::SiteError;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Serialize)]
pub struct SiteView {
    pub name: String,
    pub url: String,
    pub path: String,
    pub php: String,
    pub on: bool,
}

#[derive(Serialize)]
pub struct SettingsView {
    pub version: String,
    pub commit: String,
    pub data_dir: String,
    pub default_php: String,
}

/// `add_site`'s error: a clash asks for another name.
#[derive(Serialize, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum AddError {
    Taken { name: String },
    Error { message: String },
}

/// Runs blocking site work off the main thread, then tells the window and the tray.
async fn with_sites<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&mut locadev_core::sites::Sites<crate::effects::RealEffects>) -> T + Send + 'static,
) -> T {
    let app2 = app.clone();
    let out = tauri::async_runtime::spawn_blocking(move || {
        let state = app2.state::<AppState>();
        let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut sites)
    })
    .await
    .expect("site task panicked");
    tray::refresh(&app);
    let _ = app.emit("sites-changed", ());
    out
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> SettingsView {
    let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    SettingsView {
        version: crate::VERSION.into(),
        commit: crate::COMMIT.into(),
        data_dir: sites.dirs.root.display().to_string(),
        default_php: sites.cfg.settings.default_php.clone(),
    }
}

#[tauri::command]
pub fn setup_status(state: State<'_, AppState>) -> setup::SetupStatus {
    let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    let needed = !missing_parts(&sites.dirs, &sites.cfg.settings.default_php).is_empty();
    let nginx_running = sites.effects.nginx_running();
    setup::SetupStatus {
        needed,
        busy_ports: if nginx_running {
            vec![]
        } else {
            setup::busy_ports()
        },
        nginx_running,
        error: state.startup_error.lock().unwrap().clone(),
    }
}

#[tauri::command]
pub async fn run_setup(app: AppHandle) -> Result<(), String> {
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (dirs, php) = {
            let state = app2.state::<AppState>();
            let s = state.sites.lock().unwrap_or_else(|p| p.into_inner());
            (s.dirs.clone(), s.cfg.settings.default_php.clone())
        };
        let r = setup::run(&app2, &dirs, &php);
        *app2.state::<AppState>().startup_error.lock().unwrap() = r.as_ref().err().cloned();
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn start_services(app: AppHandle) -> Result<(), String> {
    let app2 = app.clone();
    let r = tauri::async_runtime::spawn_blocking(move || setup::start_services(&app2))
        .await
        .map_err(|e| e.to_string())?;
    *app.state::<AppState>().startup_error.lock().unwrap() = r.as_ref().err().cloned();
    r
}

#[tauri::command]
pub fn list_sites(state: State<'_, AppState>) -> Vec<SiteView> {
    let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    sites
        .cfg
        .sites
        .iter()
        .map(|s| SiteView {
            name: s.name.clone(),
            url: format!("https://{}.bas", s.name),
            path: s.path.display().to_string(),
            php: s.php.clone(),
            on: sites.on.contains(&s.name),
        })
        .collect()
}

#[tauri::command]
pub async fn add_site(
    app: AppHandle,
    path: String,
    wanted: Option<String>,
) -> Result<String, AddError> {
    with_sites(app, move |s| {
        s.add(&PathBuf::from(path), wanted.as_deref())
            .map(|site| site.name)
            .map_err(|e| match e {
                SiteError::Name(NameError::Taken(name)) => AddError::Taken { name },
                other => AddError::Error {
                    message: other.to_string(),
                },
            })
    })
    .await
}

#[tauri::command]
pub async fn remove_site(app: AppHandle, name: String) -> Result<(), String> {
    with_sites(app, move |s| s.remove(&name).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn set_site_on(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    with_sites(app, move |s| s.set_on(&name, on).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub fn open_site(app: AppHandle, state: State<'_, AppState>, name: String) -> Result<(), String> {
    let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    let site = sites.cfg.site(&name).ok_or("there is no such site")?;
    app.opener()
        .open_url(format!("https://{}.bas", site.name), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_folder(app: AppHandle, state: State<'_, AppState>, name: String) -> Result<(), String> {
    let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    let site = sites.cfg.site(&name).ok_or("there is no such site")?;
    app.opener()
        .open_path(site.path.display().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_status(state: State<'_, crate::update::UpdateState>) -> crate::update::UpdateStatus {
    state.status.lock().unwrap().clone()
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<crate::update::UpdateStatus, String> {
    tauri::async_runtime::spawn_blocking(move || crate::update::check(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || crate::update::install(&app))
        .await
        .map_err(|e| e.to_string())?
}
