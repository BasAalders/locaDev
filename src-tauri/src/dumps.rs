//! The Dumps page and "Send dumps to locaDev" (M7 design §4): the first
//! turn-on installs VarDumper with Composer into `tools\dumps`, then the
//! site's nginx block sends `dump()` to the dump server.

use crate::AppState;
use crate::commands::{read_sites, with_sites};
use locadev_core::devscript::{Program, tool_spec};
use locadev_core::dumps::{self, Dump};
use locadev_core::gate::Work;
use locadev_core::paths::DataDirs;
use locadev_core::services::newest_php;
use locadev_core::supervisor::ProcSpec;
use tauri::{AppHandle, Manager};

/// The Composer run that installs VarDumper into `tools\dumps`, with the
/// newest PHP; refused while Composer or PHP is missing.
pub fn install_spec(dirs: &DataDirs, base_path: &std::ffi::OsStr) -> Result<ProcSpec, String> {
    if !dirs.tool("composer").join("composer.phar").is_file() {
        return Err("Composer is not installed yet. Run Setup from the Sites page first.".into());
    }
    let php =
        newest_php(dirs).ok_or("Dumps need PHP. Install a PHP version on the PHP page first.")?;
    Ok(tool_spec(
        dirs,
        &php,
        Program::Composer,
        &dumps::install_args(),
        &dumps::dir(dirs),
        &dirs.logs().join("dumps-install.log"),
        &[],
        base_path,
    ))
}

/// Installs VarDumper once (Composer, under the PHP gate). The error ends
/// with the last lines of Composer's output.
fn ensure_installed(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let dirs = state
        .sites
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .dirs
        .clone();
    if dumps::ready(&dirs) {
        return Ok(());
    }
    let _pass = state
        .gate
        .begin(Work::Php)
        .map_err(|w| w.busy().to_string())?;
    let spec = install_spec(&dirs, &std::env::var_os("PATH").unwrap_or_default())?;
    std::fs::create_dir_all(&spec.cwd)
        .map_err(|e| format!("cannot make {}: {e}", spec.cwd.display()))?;
    let _ = std::fs::write(&spec.log, "");
    let never = std::sync::atomic::AtomicBool::new(false);
    if let Err(e) = locadev_core::spawn::run_to_end(&spec, &never) {
        let why = match e {
            locadev_core::spawn::RunError::Failed(w) => w,
            locadev_core::spawn::RunError::Cancelled => "it was stopped".into(),
        };
        let tail = crate::effects::last_lines(&spec.log, 3).join("\n");
        return Err(format!(
            "Composer could not install VarDumper ({why}):\n{tail}"
        ));
    }
    if !dumps::ready(&dirs) {
        return Err("Composer finished, but VarDumper is not in tools\\dumps.".into());
    }
    Ok(())
}

/// "Send dumps to locaDev": the first turn-on installs VarDumper; an on
/// site restarts with the new nginx block.
#[tauri::command]
pub async fn set_site_dumps(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    if on {
        let a = app.clone();
        tauri::async_runtime::spawn_blocking(move || ensure_installed(&a))
            .await
            .map_err(|e| e.to_string())??;
    }
    with_sites(app, move |s| {
        s.set_dumps(&name, on).map_err(|e| e.to_string())
    })
    .await
}

/// The last read of dumps.jsonl: the page polls, the file rarely changes.
static CACHE: std::sync::Mutex<Option<dumps::Cache>> = std::sync::Mutex::new(None);

/// The Dumps page: the last dumps, newest first.
#[tauri::command]
pub async fn dumps_list(app: AppHandle) -> Result<Vec<Dump>, String> {
    let (file, sites) = read_sites(app, |_, s| {
        let sites: Vec<(String, std::path::PathBuf)> = s
            .cfg
            .sites
            .iter()
            .map(|x| (x.name.clone(), x.path.clone()))
            .collect();
        (dumps::log_file(&s.dirs), sites)
    })
    .await;
    tauri::async_runtime::spawn_blocking(move || {
        let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
        cache
            .get_or_insert_with(dumps::Cache::default)
            .load(&file, &sites)
            .map_err(|e| format!("could not read the dumps: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Clear on the Dumps page: empties the file.
#[tauri::command]
pub async fn dumps_clear(app: AppHandle) -> Result<(), String> {
    read_sites(app, |_, s| {
        let file = dumps::log_file(&s.dirs);
        match std::fs::write(&file, "") {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("could not clear the dumps: {e}")),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs_with(tmp: &tempfile::TempDir, composer: bool, php: bool) -> DataDirs {
        let d = DataDirs::new(tmp.path().join("data"));
        if composer {
            std::fs::create_dir_all(d.tool("composer")).unwrap();
            std::fs::write(d.tool("composer").join("composer.phar"), "").unwrap();
        }
        if php {
            std::fs::create_dir_all(d.php("8.4")).unwrap();
            std::fs::write(d.php("8.4").join(locadev_core::setup::exe_name("php")), "").unwrap();
        }
        d
    }

    #[test]
    fn var_dumper_is_installed_with_composer_into_its_own_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let d = dirs_with(&tmp, true, true);
        let s = install_spec(&d, std::ffi::OsStr::new("")).unwrap();
        assert_eq!(
            s.exe,
            d.php("8.4").join(locadev_core::setup::exe_name("php"))
        );
        assert!(s.args[0].ends_with("composer.phar"), "{:?}", s.args);
        assert_eq!(&s.args[1..], dumps::install_args().as_slice());
        assert_eq!(s.cwd, dumps::dir(&d));
        assert!(s.log.starts_with(d.logs()));
    }

    #[test]
    fn the_install_needs_composer_and_php() {
        let tmp = tempfile::tempdir().unwrap();
        let e = install_spec(&dirs_with(&tmp, false, true), std::ffi::OsStr::new("")).unwrap_err();
        assert!(e.contains("Composer"), "{e}");
        let tmp = tempfile::tempdir().unwrap();
        let e = install_spec(&dirs_with(&tmp, true, false), std::ffi::OsStr::new("")).unwrap_err();
        assert!(e.contains("PHP"), "{e}");
    }
}
