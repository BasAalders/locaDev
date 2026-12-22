//! The details page's Logs card (M7 design, feature 8): tail, clear and open
//! a site's logs. The window names a source; `log_path` turns it into a file.

use crate::commands::read_sites;
use locadev_core::logs::{clear_file, log_path};
use locadev_core::logtail::{Marked, read_marked};
use std::path::PathBuf;
use tauri::AppHandle;

async fn path_of(app: AppHandle, name: String, source: String) -> Result<PathBuf, String> {
    read_sites(app, move |_, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        log_path(&sites.dirs, site, &source)
    })
    .await
}

/// The log from `offset` on (whole lines; at most 64 KB at a time). `mark`
/// is the last answer's: a file replaced since is read from its start.
#[tauri::command]
pub async fn site_log(
    app: AppHandle,
    name: String,
    source: String,
    offset: u64,
    mark: String,
) -> Result<Marked, String> {
    let path = path_of(app, name, source).await?;
    tauri::async_runtime::spawn_blocking(move || read_marked(&path, offset, &mark, 64 * 1024))
        .await
        .map_err(|e| e.to_string())
}

/// Clear: empties the log file.
#[tauri::command]
pub async fn clear_site_log(app: AppHandle, name: String, source: String) -> Result<(), String> {
    let path = path_of(app, name, source).await?;
    tauri::async_runtime::spawn_blocking(move || {
        clear_file(&path).map_err(|e| format!("The log could not be cleared: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens the log file in the app Windows uses for it.
#[tauri::command]
pub async fn open_site_log(app: AppHandle, name: String, source: String) -> Result<(), String> {
    let path = path_of(app, name, source).await?;
    if !path.is_file() {
        return Err("Nothing has been written to this log yet.".into());
    }
    crate::open::open(&path.display().to_string())
}
