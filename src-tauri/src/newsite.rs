//! The New Laravel site job: one at a time, on its own thread. The steps and
//! their order live in `locadev_core::newsite`; this runs them with the app's
//! tools (inside the Job Object) and keeps what the window shows.

use crate::AppState;
use crate::commands::OutputChunk;
use locadev_core::devscript::tool_spec;
use locadev_core::logtail::read_from;
use locadev_core::newsite::{
    self, Cmd, NewSiteEffects, NewSiteOptions, Step, StepState, Target, steps,
};
use locadev_core::paths::DataDirs;
use locadev_core::services::{DbNeed, Service};
use locadev_core::setup::exe_name;
use locadev_core::spawn::{RunError, run_to_end};
use serde::Serialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

pub type JobSlot = Mutex<Option<Job>>;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct StepView {
    pub id: Step,
    pub label: &'static str,
    pub state: StepState,
}

/// What the window shows of the job.
#[derive(Serialize, Clone, Debug)]
pub struct NewSiteView {
    pub target: Target,
    pub steps: Vec<StepView>,
    pub running: bool,
    /// Why the job stopped: the failed step's message, or "Cancelled.".
    pub error: Option<String>,
    pub added: bool,
    pub deleted: bool,
    /// Whether the new folder is there (a failed Create may not have made it).
    pub folder_exists: bool,
}

pub struct Job {
    pub options: NewSiteOptions,
    pub target: Target,
    pub steps: Vec<StepView>,
    pub running: bool,
    pub error: Option<String>,
    pub cancel: Arc<AtomicBool>,
    pub added: bool,
    pub deleted: bool,
}

impl Job {
    pub fn new(options: NewSiteOptions, target: Target) -> Job {
        let steps = steps(&options)
            .into_iter()
            .map(|id| StepView {
                id,
                label: id.label(),
                state: StepState::Pending,
            })
            .collect();
        Job {
            options,
            target,
            steps,
            running: true,
            error: None,
            cancel: Arc::new(AtomicBool::new(false)),
            added: false,
            deleted: false,
        }
    }

    pub fn view(&self) -> NewSiteView {
        NewSiteView {
            target: self.target.clone(),
            steps: self.steps.clone(),
            running: self.running,
            error: self.error.clone(),
            added: self.added,
            deleted: self.deleted,
            folder_exists: self.target.folder.is_dir(),
        }
    }
}

/// The app's PHP versions that can run commands (`php.exe`), newest first.
pub fn installed_php(dirs: &DataDirs) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dirs.tools().join("php")) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().join(exe_name("php")).is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .collect();
    let key = |v: &String| -> Vec<u32> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    out.sort_by_key(|v| std::cmp::Reverse(key(v)));
    out
}

/// Deletes the job's own folder, and only that: never while it runs, never
/// once it was added as a site.
pub fn delete_folder(job: &mut Job) -> Result<(), String> {
    if job.running {
        return Err("The new site is still being made. Cancel it first.".into());
    }
    if job.added {
        return Err(format!(
            "{} is a site now: remove it on the Sites page.",
            job.target.name
        ));
    }
    if job.deleted {
        return Err("The folder was deleted already.".into());
    }
    let folder = &job.target.folder;
    if std::fs::remove_dir_all(folder).is_err() {
        // git and npm leave read-only files, which Windows will not delete.
        clear_read_only(folder);
        if folder.exists() && std::fs::remove_dir_all(folder).is_err() {
            return Err(format!(
                "Some files in {} could not be deleted. Close programs using them, then delete the folder in Explorer.",
                folder.display()
            ));
        }
    }
    job.deleted = true;
    Ok(())
}

/// Makes everything under `dir` writable. Only the job's own new folder.
#[allow(clippy::permissions_set_readonly_false)]
fn clear_read_only(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // Not into links: they point outside the folder.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(&path, perms);
        }
        if meta.is_dir() {
            clear_read_only(&path);
        }
    }
}

fn log_file(dirs: &DataDirs, step: Step) -> PathBuf {
    dirs.new_site_logs().join(format!("{}.log", step.id()))
}

fn changed(app: &AppHandle) {
    let _ = app.emit("new-site-changed", ());
}

/// The real effects: the app's tools, the shared sites, the job's state.
struct RealNewSite {
    app: AppHandle,
    dirs: DataDirs,
    php: String,
    cancel: Arc<AtomicBool>,
    base_path: OsString,
}

impl RealNewSite {
    fn with_sites<T>(
        &self,
        f: impl FnOnce(&mut locadev_core::sites::Sites<crate::effects::RealEffects>) -> T,
    ) -> T {
        let state = self.app.state::<AppState>();
        let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut sites)
    }
}

impl NewSiteEffects for RealNewSite {
    fn step(&mut self, step: Step, state: StepState) {
        if let Some(job) = self
            .app
            .state::<AppState>()
            .new_site
            .lock()
            .unwrap()
            .as_mut()
            && let Some(v) = job.steps.iter_mut().find(|v| v.id == step)
        {
            v.state = state;
        }
        changed(&self.app);
    }

    fn run(&mut self, step: Step, cmd: &Cmd) -> Result<(), RunError> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(RunError::Cancelled);
        }
        let spec = tool_spec(
            &self.dirs,
            &self.php,
            cmd.program,
            &cmd.args,
            &cmd.cwd,
            &log_file(&self.dirs, step),
            &cmd.env,
            &self.base_path,
        );
        self.note(step, &format!("> {}", cmd.args.join(" ")));
        run_to_end(&spec, &self.cancel)
    }

    fn note(&mut self, step: Step, text: &str) {
        use std::io::Write;
        let path = log_file(&self.dirs, step);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{text}");
        }
    }

    fn hold_mariadb(&mut self) -> Result<(), String> {
        self.with_sites(|s| s.hold(Service::MariaDb))
    }

    fn release_mariadb(&mut self) {
        self.with_sites(|s| s.release(Service::MariaDb));
    }

    fn ensure_database(&mut self, db: &DbNeed) -> Result<(), String> {
        use locadev_core::sites::Effects;
        self.with_sites(|s| s.effects.ensure_database(db))
    }

    fn add_site(&mut self, t: &Target, php: &str) -> Result<(), String> {
        let r = self
            .with_sites(|s| s.add_new(&t.folder, &t.name, php))
            .map(|_| ())
            .map_err(|e| e.to_string());
        crate::tray::refresh(&self.app);
        let _ = self.app.emit("sites-changed", ());
        r
    }
}

fn job_running(app: &AppHandle) -> bool {
    app.state::<AppState>()
        .new_site
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|j| j.running)
}

/// Whether a new site is being made (the update waits for it).
pub fn busy(app: &AppHandle) -> bool {
    job_running(app)
}

#[derive(Serialize)]
pub struct NewSiteChoices {
    pub php_versions: Vec<String>,
    pub default_php: String,
    pub projects_dir: String,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

fn dirs_and_cfg(app: &AppHandle) -> (DataDirs, locadev_core::config::Config) {
    let state = app.state::<AppState>();
    let s = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    (s.dirs.clone(), s.cfg.clone())
}

/// `check`, plus the name a job is making right now.
fn check_name(app: &AppHandle, name: &str) -> Result<Target, String> {
    let (_, cfg) = dirs_and_cfg(app);
    let t = newsite::check(&cfg, name)?;
    let making = app
        .state::<AppState>()
        .new_site
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|j| j.running && j.target.name == t.name);
    if making {
        return Err(format!("{} is being made right now", t.name));
    }
    Ok(t)
}

#[tauri::command]
pub async fn new_site_options(app: AppHandle) -> Result<NewSiteChoices, String> {
    blocking(move || {
        let (dirs, cfg) = dirs_and_cfg(&app);
        NewSiteChoices {
            php_versions: installed_php(&dirs),
            default_php: cfg.settings.default_php.clone(),
            projects_dir: cfg.settings.projects_dir.display().to_string(),
        }
    })
    .await
}

#[tauri::command]
pub async fn new_site_check(app: AppHandle, name: String) -> Result<Target, String> {
    blocking(move || check_name(&app, &name)).await?
}

#[tauri::command]
pub async fn create_new_site(app: AppHandle, options: NewSiteOptions) -> Result<(), String> {
    blocking(move || start(&app, options)).await?
}

fn start(app: &AppHandle, options: NewSiteOptions) -> Result<(), String> {
    if crate::update::busy(app) {
        return Err("locaDev is updating. Try again when it has restarted.".into());
    }
    let (dirs, cfg) = dirs_and_cfg(app);
    if !installed_php(&dirs).contains(&options.php) {
        return Err(format!("PHP {} is not installed.", options.php));
    }
    let target = check_name(app, &options.name)?;
    let state = app.state::<AppState>();
    let mut slot = state.new_site.lock().unwrap();
    if slot.as_ref().is_some_and(|j| j.running) {
        return Err("A new site is already being made.".into());
    }
    let logs = dirs.new_site_logs();
    let _ = std::fs::remove_dir_all(&logs);
    std::fs::create_dir_all(&logs).map_err(|e| format!("cannot make {}: {e}", logs.display()))?;
    let job = Job::new(options.clone(), target.clone());
    let mut fx = RealNewSite {
        app: app.clone(),
        dirs,
        php: options.php.clone(),
        cancel: job.cancel.clone(),
        base_path: std::env::var_os("PATH").unwrap_or_default(),
    };
    *slot = Some(job);
    drop(slot);
    changed(app);
    let projects_dir = cfg.settings.projects_dir.clone();
    let app = app.clone();
    std::thread::spawn(move || {
        let r = newsite::run(&options, &target, &projects_dir, &mut fx);
        if let Some(job) = app.state::<AppState>().new_site.lock().unwrap().as_mut() {
            job.running = false;
            job.added = r.is_ok();
            job.error = r.err().map(|(_, e)| match e {
                RunError::Failed(m) => m,
                RunError::Cancelled => "Cancelled.".into(),
            });
        }
        changed(&app);
    });
    Ok(())
}

#[tauri::command]
pub fn new_site_status(app: AppHandle) -> Option<NewSiteView> {
    app.state::<AppState>()
        .new_site
        .lock()
        .unwrap()
        .as_ref()
        .map(Job::view)
}

#[tauri::command]
pub async fn new_site_output(
    app: AppHandle,
    step: Step,
    offset: u64,
) -> Result<OutputChunk, String> {
    blocking(move || {
        let (dirs, _) = dirs_and_cfg(&app);
        let (text, offset) = read_from(&log_file(&dirs, step), offset, 64 * 1024);
        OutputChunk { text, offset }
    })
    .await
}

#[tauri::command]
pub fn cancel_new_site(app: AppHandle) {
    if let Some(job) = app.state::<AppState>().new_site.lock().unwrap().as_ref() {
        job.cancel.store(true, Ordering::SeqCst);
    }
}

#[tauri::command]
pub async fn new_site_delete_folder(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let mut slot = state.new_site.lock().unwrap();
        let job = slot.as_mut().ok_or("Nothing is being made.")?;
        let r = delete_folder(job);
        drop(slot);
        changed(&app);
        r
    })
    .await?
}

#[tauri::command]
pub async fn new_site_add_anyway(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let (target, php) = {
            let slot = state.new_site.lock().unwrap();
            let job = slot.as_ref().ok_or("Nothing is being made.")?;
            if job.running || job.added || job.deleted {
                return Err("This new site can't be added now.".to_string());
            }
            (job.target.clone(), job.options.php.clone())
        };
        if !target.folder.is_dir() {
            return Err(format!("{} is not there any more", target.folder.display()));
        }
        let r = {
            let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
            sites
                .add_new(&target.folder, &target.name, &php)
                .map(|_| ())
        }
        .map_err(|e| e.to_string());
        if r.is_ok()
            && let Some(job) = state.new_site.lock().unwrap().as_mut()
        {
            job.added = true;
        }
        crate::tray::refresh(&app);
        let _ = app.emit("sites-changed", ());
        changed(&app);
        r
    })
    .await?
}

#[tauri::command]
pub fn new_site_dismiss(app: AppHandle) {
    let state = app.state::<AppState>();
    let mut slot = state.new_site.lock().unwrap();
    if slot.as_ref().is_some_and(|j| !j.running) {
        *slot = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use locadev_core::newsite::{Kit, Tests};

    fn job_in(dir: &Path) -> Job {
        Job::new(
            NewSiteOptions {
                name: "shop".into(),
                php: "8.4".into(),
                kit: Kit::None,
                tests: Tests::Pest,
                scout: false,
            },
            Target {
                name: "shop".into(),
                url: "https://shop.bas".into(),
                folder: dir.join("shop"),
                database: "shop".into(),
            },
        )
    }

    #[test]
    fn delete_folder_only_takes_the_jobs_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = job_in(dir.path());
        let folder = dir.path().join("shop");
        std::fs::create_dir_all(folder.join("vendor/bin")).unwrap();
        std::fs::write(folder.join("vendor/bin/pest"), "x").unwrap();
        let mut ro = std::fs::metadata(folder.join("vendor/bin/pest"))
            .unwrap()
            .permissions();
        ro.set_readonly(true);
        std::fs::set_permissions(folder.join("vendor/bin/pest"), ro).unwrap();

        // Running: refused, the folder stays.
        assert!(delete_folder(&mut job).is_err());
        assert!(folder.is_dir());

        job.running = false;
        delete_folder(&mut job).unwrap();
        assert!(!folder.exists());
        assert!(job.deleted);
        assert!(dir.path().exists(), "only the job's folder goes");
        assert!(delete_folder(&mut job).is_err(), "not twice");

        let mut added = job_in(dir.path());
        added.running = false;
        added.added = true;
        std::fs::create_dir_all(&folder).unwrap();
        assert!(delete_folder(&mut added).is_err());
        assert!(folder.is_dir());
    }

    #[test]
    fn installed_php_versions_are_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let d = DataDirs::new(dir.path().into());
        for v in ["8.3", "8.4", "8.10"] {
            std::fs::create_dir_all(d.php(v)).unwrap();
        }
        for v in ["8.3", "8.4"] {
            std::fs::write(d.php(v).join(exe_name("php")), "").unwrap();
        }
        assert_eq!(installed_php(&d), ["8.4", "8.3"]);
        std::fs::write(d.php("8.10").join(exe_name("php")), "").unwrap();
        assert_eq!(installed_php(&d), ["8.10", "8.4", "8.3"]);
        assert!(installed_php(&DataDirs::new(dir.path().join("none"))).is_empty());
    }

    #[test]
    fn the_view_has_no_cancel_flag_and_kebab_step_ids() {
        let dir = tempfile::tempdir().unwrap();
        let job = job_in(dir.path());
        let v = serde_json::to_value(job.view()).unwrap();
        assert_eq!(v["steps"][0]["id"], "create");
        assert_eq!(v["steps"][0]["label"], "Create project");
        assert_eq!(v["steps"][0]["state"], "pending");
        assert_eq!(v["steps"][1]["id"], "tests");
        assert_eq!(v["target"]["url"], "https://shop.bas");
        assert_eq!(v["running"], true);
        assert!(v.get("cancel").is_none());
        assert_eq!(v["folder_exists"], false);
        std::fs::create_dir_all(dir.path().join("shop")).unwrap();
        assert_eq!(
            serde_json::to_value(job.view()).unwrap()["folder_exists"],
            true
        );
    }
}
