//! Tauri commands the window calls. Errors are plain sentences for the owner.

use crate::{AppState, setup, tray};
use locadev_core::names::NameError;
use locadev_core::setup::missing_parts;
use locadev_core::sites::SiteError;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};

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
    Taken {
        name: String,
    },
    /// The folder name gives no usable name ("---", "日本語"): ask for one.
    Empty,
    Error {
        message: String,
    },
}

/// One folder's result in a batch add.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum BatchItem {
    Added { name: String },
    Taken { name: String },
    Empty,
    Error { message: String },
}

pub fn to_batch_item(r: Result<String, SiteError>) -> BatchItem {
    match r.map_err(to_add_error) {
        Ok(name) => BatchItem::Added { name },
        Err(AddError::Taken { name }) => BatchItem::Taken { name },
        Err(AddError::Empty) => BatchItem::Empty,
        Err(AddError::Error { message }) => BatchItem::Error { message },
    }
}

pub fn to_add_error(e: SiteError) -> AddError {
    match e {
        SiteError::Name(NameError::Taken(name)) => AddError::Taken { name },
        SiteError::Name(NameError::Empty) => AddError::Empty,
        other => AddError::Error {
            message: other.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_results_match_the_frontend_kinds() {
        let json = serde_json::to_value(vec![
            to_batch_item(Ok("blog".into())),
            to_batch_item(Err(SiteError::Name(NameError::Taken("shop".into())))),
            to_batch_item(Err(SiteError::Name(NameError::Empty))),
            to_batch_item(Err(SiteError::Other("gone".into()))),
        ])
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                { "kind": "added", "name": "blog" },
                { "kind": "taken", "name": "shop" },
                { "kind": "empty" },
                { "kind": "error", "message": "gone" }
            ])
        );
    }

    #[test]
    fn an_unusable_folder_name_asks_for_a_name() {
        let json = serde_json::to_value(to_add_error(SiteError::Name(NameError::Empty))).unwrap();
        assert_eq!(json, serde_json::json!({ "kind": "empty" }));
        let json =
            serde_json::to_value(to_add_error(SiteError::Name(NameError::Taken("a".into()))))
                .unwrap();
        assert_eq!(json, serde_json::json!({ "kind": "taken", "name": "a" }));
    }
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

/// Like `with_sites`, for reads: off the main thread (an add or a UAC prompt
/// can hold the lock for a while), and no change events.
async fn read_sites<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&AppState, &locadev_core::sites::Sites<crate::effects::RealEffects>) -> T
    + Send
    + 'static,
) -> T {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        f(&state, &sites)
    })
    .await
    .expect("site task panicked")
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> SettingsView {
    read_sites(app, |_, sites| SettingsView {
        version: crate::VERSION.into(),
        commit: crate::COMMIT.into(),
        data_dir: sites.dirs.root.display().to_string(),
        default_php: sites.cfg.settings.default_php.clone(),
    })
    .await
}

#[tauri::command]
pub async fn setup_status(app: AppHandle) -> setup::SetupStatus {
    read_sites(app, |state, sites| {
        let missing = missing_parts(&sites.dirs, &sites.cfg.settings.default_php);
        let needed = !missing.is_empty();
        let first_run = missing.contains(&locadev_core::setup::Part::Nginx);
        let nginx_running = sites.effects.nginx_running();
        setup::SetupStatus {
            needed,
            first_run,
            busy_ports: if nginx_running {
                vec![]
            } else {
                setup::busy_ports()
            },
            nginx_running,
            error: state.startup_error.lock().unwrap().clone(),
            warnings: state.warnings.lock().unwrap().clone(),
        }
    })
    .await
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
pub async fn list_sites(app: AppHandle) -> Vec<SiteView> {
    read_sites(app, |_, sites| {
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
    })
    .await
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
            .map_err(to_add_error)
    })
    .await
}

/// Folders dropped together: one hosts change, so one Windows prompt.
#[tauri::command]
pub async fn add_sites(app: AppHandle, paths: Vec<String>) -> Vec<BatchItem> {
    let folders: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    with_sites(app, move |s| {
        s.add_many(&folders)
            .into_iter()
            .map(to_batch_item)
            .collect()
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
pub async fn open_site(app: AppHandle, name: String) -> Result<(), String> {
    read_sites(app, move |_, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        crate::open::open(&format!("https://{}.bas", site.name))
    })
    .await
}

#[tauri::command]
pub async fn open_folder(app: AppHandle, name: String) -> Result<(), String> {
    read_sites(app, move |_, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        crate::open::open(&site.path.display().to_string())
    })
    .await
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
