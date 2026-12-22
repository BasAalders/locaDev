//! WordPress sites (M6b): the details card's view, Bring in a database,
//! Put the old database back, and Fix address. The steps and their commands
//! live in `locadev_core::wpimport`; this runs them with the site's PHP and
//! WP-CLI (inside the Job Object), one at a time behind the gate.

use crate::AppState;
use locadev_core::config::{Site, SiteKind};
use locadev_core::devscript::tool_spec;
use locadev_core::gate::{Gate, Pass, Work};
use locadev_core::newsite::{Cmd, StepState};
use locadev_core::paths::DataDirs;
use locadev_core::services::Service;
use locadev_core::sites::Holder;
use locadev_core::spawn::{RunError, run_to_end};
use locadev_core::wpconfig::{self, AddressFix, WpConfig, WpDb};
use locadev_core::wpimport::{self, ImportPlan, ImportStep};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use tauri::{AppHandle, Emitter, Manager};

/// The last failed Bring in per site, while it can be put back (not on disk).
pub type Restores = Mutex<BTreeMap<String, RestoreView>>;

/// The last Bring in that failed after Load, or a Fix address that failed
/// after the backup copy: what can be put back.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct RestoreView {
    /// The database backup; `None` when only `wp-config.php` goes back.
    pub sql: Option<String>,
    pub config: Option<String>,
    /// An import step's id, or `fix-address`.
    pub failed_step: String,
    /// What happened, in a plain sentence or two.
    pub message: String,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct WpView {
    pub database: Option<String>,
    pub remote_host: Option<String>,
    pub admin_url: String,
    pub address_fixes: Vec<AddressFix>,
    pub has_config: bool,
    pub restore: Option<RestoreView>,
}

/// `None` for sites that are not WordPress.
pub fn wp_view(site: &Site, restore: Option<RestoreView>) -> Option<WpView> {
    if site.kind() != SiteKind::WordPress {
        return None;
    }
    let cfg = wpconfig::read(&site.path);
    let (database, remote_host) = match cfg.as_ref().and_then(wpconfig::db) {
        Some(WpDb::Local(d)) => (Some(d.database), None),
        Some(WpDb::Remote(h)) => (None, Some(h)),
        None => (None, None),
    };
    Some(WpView {
        database,
        remote_host,
        admin_url: format!("https://{}.bas/wp-admin/", site.name),
        address_fixes: cfg
            .as_ref()
            .map(|c| wpconfig::address_fixes(c, &site.name))
            .unwrap_or_default(),
        has_config: cfg.is_some(),
        restore,
    })
}

/// Runs WP-CLI commands and copies files; faked in tests.
pub trait WpRunner {
    fn run(&mut self, cmd: &Cmd) -> Result<(), RunError>;
    fn copy(&mut self, from: &Path, to: &Path) -> std::io::Result<()>;
}

/// One Bring in: everything checked, the backup paths chosen.
pub struct BringIn<'a> {
    pub site: &'a str,
    pub folder: &'a Path,
    pub cfg: &'a WpConfig,
    pub plan: &'a ImportPlan,
    pub file: &'a Path,
    pub sql_backup: &'a Path,
    pub config_backup: &'a Path,
}

#[derive(Debug)]
pub struct Failure {
    pub message: String,
    /// Offered when the database was touched (Load or later).
    pub restore: Option<RestoreView>,
}

fn message(e: RunError) -> String {
    match e {
        RunError::Failed(m) => m,
        RunError::Cancelled => "Cancelled.".into(),
    }
}

fn path_text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Runs the plan's steps in order and stops at the first that fails.
/// `wp-config.php` is copied to `config_backup` before Fix wp-config.php.
pub fn bring_in(
    r: &mut impl WpRunner,
    b: &BringIn,
    mut on: impl FnMut(ImportStep, StepState),
) -> Result<(), Failure> {
    let mut config_copied = false;
    let mut loading = false;
    for step in wpimport::steps(b.plan) {
        on(step, StepState::Running);
        loading |= step == ImportStep::Load;
        let result = (|| {
            if step == ImportStep::FixConfig {
                r.copy(&b.folder.join("wp-config.php"), b.config_backup)
                    .map_err(|e| format!("could not copy wp-config.php to the backups: {e}"))?;
                config_copied = true;
            }
            let cmds = wpimport::cmds(step, b.plan, b.cfg, b.site, b.folder, b.file, b.sql_backup);
            cmds.iter().try_for_each(|c| r.run(c)).map_err(message)
        })();
        if let Err(message) = result {
            on(step, StepState::Failed);
            let with_config = if config_copied {
                ", with the old wp-config.php"
            } else {
                ""
            };
            let note = if step == ImportStep::Flush {
                "The data is already in: only clearing the caches failed. You can keep it, or put the old database back.".to_string()
            } else {
                format!("The database was changed. You can put the old one back{with_config}.")
            };
            let restore = loading.then(|| RestoreView {
                sql: Some(path_text(b.sql_backup)),
                config: config_copied.then(|| path_text(b.config_backup)),
                failed_step: step.id().into(),
                message: note,
            });
            return Err(Failure { message, restore });
        }
        on(step, StepState::Done);
    }
    Ok(())
}

/// Puts the backups back: `wp-config.php` first (its database settings are
/// the ones the backup was made with), then the database.
pub fn restore(r: &mut impl WpRunner, folder: &Path, v: &RestoreView) -> Result<(), String> {
    if let Some(config) = &v.config {
        r.copy(Path::new(config), &folder.join("wp-config.php"))
            .map_err(|e| format!("could not put wp-config.php back: {e}"))?;
    }
    let wp = |args: &[&str]| Cmd {
        program: locadev_core::devscript::Program::Wp,
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: folder.to_path_buf(),
        env: Vec::new(),
        log_args: None,
    };
    let Some(sql) = &v.sql else {
        return Ok(());
    };
    for c in [wp(&["db", "reset", "--yes"]), wp(&["db", "import", sql])] {
        r.run(&c).map_err(message)?;
    }
    Ok(())
}

/// The address fixes without an import, after a backup copy of `wp-config.php`.
/// A failure after the copy offers that copy back.
pub fn fix_address(
    r: &mut impl WpRunner,
    folder: &Path,
    cfg: &WpConfig,
    site: &str,
    backup: &Path,
) -> Result<(), Failure> {
    let plain = |message: String| Failure {
        message,
        restore: None,
    };
    let cmds = wpimport::fix_cmds(cfg, site, folder);
    if cmds.is_empty() {
        return Err(plain(format!(
            "wp-config.php already uses https://{site}.bas."
        )));
    }
    r.copy(&folder.join("wp-config.php"), backup)
        .map_err(|e| plain(format!("could not copy wp-config.php to the backups: {e}")))?;
    cmds.iter().try_for_each(|c| r.run(c)).map_err(|e| Failure {
        message: message(e),
        restore: Some(RestoreView {
            sql: None,
            config: Some(path_text(backup)),
            failed_step: "fix-address".into(),
            message: "wp-config.php may be partly changed. You can put the old one back.".into(),
        }),
    })
}

/// Takes the gate for an import, or says what holds it.
pub fn begin(gate: &std::sync::Arc<Gate>) -> Result<Pass, String> {
    gate.begin(Work::Import).map_err(|w| w.busy().to_string())
}

/// Bring in takes `.sql` files only: WP-CLI hands the file to the MariaDB
/// client, which does not unpack `.gz`.
pub fn check_file(file: &Path) -> Result<(), String> {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name.ends_with(".gz") {
        return Err("Choose a .sql file. A .gz file must be unpacked first.".into());
    }
    if !file.is_absolute() || !name.ends_with(".sql") {
        return Err("Choose a .sql file.".into());
    }
    if !file.is_file() {
        return Err(format!("{} is not there.", file.display()));
    }
    Ok(())
}

/// `YYYYMMDD-HHMMSS`.
pub fn stamp(y: u16, mo: u16, d: u16, h: u16, mi: u16, s: u16) -> String {
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

fn now_stamp() -> String {
    let (y, mo, d, h, mi, s) = crate::sys::clock::local_now();
    stamp(y, mo, d, h, mi, s)
}

// ---- The app's side ----

/// WP-CLI with the site's PHP, its output in `<site logs>\import.log`.
struct RealWp {
    dirs: DataDirs,
    php: String,
    log: PathBuf,
    base_path: OsString,
    cancel: AtomicBool,
}

impl RealWp {
    fn new(dirs: &DataDirs, site: &Site) -> RealWp {
        RealWp {
            dirs: dirs.clone(),
            php: site.php.clone(),
            log: dirs.site_logs(&site.name).join("import.log"),
            base_path: std::env::var_os("PATH").unwrap_or_default(),
            cancel: AtomicBool::new(false),
        }
    }

    fn note(&self, text: &str) {
        use std::io::Write;
        if let Some(dir) = self.log.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
        {
            let _ = writeln!(f, "{text}");
        }
    }
}

impl WpRunner for RealWp {
    fn run(&mut self, cmd: &Cmd) -> Result<(), RunError> {
        let spec = tool_spec(
            &self.dirs,
            &self.php,
            cmd.program,
            &cmd.args,
            &cmd.cwd,
            &self.log,
            &cmd.env,
            &self.base_path,
        );
        let shown = cmd.log_args.as_ref().unwrap_or(&cmd.args);
        self.note(&format!("> wp {}", shown.join(" ")));
        run_to_end(&spec, &self.cancel)
    }

    fn copy(&mut self, from: &Path, to: &Path) -> std::io::Result<()> {
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        self.note(&format!("> copy {} {}", from.display(), to.display()));
        std::fs::copy(from, to).map(|_| ())
    }
}

/// Lets go of MariaDB when dropped, also when the work panics.
struct MariaDbHold<'a> {
    app: &'a AppHandle,
}

impl Drop for MariaDbHold<'_> {
    fn drop(&mut self) {
        let state = self.app.state::<AppState>();
        let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        sites.release(Service::MariaDb, Holder::Import);
    }
}

/// Starts MariaDB if needed, holds it, and makes the site's database and user.
fn hold_mariadb<'a>(app: &'a AppHandle, cfg: &WpConfig) -> Result<MariaDbHold<'a>, String> {
    let db = match wpconfig::db(cfg) {
        Some(WpDb::Local(db)) => db,
        Some(WpDb::Remote(host)) => {
            return Err(format!(
                "This site's database is on {host}, not on this PC. Bring in works only with a local database."
            ));
        }
        None => return Err("wp-config.php does not name a database (DB_NAME).".into()),
    };
    let state = app.state::<AppState>();
    let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    sites.hold(Service::MariaDb, Holder::Import)?;
    use locadev_core::sites::Effects;
    if let Err(e) = sites.effects.ensure_database(&db) {
        // Under the sites lock: not through MariaDbHold, which takes it.
        sites.release(Service::MariaDb, Holder::Import);
        return Err(format!(
            "the database {} could not be made: {e}",
            db.database
        ));
    }
    drop(sites);
    Ok(MariaDbHold { app })
}

/// The site, its data folders, and its `wp-config.php`.
fn wp_site(app: &AppHandle, name: &str) -> Result<(DataDirs, Site, WpConfig), String> {
    let state = app.state::<AppState>();
    let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    let site = sites
        .cfg
        .site(name)
        .cloned()
        .ok_or("there is no such site")?;
    if site.kind() != SiteKind::WordPress {
        return Err(format!("{name} is not a WordPress site."));
    }
    let cfg = wpconfig::read(&site.path).ok_or("This site has no wp-config.php.")?;
    Ok((sites.dirs.clone(), site, cfg))
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct ImportPreview {
    /// The address in the file (`home`, else `siteurl`).
    pub old: Option<String>,
    pub new: String,
    pub database: String,
    pub address_fixes: Vec<AddressFix>,
}

fn preview(app: &AppHandle, name: &str, file: &Path) -> Result<ImportPreview, String> {
    check_file(file)?;
    let (_, site, cfg) = wp_site(app, name)?;
    let scan = std::fs::File::open(file)
        .and_then(|f| wpimport::scan_sql(std::io::BufReader::new(f)))
        .map_err(|e| format!("{} could not be read: {e}", file.display()))?;
    wpimport::check(&cfg, &scan, &site.name)?;
    let database = match wpconfig::db(&cfg) {
        Some(WpDb::Local(d)) => d.database,
        _ => String::new(),
    };
    Ok(ImportPreview {
        old: scan
            .home
            .or(scan.siteurl)
            .map(|o| wpimport::normalize_old(&o)),
        new: format!("https://{}.bas", site.name),
        database,
        address_fixes: wpconfig::address_fixes(&cfg, &site.name),
    })
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn wp_import_preview(
    app: AppHandle,
    name: String,
    file: String,
) -> Result<ImportPreview, String> {
    blocking(move || preview(&app, &name, Path::new(&file))).await?
}

#[derive(Serialize, Clone)]
struct ImportEvent {
    step: ImportStep,
    state: StepState,
}

#[tauri::command]
pub async fn wp_bring_in(
    app: AppHandle,
    name: String,
    file: String,
    old: String,
    fix_config: bool,
) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _pass = begin(&state.gate)?;
        let file = PathBuf::from(file);
        // The same checks as the preview, again: the file or wp-config.php may have changed.
        preview(&app, &name, &file)?;
        let old = wpimport::normalize_old(&old);
        wpimport::check_old(&old)?;
        let (dirs, site, cfg) = wp_site(&app, &name)?;
        let fixes = wpconfig::address_fixes(&cfg, &site.name);
        let plan = ImportPlan {
            old,
            new: format!("https://{}.bas", site.name),
            fix_config: fix_config && !fixes.is_empty(),
        };
        let _hold = hold_mariadb(&app, &cfg)?;
        let backups = dirs.backups();
        std::fs::create_dir_all(&backups)
            .map_err(|e| format!("cannot make {}: {e}", backups.display()))?;
        let (sql, config) = wpimport::backup_names(&site.name, &now_stamp());
        let (sql_backup, config_backup) = (backups.join(sql), backups.join(config));
        let mut runner = RealWp::new(&dirs, &site);
        runner.note(&format!("locaDev: bringing in {}", file.display()));
        let job = BringIn {
            site: &site.name,
            folder: &site.path,
            cfg: &cfg,
            plan: &plan,
            file: &file,
            sql_backup: &sql_backup,
            config_backup: &config_backup,
        };
        let r = bring_in(&mut runner, &job, |step, st| {
            let _ = app.emit("wp-import", ImportEvent { step, state: st });
        });
        let mut restores = state.wp_restores.lock().unwrap_or_else(|p| p.into_inner());
        match r {
            Ok(()) => {
                restores.remove(&site.name);
                Ok(())
            }
            Err(f) => {
                runner.note(&format!("locaDev: {}", f.message));
                // A failure before Load touched nothing: an earlier offer stays.
                if let Some(v) = f.restore {
                    restores.insert(site.name.clone(), v);
                }
                Err(f.message)
            }
        }
    })
    .await?
}

#[tauri::command]
pub async fn wp_restore(app: AppHandle, name: String) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _pass = begin(&state.gate)?;
        let view = state
            .wp_restores
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&name)
            .cloned()
            .ok_or("There is nothing to put back.")?;
        let (dirs, site, _) = wp_site(&app, &name)?;
        let mut runner = RealWp::new(&dirs, &site);
        runner.note("locaDev: putting the old database back");
        if let Some(c) = &view.config {
            runner
                .copy(Path::new(c), &site.path.join("wp-config.php"))
                .map_err(|e| format!("could not put wp-config.php back: {e}"))?;
        }
        if view.sql.is_some() {
            // Hold with the restored wp-config.php's database.
            let cfg = wpconfig::read(&site.path).ok_or("This site has no wp-config.php.")?;
            let _hold = hold_mariadb(&app, &cfg)?;
            let db_only = RestoreView {
                config: None,
                ..view
            };
            restore(&mut runner, &site.path, &db_only)?;
        }
        state
            .wp_restores
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&name);
        Ok(())
    })
    .await?
}

#[tauri::command]
pub fn wp_restore_dismiss(app: AppHandle, name: String) {
    app.state::<AppState>()
        .wp_restores
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&name);
}

/// Opens the site's wp-admin in the browser.
#[tauri::command]
pub async fn open_wp_admin(app: AppHandle, name: String) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        crate::open::open(&format!("https://{}.bas/wp-admin/", site.name))
    })
    .await?
}

#[tauri::command]
pub async fn wp_fix_address(app: AppHandle, name: String) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _pass = begin(&state.gate)?;
        let (dirs, site, cfg) = wp_site(&app, &name)?;
        let backups = dirs.backups();
        let (_, config) = wpimport::backup_names(&site.name, &now_stamp());
        std::fs::create_dir_all(&backups)
            .map_err(|e| format!("cannot make {}: {e}", backups.display()))?;
        let mut runner = RealWp::new(&dirs, &site);
        let r = fix_address(
            &mut runner,
            &site.path,
            &cfg,
            &site.name,
            &backups.join(config),
        );
        let mut restores = state.wp_restores.lock().unwrap_or_else(|p| p.into_inner());
        match r {
            Ok(()) => Ok(()),
            Err(f) => {
                runner.note(&format!("locaDev: {}", f.message));
                if let Some(v) = f.restore {
                    restores.insert(site.name.clone(), v);
                }
                Err(f.message)
            }
        }
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use locadev_core::gate::{Gate, Work};
    use locadev_core::newsite::Cmd;
    use locadev_core::spawn::RunError;
    use locadev_core::wpimport::ImportPlan;
    use std::path::Path;

    fn site(p: &std::path::Path, kind: SiteKind) -> Site {
        let mut s = Site::new("blog".into(), p.to_path_buf(), "8.4".into());
        s.kind = Some(kind);
        s
    }

    #[test]
    fn wp_view_reads_wp_config() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(wp_view(&site(dir.path(), SiteKind::Php), None), None);
        let v = wp_view(&site(dir.path(), SiteKind::WordPress), None).unwrap();
        assert!(!v.has_config && v.database.is_none() && v.address_fixes.is_empty());
        assert_eq!(v.admin_url, "https://blog.bas/wp-admin/");
        std::fs::write(
            dir.path().join("wp-config.php"),
            "<?php define('DB_NAME','blog'); define('WP_HOME','https://www.myblog.nl');",
        )
        .unwrap();
        let v = wp_view(&site(dir.path(), SiteKind::WordPress), None).unwrap();
        assert!(v.has_config);
        assert_eq!(v.database.as_deref(), Some("blog"));
        assert_eq!(v.address_fixes.len(), 1);
        std::fs::write(
            dir.path().join("wp-config.php"),
            "<?php define('DB_NAME','blog'); define('DB_HOST','db.example.com');",
        )
        .unwrap();
        let v = wp_view(&site(dir.path(), SiteKind::WordPress), None).unwrap();
        assert_eq!(v.database, None);
        assert_eq!(v.remote_host.as_deref(), Some("db.example.com"));
    }

    // ---- Bring in, Put back, Fix address (with a fake runner) ----

    #[derive(Default)]
    struct FakeWp {
        calls: Vec<String>,
        fail_on: Option<&'static str>,
    }

    impl WpRunner for FakeWp {
        fn run(&mut self, cmd: &Cmd) -> Result<(), RunError> {
            let words = cmd.args.join(" ");
            self.calls.push(format!("wp {words}"));
            if self.fail_on.is_some_and(|w| words.starts_with(w)) {
                return Err(RunError::Failed(format!("{words} failed")));
            }
            Ok(())
        }
        fn copy(&mut self, from: &Path, to: &Path) -> std::io::Result<()> {
            self.calls.push(format!(
                "copy {} {}",
                from.file_name().unwrap().to_string_lossy(),
                to.file_name().unwrap().to_string_lossy()
            ));
            Ok(())
        }
    }

    const CONFIG: &str =
        "<?php define('DB_NAME','blog'); define('WP_HOME','https://www.myblog.nl');";

    fn plan(fix: bool) -> ImportPlan {
        ImportPlan {
            old: "https://www.myblog.nl".into(),
            new: "https://blog.bas".into(),
            fix_config: fix,
        }
    }

    fn go(fx: &mut FakeWp, fix: bool) -> (Result<(), Failure>, Vec<String>) {
        let cfg = locadev_core::wpconfig::parse(CONFIG);
        let p = plan(fix);
        let job = BringIn {
            site: "blog",
            folder: Path::new("/s/blog"),
            cfg: &cfg,
            plan: &p,
            file: Path::new("/d/export.sql"),
            sql_backup: Path::new("/data/backups/blog-1.sql"),
            config_backup: Path::new("/data/backups/blog-wp-config-1.php"),
        };
        let mut states = Vec::new();
        let r = bring_in(fx, &job, |step, state| {
            states.push(format!("{} {state:?}", step.id()))
        });
        (r, states)
    }

    #[test]
    fn config_backup_copied_before_fix() {
        let mut fx = FakeWp::default();
        let (r, states) = go(&mut fx, true);
        assert!(r.is_ok());
        let c = &fx.calls;
        assert_eq!(c[0], "wp db export /data/backups/blog-1.sql");
        let copy = c
            .iter()
            .position(|x| x == "copy wp-config.php blog-wp-config-1.php")
            .unwrap();
        let set = c
            .iter()
            .position(|x| x.starts_with("wp config set"))
            .unwrap();
        assert!(copy < set, "{c:?}");
        assert!(states.contains(&"fix-config Done".to_string()));
        assert_eq!(states.last().unwrap(), "flush Done");

        // No fix: no copy.
        let mut fx = FakeWp::default();
        go(&mut fx, false).0.unwrap();
        assert!(!fx.calls.iter().any(|x| x.starts_with("copy")));
    }

    #[test]
    fn failure_after_load_offers_restore_with_both_backups() {
        let mut fx = FakeWp {
            fail_on: Some("search-replace"),
            ..FakeWp::default()
        };
        let (r, states) = go(&mut fx, true);
        let f = r.unwrap_err();
        assert!(f.message.contains("search-replace"), "{}", f.message);
        assert_eq!(
            f.restore,
            Some(RestoreView {
                sql: Some("/data/backups/blog-1.sql".into()),
                config: Some("/data/backups/blog-wp-config-1.php".into()),
                failed_step: "change-address".into(),
                message: "The database was changed. You can put the old one back, with the old wp-config.php.".into(),
            })
        );
        assert!(states.contains(&"change-address Failed".to_string()));
        assert!(!fx.calls.iter().any(|x| x.contains("flush")));

        let mut fx = FakeWp {
            fail_on: Some("db import"),
            ..FakeWp::default()
        };
        let f = go(&mut fx, false).0.unwrap_err();
        let v = f.restore.unwrap();
        assert_eq!(v.failed_step, "load");
        assert_eq!(v.config, None);
    }

    #[test]
    fn failure_before_load_offers_no_restore() {
        let mut fx = FakeWp {
            fail_on: Some("db export"),
            ..FakeWp::default()
        };
        let f = go(&mut fx, true).0.unwrap_err();
        assert_eq!(f.restore, None);
        assert!(!fx.calls.iter().any(|x| x.starts_with("copy")));
        let mut fx = FakeWp {
            fail_on: Some("config set"),
            ..FakeWp::default()
        };
        let f = go(&mut fx, true).0.unwrap_err();
        assert_eq!(f.restore, None);
        assert!(!fx.calls.iter().any(|x| x.starts_with("wp db reset")));
    }

    #[test]
    fn restore_imports_the_backup_and_copies_the_config_back() {
        let mut fx = FakeWp::default();
        let v = RestoreView {
            sql: Some("/data/backups/blog-1.sql".into()),
            config: Some("/data/backups/blog-wp-config-1.php".into()),
            failed_step: "change-address".into(),
            message: String::new(),
        };
        restore(&mut fx, Path::new("/s/blog"), &v).unwrap();
        assert_eq!(
            fx.calls,
            [
                "copy blog-wp-config-1.php wp-config.php",
                "wp db reset --yes",
                "wp db import /data/backups/blog-1.sql",
            ]
        );
        let mut fx = FakeWp {
            fail_on: Some("db import"),
            ..FakeWp::default()
        };
        let no_config = RestoreView { config: None, ..v };
        let e = restore(&mut fx, Path::new("/s/blog"), &no_config).unwrap_err();
        assert!(e.contains("db import"), "{e}");
        assert!(!fx.calls.iter().any(|x| x.starts_with("copy")));
    }

    #[test]
    fn fix_address_copies_then_fixes() {
        let cfg = locadev_core::wpconfig::parse(CONFIG);
        let mut fx = FakeWp::default();
        fix_address(
            &mut fx,
            Path::new("/s/blog"),
            &cfg,
            "blog",
            Path::new("/b/blog-wp-config-1.php"),
        )
        .unwrap();
        assert_eq!(
            fx.calls,
            [
                "copy wp-config.php blog-wp-config-1.php",
                "wp config set WP_HOME https://blog.bas"
            ]
        );
        let fine = locadev_core::wpconfig::parse("<?php define('DB_NAME','blog');");
        let mut fx = FakeWp::default();
        let e = fix_address(
            &mut fx,
            Path::new("/s/blog"),
            &fine,
            "blog",
            Path::new("/b/x.php"),
        )
        .unwrap_err();
        assert_eq!(e.message, "wp-config.php already uses https://blog.bas.");
        assert_eq!(e.restore, None);
        assert!(fx.calls.is_empty());
    }

    #[test]
    fn fix_address_failure_offers_config_restore() {
        let cfg = locadev_core::wpconfig::parse(CONFIG);
        let mut fx = FakeWp {
            fail_on: Some("config set"),
            ..FakeWp::default()
        };
        let f = fix_address(
            &mut fx,
            Path::new("/s/blog"),
            &cfg,
            "blog",
            Path::new("/b/blog-wp-config-1.php"),
        )
        .unwrap_err();
        assert!(f.message.contains("config set"), "{}", f.message);
        assert_eq!(
            f.restore,
            Some(RestoreView {
                sql: None,
                config: Some("/b/blog-wp-config-1.php".into()),
                failed_step: "fix-address".into(),
                message: "wp-config.php may be partly changed. You can put the old one back."
                    .into(),
            })
        );
        // Putting it back copies only wp-config.php.
        let mut fx = FakeWp::default();
        restore(&mut fx, Path::new("/s/blog"), &f.restore.unwrap()).unwrap();
        assert_eq!(fx.calls, ["copy blog-wp-config-1.php wp-config.php"]);
    }

    #[test]
    fn flush_failure_says_the_data_is_in() {
        let mut fx = FakeWp {
            fail_on: Some("cache flush"),
            ..FakeWp::default()
        };
        let v = go(&mut fx, false).0.unwrap_err().restore.unwrap();
        assert_eq!(v.failed_step, "flush");
        assert_eq!(
            v.message,
            "The data is already in: only clearing the caches failed. You can keep it, or put the old database back."
        );
        let mut fx = FakeWp {
            fail_on: Some("search-replace"),
            ..FakeWp::default()
        };
        let v = go(&mut fx, true).0.unwrap_err().restore.unwrap();
        assert_eq!(
            v.message,
            "The database was changed. You can put the old one back, with the old wp-config.php."
        );
    }

    #[test]
    fn bring_in_refused_while_another_job_runs() {
        let gate = std::sync::Arc::new(Gate::default());
        let held = gate.begin(Work::NewSite).unwrap();
        assert_eq!(
            begin(&gate).err().as_deref(),
            Some("A new site is being made.")
        );
        drop(held);
        let pass = begin(&gate).unwrap();
        assert_eq!(
            begin(&gate).err().as_deref(),
            Some("A database is being brought in.")
        );
        drop(pass);
    }

    #[test]
    fn bring_in_file_must_be_an_sql_file() {
        let dir = tempfile::tempdir().unwrap();
        let sql = dir.path().join("Export.SQL");
        std::fs::write(&sql, "").unwrap();
        assert_eq!(check_file(&sql), Ok(()));
        let gz = dir.path().join("export.sql.gz");
        std::fs::write(&gz, "").unwrap();
        assert_eq!(
            check_file(&gz),
            Err("Choose a .sql file. A .gz file must be unpacked first.".into())
        );
        assert_eq!(
            check_file(&dir.path().join("none.sql")),
            Err(format!(
                "{} is not there.",
                dir.path().join("none.sql").display()
            ))
        );
        assert_eq!(
            check_file(Path::new("export.sql")),
            Err("Choose a .sql file.".into())
        );
    }

    #[test]
    fn stamps_are_local_time_digits() {
        assert_eq!(stamp(2026, 12, 1, 9, 5, 7), "20261201-090507");
    }
}
