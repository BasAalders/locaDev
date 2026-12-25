//! The New site job (a Laravel site or a Node app): one at a time, on its own thread. The steps and
//! their order live in `locadev_core::newsite`; this runs them with the app's
//! tools (inside the Job Object) and keeps what the window shows.

use crate::AppState;
use crate::commands::OutputChunk;
use locadev_core::config::SiteKind;
use locadev_core::devscript::tool_spec;
use locadev_core::gate::Work;
use locadev_core::logtail::read_from;
use locadev_core::newnode::NewNodeOptions;
use locadev_core::newsite::{
    self, Cmd, NewRequest, NewSiteEffects, NewSiteOptions, Step, StepState, Target,
};
use locadev_core::newwp::NewWpOptions;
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
    /// What is being made: a Laravel site or a Node app.
    pub kind: SiteKind,
    pub steps: Vec<StepView>,
    pub running: bool,
    /// Why the job stopped: the failed step's message, or "Cancelled.".
    pub error: Option<String>,
    pub added: bool,
    pub deleted: bool,
    /// Whether this job made the new folder and it is still there (a failed
    /// Create may not have made it, and a folder it didn't make is not its own).
    pub folder_exists: bool,
    pub deleting: bool,
    /// A new WordPress site's admin password: shown once, only when added.
    pub admin_password: Option<String>,
    /// A new WordPress site's wp-admin address.
    pub admin_url: Option<String>,
    /// A new WordPress site's admin user.
    pub admin_user: Option<String>,
}

pub struct Job {
    pub request: NewRequest,
    pub target: Target,
    /// The PHP the new site gets (a Node app: the default).
    pub php: String,
    pub steps: Vec<StepView>,
    pub running: bool,
    pub error: Option<String>,
    pub cancel: Arc<AtomicBool>,
    pub added: bool,
    pub deleted: bool,
    /// The folder appeared during Create project: this job made it, so it
    /// may delete it.
    pub made_folder: bool,
    /// Delete folder is running (outside the job lock).
    pub deleting: bool,
    /// A new WordPress site's admin password. Never logged or saved; gone
    /// when the job is dismissed.
    pub secret: Option<String>,
}

impl Job {
    pub fn new(request: NewRequest, target: Target, php: String) -> Job {
        let steps = request
            .steps()
            .into_iter()
            .map(|id| StepView {
                id,
                label: id.label(),
                state: StepState::Pending,
            })
            .collect();
        Job {
            request,
            target,
            php,
            steps,
            running: true,
            error: None,
            cancel: Arc::new(AtomicBool::new(false)),
            added: false,
            deleted: false,
            made_folder: false,
            deleting: false,
            secret: None,
        }
    }

    /// The step that makes the new folder (Create project, Download WordPress).
    pub fn first_step(&self) -> Step {
        self.steps.first().map_or(Step::Create, |s| s.id)
    }

    pub fn view(&self) -> NewSiteView {
        NewSiteView {
            target: self.target.clone(),
            kind: self.request.kind(),
            steps: self.steps.clone(),
            running: self.running,
            error: self.error.clone(),
            added: self.added,
            deleted: self.deleted,
            folder_exists: self.made_folder && self.target.folder.is_dir(),
            deleting: self.deleting,
            admin_password: self.secret.clone().filter(|_| self.added),
            admin_url: (self.request.kind() == SiteKind::WordPress)
                .then(|| format!("{}/wp-admin/", self.target.url)),
            admin_user: match &self.request {
                NewRequest::WordPress(o) => Some(o.admin_user.clone()),
                _ => None,
            },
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

/// Ends the job with the run's result, or with an internal error when its
/// thread panicked (no step is left showing "running").
pub fn finish(job: &mut Job, r: std::thread::Result<Result<(), (Step, RunError)>>) {
    job.running = false;
    let r = r.unwrap_or_else(|p| {
        let step = job
            .steps
            .iter()
            .find(|s| s.state == StepState::Running)
            .map_or(job.first_step(), |s| s.id);
        Err((step, RunError::Failed(newsite::internal_error(p.as_ref()))))
    });
    for s in job.steps.iter_mut() {
        if s.state == StepState::Running {
            s.state = StepState::Failed;
        }
    }
    job.added = r.is_ok();
    job.error = r.err().map(|(_, e)| match e {
        RunError::Failed(m) => m,
        RunError::Cancelled => "Cancelled.".into(),
    });
}

/// Checks that the job may delete its folder and marks the delete as
/// running: only a folder this job made, never while it runs or deletes,
/// never once it is a site (`site_paths`: every configured site's folder).
pub fn begin_delete(job: &mut Job, site_paths: &[PathBuf]) -> Result<PathBuf, String> {
    if job.running {
        return Err("The new site is still being made. Cancel it first.".into());
    }
    if job.deleting {
        return Err("The folder is being deleted.".into());
    }
    if job.deleted {
        return Err("The folder was deleted already.".into());
    }
    let folder = &job.target.folder;
    if job.added || site_paths.iter().any(|p| p.starts_with(folder)) {
        return Err(format!(
            "{} is a site now: remove it on the Sites page.",
            job.target.name
        ));
    }
    if !job.made_folder {
        return Err(format!(
            "locaDev did not make {}, so it does not delete it.",
            folder.display()
        ));
    }
    job.deleting = true;
    Ok(folder.clone())
}

/// Deletes the folder `begin_delete` handed out. Slow (vendor, node_modules):
/// called without the job lock.
pub fn remove_folder(folder: &Path) -> Result<(), String> {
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
    Ok(())
}

pub fn end_delete(job: &mut Job, ok: bool) {
    job.deleting = false;
    job.deleted |= ok;
}

/// Whether Add as site anyway may run now.
pub fn begin_add_anyway(job: &Job) -> Result<(), String> {
    if job.running || job.added || job.deleted || job.deleting {
        return Err("This new site can't be added now.".into());
    }
    Ok(())
}

/// Adding saves the site before nginx reloads: a reload error still leaves a
/// site. Returns (added, the error to show beside it).
pub fn add_outcome(r: Result<(), String>, site_exists: bool) -> (bool, Option<String>) {
    match r {
        Ok(()) => (true, None),
        Err(e) => (site_exists, Some(e)),
    }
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
    folder: PathBuf,
    /// The step that makes the folder.
    first: Step,
    /// MariaDB is held for the job (let go on a panic too).
    held: bool,
}

impl RealNewSite {
    fn mark_made(&self) {
        if let Some(job) = self
            .app
            .state::<AppState>()
            .new_site
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_mut()
        {
            job.made_folder = true;
        }
    }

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
            .unwrap_or_else(|p| p.into_inner())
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
        let shown = cmd.log_args.as_ref().unwrap_or(&cmd.args);
        self.note(step, &format!("> {}", shown.join(" ")));
        // check() refused a folder that was there, and run() checks again right
        // before Create: a folder that is there after create-project is the job's.
        let was_there = self.folder.is_dir();
        let r = run_to_end(&spec, &self.cancel);
        if step == self.first && !was_there && self.folder.is_dir() {
            self.mark_made();
        }
        r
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

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    fn hold_mariadb(&mut self) -> Result<(), String> {
        let r = self.with_sites(|s| s.hold(Service::MariaDb, locadev_core::sites::Holder::NewSite));
        self.held = r.is_ok();
        r
    }

    fn release_mariadb(&mut self) {
        self.with_sites(|s| s.release(Service::MariaDb, locadev_core::sites::Holder::NewSite));
        self.held = false;
    }

    fn ensure_database(&mut self, db: &DbNeed) -> Result<(), String> {
        use locadev_core::sites::Effects;
        self.with_sites(|s| s.effects.ensure_database(db))
    }

    fn add_site(&mut self, t: &Target, php: &str, kind: SiteKind) -> Result<(), String> {
        let (added, err) = self.with_sites(|s| {
            let r = s
                .add_new(&t.folder, &t.name, php, kind)
                .map(|_| ())
                .map_err(|e| e.to_string());
            add_outcome(r, s.cfg.site(&t.name).is_some())
        });
        crate::tray::refresh(&self.app);
        let _ = self.app.emit("sites-changed", ());
        match (added, err) {
            (true, Some(e)) => {
                // The site is saved; nginx's problem shows on the Sites page too.
                self.note(Step::AddSite, &format!("locaDev: {e}"));
                Ok(())
            }
            (_, Some(e)) => Err(e),
            (_, None) => Ok(()),
        }
    }
}

#[derive(Serialize)]
pub struct NewSiteChoices {
    pub php_versions: Vec<String>,
    pub default_php: String,
    pub projects_dir: String,
    /// The tools a new site needs that Setup has not installed yet.
    pub needs_setup: Option<String>,
    /// The same for a new WordPress site (MariaDB, WP-CLI).
    pub needs_setup_wp: Option<String>,
}

fn needs_setup(
    dirs: &DataDirs,
    cfg: &locadev_core::config::Config,
    wanted: &[locadev_core::setup::Part],
) -> Option<String> {
    newsite::needs_setup(
        &locadev_core::setup::missing_parts(dirs, &cfg.settings.default_php),
        wanted,
    )
}

/// Closes a finished job (and with it a new WordPress site's password).
pub fn dismiss(slot: &mut Option<Job>) {
    if slot.as_ref().is_some_and(|j| !j.running && !j.deleting) {
        *slot = None;
    }
}

/// The Setup parts a new Laravel site runs with.
fn laravel_parts() -> Vec<locadev_core::setup::Part> {
    use locadev_core::setup::Part;
    vec![Part::Composer, Part::Node, Part::MariaDb]
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

/// Every configured site's folder.
fn site_paths(app: &AppHandle) -> Vec<PathBuf> {
    let (_, cfg) = dirs_and_cfg(app);
    cfg.sites.into_iter().map(|s| s.path).collect()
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
        .unwrap_or_else(|p| p.into_inner())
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
            needs_setup: needs_setup(&dirs, &cfg, &laravel_parts()),
            needs_setup_wp: needs_setup(
                &dirs,
                &cfg,
                &[
                    locadev_core::setup::Part::MariaDb,
                    locadev_core::setup::Part::WpCli,
                ],
            ),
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
    blocking(move || start(&app, NewRequest::Laravel(options))).await?
}

/// The name check for New Node app: the same as New Laravel site's.
#[tauri::command]
pub async fn new_node_check(app: AppHandle, name: String) -> Result<Target, String> {
    blocking(move || check_name(&app, &name)).await?
}

/// The name check for New WordPress site: the same as New Laravel site's.
#[tauri::command]
pub async fn new_wp_check(app: AppHandle, name: String) -> Result<Target, String> {
    blocking(move || check_name(&app, &name)).await?
}

#[tauri::command]
pub async fn create_new_wordpress(app: AppHandle, options: NewWpOptions) -> Result<(), String> {
    locadev_core::newwp::validate(&options)?;
    blocking(move || start(&app, NewRequest::WordPress(options))).await?
}

#[tauri::command]
pub async fn create_new_node_app(app: AppHandle, options: NewNodeOptions) -> Result<(), String> {
    blocking(move || start(&app, NewRequest::Node(options))).await?
}

fn start(app: &AppHandle, request: NewRequest) -> Result<(), String> {
    let (dirs, cfg) = dirs_and_cfg(app);
    if let Some(why) = needs_setup(&dirs, &cfg, &request.wanted_parts()) {
        return Err(why);
    }
    let chosen = match &request {
        NewRequest::Laravel(o) => Some(&o.php),
        NewRequest::WordPress(o) => Some(&o.php),
        NewRequest::Node(_) => None,
    };
    let php = match chosen {
        Some(v) => {
            if !installed_php(&dirs).contains(v) {
                return Err(format!("PHP {v} is not installed."));
            }
            // Composer and WP-CLI need the app's php.ini (openssl, zip, mysqli) in that version too.
            locadev_core::setup::ensure_php_ini(&dirs, v)
                .map_err(|e| format!("could not write php.ini for PHP {v}: {e:#}"))?;
            v.clone()
        }
        None => cfg.settings.default_php.clone(),
    };
    let target = check_name(app, request.name())?;
    let state = app.state::<AppState>();
    // Held by the job's thread until it ends, also if it panics.
    let pass = state.gate.begin(Work::NewSite).map_err(|w| match w {
        Work::Update => "locaDev is updating. Try again when it has restarted.".to_string(),
        Work::NewSite => "A new site is already being made.".to_string(),
        Work::Php | Work::Import | Work::Backup => w.busy().to_string(),
    })?;
    let mut slot = state.new_site.lock().unwrap_or_else(|p| p.into_inner());
    let logs = dirs.new_site_logs();
    let _ = std::fs::remove_dir_all(&logs);
    std::fs::create_dir_all(&logs).map_err(|e| format!("cannot make {}: {e}", logs.display()))?;
    let mut job = Job::new(request.clone(), target.clone(), php.clone());
    let password =
        matches!(request, NewRequest::WordPress(_)).then(locadev_core::newwp::generate_password);
    job.secret = password.clone();
    let mut fx = RealNewSite {
        first: job.first_step(),
        app: app.clone(),
        dirs,
        php: php.clone(),
        cancel: job.cancel.clone(),
        base_path: std::env::var_os("PATH").unwrap_or_default(),
        folder: target.folder.clone(),
        held: false,
    };
    *slot = Some(job);
    drop(slot);
    changed(app);
    let projects_dir = cfg.settings.projects_dir.clone();
    let app = app.clone();
    std::thread::spawn(move || {
        let _pass = pass;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match &request {
            NewRequest::Laravel(o) => newsite::run(o, &target, &projects_dir, &mut fx),
            NewRequest::Node(o) => {
                locadev_core::newnode::run(o, &target, &projects_dir, &php, &mut fx)
            }
            NewRequest::WordPress(o) => locadev_core::newwp::run(
                o,
                &target,
                password.as_deref().unwrap_or_default(),
                &projects_dir,
                &mut fx,
            ),
        }));
        if r.is_err() && fx.held {
            fx.release_mariadb();
        }
        if let Some(job) = app
            .state::<AppState>()
            .new_site
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_mut()
        {
            finish(job, r);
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
        .unwrap_or_else(|p| p.into_inner())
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
    if let Some(job) = app
        .state::<AppState>()
        .new_site
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
    {
        job.cancel.store(true, Ordering::SeqCst);
    }
}

#[tauri::command]
pub async fn new_site_delete_folder(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let site_paths = site_paths(&app);
        let folder = {
            let mut slot = state.new_site.lock().unwrap_or_else(|p| p.into_inner());
            let job = slot.as_mut().ok_or("Nothing is being made.")?;
            begin_delete(job, &site_paths)?
        };
        changed(&app);
        // Not under the job lock: the window's status calls must not wait for it.
        let r = remove_folder(&folder);
        if let Some(job) = state
            .new_site
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_mut()
        {
            end_delete(job, r.is_ok());
        }
        changed(&app);
        r
    })
    .await?
}

#[tauri::command]
pub async fn new_site_add_anyway(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let (target, php, kind) = {
            let slot = state.new_site.lock().unwrap_or_else(|p| p.into_inner());
            let job = slot.as_ref().ok_or("Nothing is being made.")?;
            begin_add_anyway(job)?;
            (job.target.clone(), job.php.clone(), job.request.kind())
        };
        if !target.folder.is_dir() {
            return Err(format!("{} is not there any more", target.folder.display()));
        }
        let (added, err) = {
            let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
            let r = sites
                .add_new(&target.folder, &target.name, &php, kind)
                .map(|_| ())
                .map_err(|e| e.to_string());
            add_outcome(r, sites.cfg.site(&target.name).is_some())
        };
        if added
            && let Some(job) = state
                .new_site
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .as_mut()
        {
            job.added = true;
        }
        let r = err.map_or(Ok(()), Err);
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
    dismiss(&mut state.new_site.lock().unwrap_or_else(|p| p.into_inner()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use locadev_core::newsite::{Kit, Tests};

    fn job_in(dir: &Path) -> Job {
        Job::new(
            NewRequest::Laravel(NewSiteOptions {
                name: "shop".into(),
                php: "8.4".into(),
                kit: Kit::None,
                tests: Tests::Pest,
                scout: false,
            }),
            Target {
                name: "shop".into(),
                url: "https://shop.bas".into(),
                folder: dir.join("shop"),
                database: "shop".into(),
            },
            "8.4".into(),
        )
    }

    #[test]
    fn a_node_job_shows_its_three_steps() {
        use locadev_core::newnode::{NewNodeOptions, NodeTemplate};
        let dir = tempfile::tempdir().unwrap();
        let t = job_in(dir.path()).target;
        let job = Job::new(
            NewRequest::Node(NewNodeOptions {
                name: "shop".into(),
                template: NodeTemplate::Next,
            }),
            t,
            "8.4".into(),
        );
        let v = job.view();
        let ids: Vec<&str> = v.steps.iter().map(|s| s.id.id()).collect();
        assert_eq!(ids, ["create", "npm-install", "add-site"]);
        assert_eq!(v.kind, SiteKind::Node);
        let laravel = job_in(dir.path());
        assert_eq!(laravel.view().kind, SiteKind::Laravel);
    }

    /// What the delete command does, without the app: check under the job
    /// lock, delete outside it, then record the result.
    fn delete(job: &mut Job, site_paths: &[PathBuf]) -> Result<(), String> {
        let folder = begin_delete(job, site_paths)?;
        let r = remove_folder(&folder);
        end_delete(job, r.is_ok());
        r
    }

    fn made(dir: &Path) -> (Job, PathBuf) {
        let mut job = job_in(dir);
        let folder = dir.join("shop");
        std::fs::create_dir_all(&folder).unwrap();
        job.made_folder = true;
        (job, folder)
    }

    #[test]
    fn delete_folder_only_takes_the_jobs_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (mut job, folder) = made(dir.path());
        std::fs::create_dir_all(folder.join("vendor/bin")).unwrap();
        std::fs::write(folder.join("vendor/bin/pest"), "x").unwrap();
        let mut ro = std::fs::metadata(folder.join("vendor/bin/pest"))
            .unwrap()
            .permissions();
        ro.set_readonly(true);
        std::fs::set_permissions(folder.join("vendor/bin/pest"), ro).unwrap();

        // Running: refused, the folder stays.
        assert!(delete(&mut job, &[]).is_err());
        assert!(folder.is_dir());

        job.running = false;
        delete(&mut job, &[]).unwrap();
        assert!(!folder.exists());
        assert!(job.deleted);
        assert!(!job.deleting);
        assert!(dir.path().exists(), "only the job's folder goes");
        assert!(delete(&mut job, &[]).is_err(), "not twice");

        let (mut added, folder) = made(dir.path());
        added.running = false;
        added.added = true;
        assert!(delete(&mut added, &[]).is_err());
        assert!(folder.is_dir());
    }

    #[test]
    fn a_folder_the_job_did_not_make_is_never_deleted() {
        // Create refused a folder that appeared meanwhile, or the owner made
        // one with that name after a Create that failed early.
        let dir = tempfile::tempdir().unwrap();
        let mut job = job_in(dir.path());
        job.running = false;
        let folder = dir.path().join("shop");
        std::fs::create_dir_all(&folder).unwrap();
        let e = delete(&mut job, &[]).unwrap_err();
        assert!(e.contains("did not make"), "{e}");
        assert!(folder.is_dir());
        assert_eq!(
            serde_json::to_value(job.view()).unwrap()["folder_exists"],
            false
        );
    }

    #[test]
    fn a_folder_a_site_uses_is_never_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let (mut job, folder) = made(dir.path());
        job.running = false;
        // Added with Add folder meanwhile, or added before nginx failed to reload.
        assert!(delete(&mut job, std::slice::from_ref(&folder)).is_err());
        assert!(delete(&mut job, &[folder.join("public")]).is_err());
        assert!(folder.is_dir());
        // A site elsewhere doesn't matter.
        delete(&mut job, &[dir.path().join("blog")]).unwrap();
        assert!(!folder.exists());
    }

    #[test]
    fn a_delete_in_progress_blocks_another_delete_and_add_anyway() {
        let dir = tempfile::tempdir().unwrap();
        let (mut job, folder) = made(dir.path());
        job.running = false;
        assert_eq!(begin_delete(&mut job, &[]).unwrap(), folder);
        assert!(job.deleting);
        assert!(begin_delete(&mut job, &[]).is_err());
        assert!(begin_add_anyway(&job).is_err());
        end_delete(&mut job, false);
        assert!(!job.deleting && !job.deleted);
        assert!(begin_add_anyway(&job).is_ok());
    }

    #[test]
    fn a_site_saved_before_nginx_failed_counts_as_added() {
        assert_eq!(add_outcome(Ok(()), true), (true, None));
        let reload = Err("shop was added, but nginx did not reload: x".to_string());
        assert_eq!(
            add_outcome(reload.clone(), true),
            (
                true,
                Some("shop was added, but nginx did not reload: x".to_string())
            )
        );
        // Declined UAC prompt: nothing saved.
        assert!(!add_outcome(reload, false).0);
    }

    #[test]
    fn a_job_thread_that_panicked_still_ends_the_job() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = job_in(dir.path());
        job.steps[1].state = StepState::Running;
        let panicked = std::thread::spawn(|| -> Result<(), (Step, RunError)> {
            panic!("broke outside a step")
        })
        .join();
        finish(&mut job, panicked);
        assert!(!job.running);
        assert!(!job.added);
        let e = job.error.clone().unwrap();
        assert!(
            e.contains("internal error") && e.contains("broke outside a step"),
            "{e}"
        );
        assert_eq!(
            job.steps[1].state,
            StepState::Failed,
            "no step stays running"
        );

        let mut ok = job_in(dir.path());
        finish(&mut ok, Ok(Ok(())));
        assert!(!ok.running && ok.added && ok.error.is_none());
        let mut cancelled = job_in(dir.path());
        finish(&mut cancelled, Ok(Err((Step::Create, RunError::Cancelled))));
        assert_eq!(cancelled.error.as_deref(), Some("Cancelled."));
    }

    fn wp_job(dir: &Path) -> Job {
        let mut job = Job::new(
            NewRequest::WordPress(locadev_core::newwp::NewWpOptions {
                name: "blog".into(),
                php: "8.4".into(),
                title: "Blog".into(),
                admin_user: "admin".into(),
                admin_email: "admin@blog.bas".into(),
            }),
            Target {
                name: "blog".into(),
                url: "https://blog.bas".into(),
                folder: dir.join("blog"),
                database: "blog".into(),
            },
            "8.4".into(),
        );
        job.secret = Some("Abc123Abc123Abc123Ab".into());
        job
    }

    #[test]
    fn admin_password_only_after_added_and_cleared_on_dismiss() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = wp_job(dir.path());
        let v = job.view();
        assert_eq!(v.admin_password, None);
        assert_eq!(v.kind, SiteKind::WordPress);
        assert_eq!(v.steps[0].id, Step::Download);
        assert_eq!(v.admin_url.as_deref(), Some("https://blog.bas/wp-admin/"));
        assert_eq!(v.admin_user.as_deref(), Some("admin"));
        finish(
            &mut job,
            Ok(Err((Step::Install, RunError::Failed("x".into())))),
        );
        assert_eq!(job.view().admin_password, None);

        let mut job = wp_job(dir.path());
        finish(&mut job, Ok(Ok(())));
        assert_eq!(
            job.view().admin_password.as_deref(),
            Some("Abc123Abc123Abc123Ab")
        );
        let mut slot = Some(job);
        dismiss(&mut slot);
        assert!(slot.is_none(), "dismissed: the password is gone");

        let mut running = Some(wp_job(dir.path()));
        dismiss(&mut running);
        assert!(running.is_some(), "a running job stays");
        assert_eq!(job_in(dir.path()).view().admin_url, None);
        assert_eq!(job_in(dir.path()).view().admin_password, None);
    }

    #[test]
    fn a_wp_job_marks_its_folder_at_download() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(wp_job(dir.path()).first_step(), Step::Download);
        assert_eq!(job_in(dir.path()).first_step(), Step::Create);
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
        let mut job = job;
        job.made_folder = true;
        assert_eq!(
            serde_json::to_value(job.view()).unwrap()["folder_exists"],
            true
        );
    }
}
