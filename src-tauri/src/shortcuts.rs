//! Open terminal here and Open in PhpStorm: the owner's own programs, started
//! outside the app's Job Object so they stay open when the app quits.

use crate::AppState;
use locadev_core::shortcuts::{find_phpstorm, terminal_env};
use std::path::PathBuf;
use std::process::Command;
use tauri::{AppHandle, Manager};

/// The site's folder and PHP, plus the data folders; refuses a folder that is gone.
fn site_folder(
    app: &AppHandle,
    name: &str,
) -> Result<(PathBuf, String, locadev_core::paths::DataDirs), String> {
    let state = app.state::<AppState>();
    let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    let site = sites.cfg.site(name).ok_or("there is no such site")?;
    if !site.path.is_dir() {
        return Err(format!("{} is not there any more", site.path.display()));
    }
    Ok((site.path.clone(), site.php.clone(), sites.dirs.clone()))
}

/// A `cmd.exe` window in the site's folder, with the site's PHP, the app's
/// Composer and Node on PATH.
#[tauri::command]
pub async fn open_terminal(app: AppHandle, name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (folder, php, dirs) = site_folder(&app, &name)?;
        if dirs.tool("composer").join("composer.phar").is_file()
            && !dirs.tool("composer").join("composer.bat").is_file()
        {
            locadev_core::setup::write_composer_bat(&dirs)
                .map_err(|e| format!("could not write composer.bat: {e}"))?;
        }
        if dirs
            .php(&php)
            .join(locadev_core::setup::exe_name("php"))
            .is_file()
        {
            locadev_core::setup::ensure_php_ini(&dirs, &php)
                .map_err(|e| format!("could not write php.ini for PHP {php}: {e:#}"))?;
        }
        let base = std::env::var_os("PATH").unwrap_or_default();
        let program = if cfg!(windows) {
            locadev_core::shortcuts::terminal_program(std::env::var_os("SystemRoot").as_deref())
        } else {
            PathBuf::from("x-terminal-emulator")
        };
        let mut cmd = Command::new(program);
        cmd.current_dir(&folder)
            .envs(terminal_env(&dirs, &php, &base));
        crate::open::detached(&mut cmd, true)
            .spawn()
            .map(|c| crate::usage::opened_for_owner(c.id()))
            .map_err(|e| format!("cannot open a terminal: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// PhpStorm with the site's folder as the project.
#[tauri::command]
pub async fn open_in_phpstorm(app: AppHandle, name: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (folder, _, _) = site_folder(&app, &name)?;
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let exe = find_phpstorm(
            local.as_deref().unwrap_or("".as_ref()),
            pf.as_deref().unwrap_or("".as_ref()),
        )
        .ok_or(
            "PhpStorm was not found. locaDev looks in the JetBrains Toolbox folders and in Program Files\\JetBrains.",
        )?;
        let mut cmd = Command::new(exe);
        cmd.arg(&folder);
        crate::open::detached(&mut cmd, false)
            .spawn()
            .map(|c| crate::usage::opened_for_owner(c.id()))
            .map_err(|e| format!("cannot open PhpStorm: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
