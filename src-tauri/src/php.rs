//! The PHP page: install, update and remove PHP versions, the default and
//! per-site version, and `php.ini` (design §6.14).

use crate::AppState;
use crate::commands::{read_sites, with_sites};
use crate::setup::{PHP_RELEASES, Progress, client, download};
use locadev_core::gate::Work;
use locadev_core::paths::DataDirs;
use locadev_core::phpini::{self, Extension, IniSettings};
use locadev_core::phpmgr::{PhpVersion, can_remove, can_update, newer_patch};
use locadev_core::setup::{
    ensure_php_ini, exe_name, install_phpredis, install_tool_keep, install_xdebug, phpredis_file,
    xdebug_file,
};
use locadev_core::shims;
use locadev_core::tools::{ToolSpec, php_from_releases_json, php_minors, phpredis_zip, xdebug_dll};
use locadev_core::update::Cmd;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub use crate::newsite::installed_php;

/// How long PHP's list of releases is kept before it is read again.
const LIST_KEPT: Duration = Duration::from_secs(3600);
/// How long `php.exe` may take to answer a question.
const PHP_ANSWER: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct PhpState {
    list: Mutex<Option<(Instant, String)>>,
}

#[derive(Serialize)]
pub struct PhpOverview {
    pub installed: Vec<PhpVersion>,
    /// Versions PHP's list offers that are not installed, newest first.
    pub available: Vec<String>,
    /// Why PHP's list could not be read; the installed versions still show.
    pub list_error: Option<String>,
}

#[derive(Serialize)]
pub struct IniView {
    pub path: String,
    pub settings: IniSettings,
    pub extensions: Vec<Extension>,
    /// An on site uses this version, so a change restarts its PHP.
    pub running: bool,
}

/// PHP's `releases.json`, read at most once an hour.
fn releases(app: &AppHandle, fresh: bool) -> Result<String, String> {
    let st = app.state::<PhpState>();
    let mut list = st.list.lock().unwrap_or_else(|p| p.into_inner());
    if !fresh
        && let Some((at, json)) = list.as_ref()
        && at.elapsed() < LIST_KEPT
    {
        return Ok(json.clone());
    }
    let json = client()?
        .get(PHP_RELEASES)
        .timeout(Duration::from_secs(20))
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.text())
        .map_err(|e| format!("could not read PHP's list of releases: {e}"))?;
    *list = Some((Instant::now(), json.clone()));
    Ok(json)
}

fn php_cmd(dirs: &DataDirs, minor: &str, args: &[&str]) -> Cmd {
    let dir = dirs.php(minor);
    Cmd {
        program: dir.join(exe_name("php")).to_string_lossy().into_owned(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: dir,
        // No other ini files than the one asked for.
        env: vec![("PHP_INI_SCAN_DIR".into(), String::new())],
    }
}

/// `8.4.15`, from `php.exe` itself.
fn exact_version(dirs: &DataDirs, minor: &str) -> Option<String> {
    let out = crate::update::capture_within(
        &php_cmd(dirs, minor, &["-n", "-r", "echo PHP_VERSION;"]),
        PHP_ANSWER,
    )
    .ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !v.is_empty()).then_some(v)
}

/// Refuses a version that is not installed (and so any odd text as a path).
fn installed(dirs: &DataDirs, minor: &str) -> Result<Vec<String>, String> {
    let all = installed_php(dirs);
    if all.iter().any(|v| v == minor) {
        Ok(all)
    } else {
        Err(format!("PHP {minor} is not installed"))
    }
}

/// What the PHP page shows for one installed version, without its exact
/// version and update (those need `php.exe` and the network).
fn version_row<E: locadev_core::sites::Effects>(
    sites: &locadev_core::sites::Sites<E>,
    minor: &str,
) -> PhpVersion {
    let mut users: Vec<String> = sites
        .cfg
        .sites
        .iter()
        .filter(|s| s.php == minor)
        .map(|s| s.name.clone())
        .collect();
    users.sort();
    let ini = std::fs::read_to_string(ini_path(&sites.dirs, minor)).unwrap_or_default();
    PhpVersion {
        minor: minor.to_string(),
        version: None,
        xdebug: phpini::xdebug_on(&ini),
        default: sites.cfg.settings.default_php == minor,
        sites: users,
        on_sites: sites.on_sites_using(minor),
        update: None,
    }
}

/// The installed PHP versions, newest first: the site page's picker.
#[tauri::command]
pub async fn php_versions(app: AppHandle) -> Vec<String> {
    read_sites(app, |_, sites| installed_php(&sites.dirs)).await
}

#[tauri::command]
pub async fn php_overview(app: AppHandle) -> Result<PhpOverview, String> {
    let (dirs, rows) = read_sites(app.clone(), |_, sites| {
        let rows: Vec<PhpVersion> = installed_php(&sites.dirs)
            .iter()
            .map(|m| version_row(sites, m))
            .collect();
        (sites.dirs.clone(), rows)
    })
    .await;
    tauri::async_runtime::spawn_blocking(move || {
        let list = releases(&app, false);
        let mut installed = rows;
        for v in &mut installed {
            v.version = exact_version(&dirs, &v.minor);
            if let (Some(have), Ok(json)) = (&v.version, &list)
                && let Ok(spec) = php_from_releases_json(json, &v.minor)
                && newer_patch(have, &spec.version)
            {
                v.update = Some(spec.version);
            }
        }
        let (available, list_error) =
            match list.and_then(|j| php_minors(&j).map_err(|e| e.to_string())) {
                Ok(all) => (
                    all.into_iter()
                        .filter(|m| !installed.iter().any(|v| &v.minor == m))
                        .collect(),
                    None,
                ),
                Err(e) => (Vec::new(), Some(e)),
            };
        Ok(PhpOverview {
            installed,
            available,
            list_error,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn gate_message(w: Work) -> String {
    match w {
        Work::Php => "PHP is already being installed or changed.".into(),
        other => other.busy().into(),
    }
}

/// Downloads PHP `minor` and puts it in place, keeping its `php.ini`. With
/// `check`, the swap waits under the sites lock and is refused while a site
/// runs on this version.
fn fetch_and_install(app: &AppHandle, minor: &str, check: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _pass = state.gate.begin(Work::Php).map_err(gate_message)?;
    let dirs = state
        .sites
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .dirs
        .clone();
    let json = releases(app, true)?;
    let spec = php_from_releases_json(&json, minor).map_err(|e| e.to_string())?;
    let step = format!("PHP {}", spec.version);
    let p = Progress {
        step,
        done: 0,
        total: 1,
        bytes: 0,
        size: 0,
    };
    let _ = app.emit("php-progress", p.clone());
    let bytes = download(app, &spec.url, p.clone(), "php-progress")?;
    {
        // Held through the swap, so no site turns on with this version meanwhile.
        let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        if check {
            can_update(&version_row(&sites, minor))?;
        }
        // Xdebug and phpredis fit every patch of their minor, and php.ini
        // may load them.
        install_tool_keep(
            &dirs,
            &spec,
            Some(minor),
            &bytes,
            &["php.ini", "ext/php_xdebug.dll", "ext/php_redis.dll"],
        )
        .map_err(|e| format!("{e:#}"))?;
    }
    ensure_php_ini(&dirs, minor).map_err(|e| format!("could not write php.ini: {e:#}"))?;
    let _ = app.emit("php-progress", Progress { done: 1, ..p });
    Ok(())
}

#[tauri::command]
pub async fn php_install(app: AppHandle, minor: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dirs = app
            .state::<AppState>()
            .sites
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .dirs
            .clone();
        if installed_php(&dirs).contains(&minor) {
            return Err(format!("PHP {minor} is already installed"));
        }
        let json = releases(&app, false)?;
        if !php_minors(&json)
            .map_err(|e| e.to_string())?
            .contains(&minor)
        {
            return Err(format!(
                "PHP {minor} is not in PHP's list of Windows releases"
            ));
        }
        fetch_and_install(&app, &minor, false)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn php_update(app: AppHandle, minor: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        {
            let state = app.state::<AppState>();
            let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
            installed(&sites.dirs, &minor)?;
            can_update(&version_row(&sites, &minor))?;
        }
        fetch_and_install(&app, &minor, true)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn php_remove(app: AppHandle, minor: String) -> Result<(), String> {
    let state_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = state_app.state::<AppState>();
        let _pass = state.gate.begin(Work::Php).map_err(gate_message)?;
        let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        installed(&sites.dirs, &minor)?;
        can_remove(&version_row(&sites, &minor))?;
        std::fs::remove_dir_all(sites.dirs.php(&minor))
            .map_err(|e| format!("could not remove PHP {minor}: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn php_set_default(app: AppHandle, minor: String) -> Result<(), String> {
    with_sites(app, move |s| {
        let all = installed_php(&s.dirs);
        s.set_default_php(&minor, &all).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn set_site_php(app: AppHandle, name: String, minor: String) -> Result<(), String> {
    with_sites(app, move |s| {
        let all = prepare_site_php(&s.dirs, &minor)?;
        s.set_php(&name, &minor, &all).map_err(|e| e.to_string())
    })
    .await
}

/// Checks `minor` is an installed version before it is used in a path, then
/// makes sure its php.ini exists. Returns the installed versions.
fn prepare_site_php(dirs: &DataDirs, minor: &str) -> Result<Vec<String>, String> {
    let all = installed(dirs, minor)?;
    ensure_php_ini(dirs, minor).map_err(|e| format!("could not write php.ini: {e:#}"))?;
    Ok(all)
}

fn ini_path(dirs: &DataDirs, minor: &str) -> PathBuf {
    dirs.php(minor).join("php.ini")
}

fn ext_dlls(dirs: &DataDirs, minor: &str) -> Vec<String> {
    std::fs::read_dir(dirs.php(minor).join("ext"))
        .map(|r| {
            r.flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// The extensions the PHP page lists: the DLLs in `ext`, and phpredis
/// where locaDev can download it.
fn offered_dlls(dirs: &DataDirs, minor: &str) -> Vec<String> {
    let mut dlls = ext_dlls(dirs, minor);
    if phpredis_zip(minor).is_ok() {
        // `phpini::extensions` lists a name once.
        dlls.push("php_redis.dll".into());
    }
    dlls
}

#[tauri::command]
pub async fn php_ini(app: AppHandle, minor: String) -> Result<IniView, String> {
    read_sites(app, move |_, sites| {
        installed(&sites.dirs, &minor)?;
        ensure_php_ini(&sites.dirs, &minor)
            .map_err(|e| format!("could not write php.ini: {e:#}"))?;
        let path = ini_path(&sites.dirs, &minor);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("could not read {}: {e}", path.display()))?;
        Ok(IniView {
            path: path.display().to_string(),
            settings: phpini::read_settings(&text),
            extensions: phpini::extensions(&text, &offered_dlls(&sites.dirs, &minor)),
            running: !sites.on_sites_using(&minor).is_empty(),
        })
    })
    .await
}

/// Writes `new_text` to `path`, asks PHP to load it with `check` (stdout,
/// stderr, success), and puts the old text back when PHP complains. The
/// error is PHP's own line.
pub fn apply_ini_change(
    path: &Path,
    new_text: &str,
    check: impl Fn() -> Result<(String, String, bool), String>,
) -> Result<(), String> {
    let old = std::fs::read_to_string(path)
        .map_err(|e| format!("could not read {}: {e}", path.display()))?;
    if old == new_text {
        return Ok(());
    }
    std::fs::write(path, new_text)
        .map_err(|e| format!("could not write {}: {e}", path.display()))?;
    let problem = match check() {
        Err(e) => Some(e),
        Ok((out, err, ok)) => phpini::startup_errors(&out, &err).or_else(|| {
            (!ok).then(|| {
                err.lines()
                    .find(|l| !l.trim().is_empty())
                    .map(|l| l.trim().to_string())
                    .unwrap_or_else(|| "PHP did not start with these settings".into())
            })
        }),
    };
    if let Some(p) = problem {
        let _ = std::fs::write(path, &old);
        return Err(format!(
            "PHP refused the change, so php.ini was put back: {p}"
        ));
    }
    Ok(())
}

/// Changes `minor`'s php.ini with `change`, checks it with `php -m`, and
/// restarts the version's PHP when a site runs on it.
async fn change_ini(
    app: AppHandle,
    minor: String,
    change: impl FnOnce(&str) -> Result<String, String> + Send + 'static,
) -> Result<(), String> {
    with_sites(app, move |s| {
        installed(&s.dirs, &minor)?;
        ensure_php_ini(&s.dirs, &minor).map_err(|e| format!("could not write php.ini: {e:#}"))?;
        let path = ini_path(&s.dirs, &minor);
        let old = std::fs::read_to_string(&path)
            .map_err(|e| format!("could not read {}: {e}", path.display()))?;
        let new = change(&old)?;
        let ini = path.to_string_lossy().into_owned();
        let cmd = php_cmd(&s.dirs, &minor, &["-c", &ini, "-m"]);
        apply_ini_change(&path, &new, || {
            let out = crate::update::capture_within(&cmd, PHP_ANSWER)?;
            Ok((
                String::from_utf8_lossy(&out.stdout).into_owned(),
                String::from_utf8_lossy(&out.stderr).into_owned(),
                out.status.success(),
            ))
        })?;
        s.restart_pool(&minor)
            .map(|_| ())
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn php_ini_set(
    app: AppHandle,
    minor: String,
    settings: IniSettings,
) -> Result<(), String> {
    phpini::validate(&settings)?;
    change_ini(app, minor, move |old| {
        Ok(phpini::set_settings(old, &settings))
    })
    .await
}

#[tauri::command]
pub async fn php_extension_set(
    app: AppHandle,
    minor: String,
    name: String,
    on: bool,
) -> Result<(), String> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(format!("{name} is not an extension name"));
    }
    if on && name == "redis" {
        fetch_extension(app.clone(), minor.clone(), &PHPREDIS).await?;
    }
    change_ini(app, minor, move |old| {
        Ok(phpini::set_extension(old, &name, on))
    })
    .await
}

/// An extension locaDev downloads for a PHP version when it is turned on.
struct Download {
    label: &'static str,
    file: fn(&DataDirs, &str) -> PathBuf,
    spec: fn(&str) -> anyhow::Result<ToolSpec>,
    install: fn(&DataDirs, &str, &ToolSpec, &[u8]) -> anyhow::Result<()>,
}

const XDEBUG: Download = Download {
    label: "Xdebug",
    file: xdebug_file,
    spec: xdebug_dll,
    install: install_xdebug,
};

const PHPREDIS: Download = Download {
    label: "phpredis",
    file: phpredis_file,
    spec: phpredis_zip,
    install: install_phpredis,
};

/// Puts the extension for PHP `minor` in its `ext` folder, downloading it
/// with `fetch` only when it is not there yet.
fn ensure_extension(
    ext: &Download,
    dirs: &DataDirs,
    minor: &str,
    fetch: impl Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    installed(dirs, minor)?;
    if (ext.file)(dirs, minor).is_file() {
        return Ok(());
    }
    let spec = (ext.spec)(minor).map_err(|e| e.to_string())?;
    let bytes = fetch(&spec.url)?;
    (ext.install)(dirs, minor, &spec, &bytes).map_err(|e| format!("{e:#}"))
}

/// [`ensure_extension`] from the network, with progress on the PHP page.
async fn fetch_extension(
    app: AppHandle,
    minor: String,
    ext: &'static Download,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _pass = state.gate.begin(Work::Php).map_err(gate_message)?;
        let dirs = state
            .sites
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .dirs
            .clone();
        ensure_extension(ext, &dirs, &minor, |url| {
            let p = Progress {
                step: ext.label.into(),
                done: 0,
                total: 1,
                bytes: 0,
                size: 0,
            };
            download(&app, url, p, "php-progress")
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Whether PHP `minor` loads Xdebug (the site details page).
#[tauri::command]
pub async fn php_xdebug(app: AppHandle, minor: String) -> Result<bool, String> {
    read_sites(app, move |_, sites| {
        installed(&sites.dirs, &minor)?;
        let ini = std::fs::read_to_string(ini_path(&sites.dirs, &minor)).unwrap_or_default();
        Ok(phpini::xdebug_on(&ini))
    })
    .await
}

/// The Xdebug switch: downloads Xdebug the first time, writes php.ini
/// (checked with `php -m`), and restarts the version's PHP.
#[tauri::command]
pub async fn php_set_xdebug(app: AppHandle, minor: String, on: bool) -> Result<(), String> {
    if on {
        fetch_extension(app.clone(), minor.clone(), &XDEBUG).await?;
    }
    change_ini(app, minor, move |old| Ok(phpini::set_xdebug(old, on))).await
}

/// Opens `php.ini` in Notepad, outside the app's Job Object.
#[tauri::command]
pub async fn php_ini_edit(app: AppHandle, minor: String) -> Result<(), String> {
    read_sites(app, move |_, sites| {
        installed(&sites.dirs, &minor)?;
        ensure_php_ini(&sites.dirs, &minor)
            .map_err(|e| format!("could not write php.ini: {e:#}"))?;
        let program = if cfg!(windows) {
            let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            PathBuf::from(root).join("System32").join("notepad.exe")
        } else {
            PathBuf::from("xdg-open")
        };
        let mut cmd = std::process::Command::new(program);
        cmd.arg(ini_path(&sites.dirs, &minor));
        crate::open::detached(&mut cmd, false)
            .spawn()
            .map(|c| crate::usage::opened_for_owner(c.id()))
            .map_err(|e| format!("cannot open Notepad: {e}"))
    })
    .await
}

/// Restarts `minor`'s PHP when a site runs on it, so hand edits take effect.
#[tauri::command]
pub async fn php_restart(app: AppHandle, minor: String) -> Result<(), String> {
    with_sites(app, move |s| {
        installed(&s.dirs, &minor)?;
        s.restart_pool(&minor)
            .map(|_| ())
            .map_err(|e| e.to_string())
    })
    .await
}

/// Builds the `php`/`node` shims from locaDev's source folder and puts them
/// in `bin\` (needed once after the first update to M5a; later builds make
/// them as part of the update). The build log goes out as `php-log`.
#[tauri::command]
pub async fn build_shims(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        use locadev_core::update::CmdRunner;
        let state = app.state::<AppState>();
        let dirs = state.sites.lock().unwrap_or_else(|p| p.into_inner()).dirs.clone();
        let source = dirs.source();
        if !source.join("Cargo.toml").is_file() {
            return Err(
                "locaDev's source folder is missing, so the PATH tools can't be built here. Run install.ps1 once."
                    .to_string(),
            );
        }
        let _pass = state.gate.begin(Work::Php).map_err(gate_message)?;
        let cmd = locadev_core::update::shim_build_cmd(&source);
        crate::update::Runner
            .run(&cmd, &mut |l| {
                let _ = app.emit("php-log", l.to_string());
            })
            .map_err(|e| format!("the PATH tools did not build: {e:#}"))?;
        shims::install(&dirs, &shims::built_shim(&dirs))?;
        let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        shims::write_config(&dirs, &sites.cfg)
            .map_err(|e| format!("could not write shims.json: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// At start: the shims follow a newer build, and `shims.json` the config.
pub fn refresh_shims(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (dirs, cfg) = {
        let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        (sites.dirs.clone(), sites.cfg.clone())
    };
    let built = shims::built_shim(&dirs);
    if built.is_file()
        && let Err(e) = shims::install(&dirs, &built)
    {
        crate::warn(app, format!("The PATH tools could not be updated: {e}"));
    }
    if dirs.bin().is_dir() {
        let _ = shims::write_config(&dirs, &cfg);
    }
}

/// Older installs have a php.ini without a CA bundle, so HTTPS from PHP
/// fails. Runs at start, before PHP does, so PHP reads the fixed file.
pub fn refresh_ca(app: &AppHandle, dirs: &DataDirs) {
    if let Err(e) = locadev_core::cabundle::refresh(dirs, &installed_php(dirs)) {
        crate::warn(app, format!("PHP's CA bundle could not be updated: {e:#}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ini(text: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("php.ini");
        std::fs::write(&p, text).unwrap();
        (dir, p)
    }

    fn php_84(tmp: &tempfile::TempDir) -> DataDirs {
        let dirs = DataDirs::new(tmp.path().join("data"));
        std::fs::create_dir_all(dirs.php("8.4").join("ext")).unwrap();
        std::fs::write(dirs.php("8.4").join(exe_name("php")), "").unwrap();
        dirs
    }

    /// Xdebug, but with the checksum of the test's own bytes.
    const XDEBUG_FAKE: Download = Download {
        spec: |minor| {
            Ok(ToolSpec {
                sha256: None,
                ..xdebug_dll(minor)?
            })
        },
        ..XDEBUG
    };

    #[test]
    fn a_changed_extension_download_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = php_84(&tmp);
        for ext in [&XDEBUG, &PHPREDIS] {
            let e = ensure_extension(ext, &dirs, "8.4", |_| Ok(b"evil".to_vec())).unwrap_err();
            assert!(e.contains("damaged or changed"), "{}: {e}", ext.label);
            assert!(!(ext.file)(&dirs, "8.4").exists());
        }
    }

    #[test]
    fn xdebug_is_downloaded_once() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = php_84(&tmp);
        let fetched = std::cell::RefCell::new(Vec::new());
        let fetch = |url: &str| {
            fetched.borrow_mut().push(url.to_string());
            Ok(b"dll".to_vec())
        };
        ensure_extension(&XDEBUG_FAKE, &dirs, "8.4", fetch).unwrap();
        ensure_extension(&XDEBUG_FAKE, &dirs, "8.4", fetch).unwrap();
        assert_eq!(fetched.borrow().len(), 1, "{:?}", fetched.borrow());
        assert!(fetched.borrow()[0].contains("8.4-nts-vs17-x86_64.dll"));
        assert_eq!(std::fs::read(xdebug_file(&dirs, "8.4")).unwrap(), b"dll");
    }

    #[test]
    fn xdebug_for_a_missing_or_unknown_php_fetches_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = php_84(&tmp);
        let fetch = |_: &str| -> Result<Vec<u8>, String> { panic!("fetched") };
        assert!(
            ensure_extension(&XDEBUG_FAKE, &dirs, "8.3", fetch)
                .unwrap_err()
                .contains("not installed")
        );
        assert!(ensure_extension(&XDEBUG_FAKE, &dirs, "../8.4", fetch).is_err());
    }

    #[test]
    fn a_failed_xdebug_download_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = php_84(&tmp);
        let e = ensure_extension(&XDEBUG_FAKE, &dirs, "8.4", |_| {
            Err("could not download x".into())
        })
        .unwrap_err();
        assert!(e.contains("could not download"), "{e}");
        assert!(!xdebug_file(&dirs, "8.4").exists());
    }

    #[test]
    fn site_php_checks_the_version_before_writing_anything() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = DataDirs::new(tmp.path().join("data"));
        for bad in ["7.4", "../../evil", ""] {
            let e = prepare_site_php(&dirs, bad).unwrap_err();
            assert!(e.contains("is not installed"), "{bad}: {e}");
        }
        assert!(!tmp.path().join("evil").exists());
        assert!(!dirs.php("7.4").join("php.ini").exists());
    }

    #[test]
    fn ini_change_is_undone_when_php_complains() {
        let (_d, p) = ini("old\n");
        let e = apply_ini_change(&p, "new\n", || {
            Ok((
                "[PHP Modules]\n".into(),
                "PHP Warning:  PHP Startup: Unable to load dynamic library 'nope'\n".into(),
                true,
            ))
        })
        .unwrap_err();
        assert!(e.contains("Unable to load dynamic library 'nope'"), "{e}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "old\n");
    }

    #[test]
    fn ini_change_is_undone_when_php_fails_or_cannot_run() {
        let (_d, p) = ini("old\n");
        let e = apply_ini_change(&p, "new\n", || {
            Ok((String::new(), "\nFatal: x\n".into(), false))
        })
        .unwrap_err();
        assert!(e.ends_with("Fatal: x"), "{e}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "old\n");
        let e = apply_ini_change(&p, "new\n", || Err("php.exe did not answer".into())).unwrap_err();
        assert!(e.contains("did not answer"), "{e}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "old\n");
    }

    #[test]
    fn ini_change_stays_when_php_is_happy() {
        let (_d, p) = ini("old\n");
        apply_ini_change(&p, "new\n", || {
            Ok(("[PHP Modules]\ncore\n".into(), String::new(), true))
        })
        .unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "new\n");
    }

    #[test]
    fn redis_is_offered_before_its_dll_is_there() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = php_84(&tmp);
        std::fs::write(dirs.php("8.4").join("ext").join("php_gd.dll"), "").unwrap();
        let names = |dirs: &DataDirs, minor: &str| -> Vec<String> {
            phpini::extensions("", &offered_dlls(dirs, minor))
                .into_iter()
                .map(|e| e.name)
                .collect()
        };
        assert_eq!(names(&dirs, "8.4"), ["gd", "redis"]);
        std::fs::write(locadev_core::setup::phpredis_file(&dirs, "8.4"), "").unwrap();
        assert_eq!(names(&dirs, "8.4"), ["gd", "redis"], "once");
        assert!(names(&dirs, "7.4").is_empty(), "no phpredis for it");
    }
}
