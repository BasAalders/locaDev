//! The Install button: `composer install` / `npm install` in a site's folder,
//! once at a time per site, with its output in the site's `install.log`.

use crate::AppState;
use crate::commands::InstallView;
use locadev_core::config::Site;
use locadev_core::devscript::{Install, install_spec};
use locadev_core::paths::DataDirs;
use locadev_core::spawn::quiet;
use serde::Serialize;
use std::collections::BTreeMap;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

pub type Installs = Mutex<BTreeMap<String, InstallView>>;

#[derive(Serialize, Clone)]
struct Done {
    name: String,
    which: Install,
    ok: bool,
}

/// Marks an install as running; refuses a second one for the same site.
pub fn begin(installs: &Installs, site: &str, which: Install) -> Result<(), String> {
    let mut all = installs.lock().unwrap();
    if all.get(site).is_some_and(|v| v.running) {
        return Err(format!("an install is already running for {site}"));
    }
    all.insert(
        site.to_string(),
        InstallView {
            which,
            running: true,
            ok: None,
        },
    );
    Ok(())
}

/// Runs the install to the end (blocking), then records and announces how it went.
pub fn run(app: &AppHandle, dirs: DataDirs, site: Site, which: Install) {
    let ok = run_install(&dirs, &site, which).is_ok();
    let state = app.state::<AppState>();
    state.installs.lock().unwrap().insert(
        site.name.clone(),
        InstallView {
            which,
            running: false,
            ok: Some(ok),
        },
    );
    let _ = app.emit(
        "site-install-done",
        Done {
            name: site.name,
            which,
            ok,
        },
    );
}

fn run_install(dirs: &DataDirs, site: &Site, which: Install) -> Result<(), String> {
    let base_path = std::env::var_os("PATH").unwrap_or_default();
    let spec = install_spec(dirs, site, which, &base_path);
    let log = &spec.log;
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let out = std::fs::File::create(log).map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&spec.exe);
    cmd.args(&spec.args)
        .current_dir(&spec.cwd)
        .envs(spec.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    let status = quiet(&mut cmd).status();
    let note = match &status {
        Ok(s) if s.success() => return Ok(()),
        Ok(s) => format!("\nlocaDev: the install stopped with {s}\n"),
        Err(e) => format!("\nlocaDev: cannot start {}: {e}\n", spec.exe.display()),
    };
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(log) {
        let _ = f.write_all(note.as_bytes());
    }
    Err(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_install_for_the_same_site_is_refused() {
        let installs = Installs::default();
        begin(&installs, "shop", Install::Composer).unwrap();
        let err = begin(&installs, "shop", Install::Npm).unwrap_err();
        assert_eq!(err, "an install is already running for shop");
        begin(&installs, "blog", Install::Npm).unwrap();
        installs.lock().unwrap().get_mut("shop").unwrap().running = false;
        begin(&installs, "shop", Install::Npm).unwrap();
    }
}
