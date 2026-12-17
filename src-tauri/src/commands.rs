//! Tauri commands the window calls. Errors are plain sentences for the owner.

use locadev_core::paths::DataDirs;
use serde::Serialize;

#[derive(Serialize)]
pub struct AppInfo {
    pub version: String,
    pub commit: String,
    pub data_dir: String,
}

#[tauri::command]
pub fn app_info() -> Result<AppInfo, String> {
    let dirs = DataDirs::from_env().map_err(|e| e.to_string())?;
    Ok(AppInfo {
        version: crate::VERSION.into(),
        commit: crate::COMMIT.into(),
        data_dir: dirs.root.display().to_string(),
    })
}
