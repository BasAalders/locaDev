//! The `.env` editor's commands (M7 §9), for Laravel, PHP and Node sites.

use crate::commands::read_sites;
use locadev_core::config::SiteKind;
use locadev_core::envedit::{EnvError, EnvOpen, create_from_example, open, save};
use locadev_core::snapshots::stamp;
use serde::Serialize;
use std::path::PathBuf;
use tauri::AppHandle;

/// Save's error: `changed` asks the owner to reload.
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SaveError {
    Changed,
    Error { message: String },
}

impl From<EnvError> for SaveError {
    fn from(e: EnvError) -> Self {
        match e {
            EnvError::Changed => SaveError::Changed,
            EnvError::Other(message) => SaveError::Error { message },
        }
    }
}

fn editable(kind: SiteKind) -> Result<(), String> {
    match kind {
        SiteKind::WordPress => Err("WordPress sites keep their settings in wp-config.php.".into()),
        SiteKind::Proxy => Err("A Proxy site has no project and no .env.".into()),
        _ => Ok(()),
    }
}

/// The site's folder, if it may have its `.env` edited.
async fn folder(app: AppHandle, name: String) -> Result<PathBuf, String> {
    read_sites(app, move |_, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        editable(site.kind())?;
        sites.check_unlocked(&name)?;
        Ok(site.path.clone())
    })
    .await
}

fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    stamp(secs)
}

#[tauri::command]
pub async fn env_open(app: AppHandle, name: String) -> Result<EnvOpen, String> {
    let path = folder(app, name).await?;
    tauri::async_runtime::spawn_blocking(move || open(&path).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

/// Saves `text` if `.env` is still as opened (`hash`); returns the new hash.
#[tauri::command]
pub async fn env_save(
    app: AppHandle,
    name: String,
    text: String,
    hash: String,
) -> Result<String, SaveError> {
    let dirs = read_sites(app.clone(), |_, s| s.dirs.clone()).await;
    let path = folder(app, name.clone())
        .await
        .map_err(|message| SaveError::Error { message })?;
    tauri::async_runtime::spawn_blocking(move || {
        save(&dirs, &name, &path, &text, &hash, &now()).map_err(SaveError::from)
    })
    .await
    .map_err(|e| SaveError::Error {
        message: e.to_string(),
    })?
}

/// Create .env from .env.example.
#[tauri::command]
pub async fn env_create(app: AppHandle, name: String) -> Result<EnvOpen, String> {
    let path = folder(app, name).await?;
    tauri::async_runtime::spawn_blocking(move || {
        create_from_example(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_errors_match_the_frontend_kinds() {
        assert_eq!(
            serde_json::to_value(SaveError::from(EnvError::Changed)).unwrap(),
            serde_json::json!({ "kind": "changed" })
        );
        assert_eq!(
            serde_json::to_value(SaveError::from(EnvError::Other("no".into()))).unwrap(),
            serde_json::json!({ "kind": "error", "message": "no" })
        );
    }

    #[test]
    fn wordpress_sites_have_no_env_editor() {
        assert!(editable(SiteKind::Laravel).is_ok());
        assert!(editable(SiteKind::Php).is_ok());
        assert!(editable(SiteKind::Node).is_ok());
        assert!(editable(SiteKind::Proxy).is_err());
        assert_eq!(
            editable(SiteKind::WordPress).unwrap_err(),
            "WordPress sites keep their settings in wp-config.php."
        );
    }
}
