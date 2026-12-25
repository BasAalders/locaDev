//! Tauri commands the window calls. Errors are plain sentences for the owner.

use crate::{AppState, setup, tray};
use locadev_core::config::Site;
use locadev_core::config::SiteKind;
use locadev_core::devscript::{DevPlan, Install, dev_proc_name};
use locadev_core::inside::Inside;
use locadev_core::logtail::read_from;
use locadev_core::names::NameError;
use locadev_core::paths::DataDirs;
use locadev_core::project::inspect;
use locadev_core::services::proc_name;
use locadev_core::setup::missing_parts;
use locadev_core::sites::SiteError;
use locadev_core::supervisor::{ProcState, ProcStatus};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize)]
pub struct SiteView {
    pub name: String,
    pub url: String,
    pub path: String,
    pub php: String,
    pub kind: SiteKind,
    pub on: bool,
    /// The services its `.env` asks for ("MariaDB", "Meilisearch", "Redis").
    pub services: Vec<String>,
    pub share: Option<crate::share::ShareView>,
}

#[derive(Serialize)]
pub struct SettingsView {
    pub version: String,
    pub commit: String,
    pub data_dir: String,
    pub default_php: String,
    pub projects_dir: String,
    pub logs_dir: String,
    /// The Run value starts this exe (design §6.14).
    pub start_with_windows: bool,
    /// The Run value could not be read.
    pub start_with_windows_error: Option<String>,
    pub installed_php: Vec<String>,
    pub ports: Vec<locadev_core::ports::PortInfo>,
}

/// `add_site`'s error: a clash asks for another name.
#[derive(Serialize, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum AddError {
    Taken {
        name: String,
    },
    /// The folder name gives no usable name ("---", "日本語"): ask for one.
    Empty,
    Error {
        message: String,
    },
}

/// One folder's result in a batch add.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum BatchItem {
    Added { name: String },
    Taken { name: String },
    Empty,
    Error { message: String },
}

pub fn to_batch_item(r: Result<String, SiteError>) -> BatchItem {
    match r.map_err(to_add_error) {
        Ok(name) => BatchItem::Added { name },
        Err(AddError::Taken { name }) => BatchItem::Taken { name },
        Err(AddError::Empty) => BatchItem::Empty,
        Err(AddError::Error { message }) => BatchItem::Error { message },
    }
}

pub fn to_add_error(e: SiteError) -> AddError {
    match e {
        SiteError::Name(NameError::Taken(name)) => AddError::Taken { name },
        SiteError::Name(NameError::Empty) => AddError::Empty,
        other => AddError::Error {
            message: other.to_string(),
        },
    }
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ServiceView {
    pub label: String,
    pub running: bool,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ProcView {
    pub name: String,
    /// "running", "crashed" or "stopped".
    pub state: String,
    pub last_lines: Vec<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct InstallView {
    pub which: Install,
    pub running: bool,
    pub ok: Option<bool>,
}

#[derive(Serialize)]
pub struct SiteDetails {
    pub name: String,
    pub url: String,
    pub path: String,
    pub php: String,
    pub on: bool,
    pub env_found: bool,
    pub services: Vec<ServiceView>,
    pub procs: Vec<ProcView>,
    /// Commands not run and `.env` settings not acted on, with why.
    pub skipped: Vec<String>,
    /// Dev processes that could not start at the last turn-on.
    pub start_errors: Vec<String>,
    pub missing_vendor: bool,
    pub missing_node_modules: bool,
    pub install: Option<InstallView>,
    pub share: Option<crate::share::ShareView>,
    /// The `.env` switch (design §6.12).
    pub env_switch: locadev_core::envswitch::SwitchView,
    pub kind: SiteKind,
    /// "Start MariaDB with this site".
    pub mariadb: bool,
    /// "Send dumps to locaDev".
    pub dumps: bool,
    /// A Node site's dev server port.
    pub port: Option<u16>,
    /// A Node site's framework: "Next.js", "Nuxt", "Vite" or "unknown".
    pub framework: Option<String>,
    /// Why Share is not offered for this site.
    pub share_blocked: Option<String>,
    /// WordPress sites only.
    pub wordpress: Option<crate::wordpress::WpView>,
    /// "Run the scheduler" (Laravel).
    pub scheduler: bool,
    /// The Commands tab's last command.
    pub command: Option<crate::sitecmds::CommandView>,
    /// The Logs card's sources for this site's kind.
    pub logs: Vec<locadev_core::logs::LogSource>,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct OutputChunk {
    pub text: String,
    pub offset: u64,
}

/// The log file behind an output tab. Only the site's own process names,
/// `logs` and `install`: a tab never becomes a free path.
pub fn tab_path(
    dirs: &DataDirs,
    site: &Site,
    plan: &DevPlan,
    tab: &str,
) -> Result<PathBuf, String> {
    match tab {
        "logs" => Ok(site.path.join("storage").join("logs").join("laravel.log")),
        "install" => Ok(dirs.site_logs(&site.name).join("install.log")),
        locadev_core::sitecmd::COMMAND_TAB => Ok(dirs.site_logs(&site.name).join("command.log")),
        _ if plan.procs.iter().any(|p| p.name == tab) => {
            Ok(dirs.site_logs(&site.name).join(format!("{tab}.log")))
        }
        _ => Err(format!("{} has no output called {tab}", site.name)),
    }
}

/// Each planned dev process with its state in the supervisor.
pub fn proc_views(site: &str, plan: &DevPlan, status: &[ProcStatus]) -> Vec<ProcView> {
    plan.procs
        .iter()
        .map(|p| {
            let full = dev_proc_name(site, &p.name);
            let (state, last_lines) = match status.iter().find(|s| s.name == full).map(|s| &s.state)
            {
                Some(ProcState::Running { .. }) => ("running", vec![]),
                Some(ProcState::Crashed { last_lines }) => ("crashed", last_lines.clone()),
                Some(ProcState::Stopped) | None => ("stopped", vec![]),
            };
            ProcView {
                name: p.name.clone(),
                state: state.into(),
                last_lines,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use locadev_core::devscript::{DevProc, Program};

    fn plan() -> DevPlan {
        let p = |n: &str| DevProc {
            name: n.into(),
            program: Program::Php,
            args: vec![],
            env: vec![],
        };
        DevPlan {
            procs: vec![p("queue"), p("vite"), p("reverb")],
            skipped: vec![],
            fallback: false,
        }
    }

    fn site() -> Site {
        Site {
            name: "shop".into(),
            path: PathBuf::from("/sites/shop"),
            php: "8.4".into(),
            token: "t".into(),
            kind: None,
            mariadb: false,
            port: None,
            scheduler: false,
            dumps: false,
        }
    }

    #[test]
    fn output_tab_must_be_a_known_process() {
        let d = DataDirs::new("/data".into());
        for bad in ["../../etc", "", "queue/../../x", "Vite", "all"] {
            assert!(tab_path(&d, &site(), &plan(), bad).is_err(), "{bad}");
        }
        assert_eq!(
            tab_path(&d, &site(), &plan(), "vite").unwrap(),
            d.site_logs("shop").join("vite.log")
        );
        assert_eq!(
            tab_path(&d, &site(), &plan(), "logs").unwrap(),
            PathBuf::from("/sites/shop/storage/logs/laravel.log")
        );
        assert_eq!(
            tab_path(&d, &site(), &plan(), "install").unwrap(),
            d.site_logs("shop").join("install.log")
        );
        assert_eq!(
            tab_path(&d, &site(), &plan(), "command").unwrap(),
            d.site_logs("shop").join("command.log")
        );
    }

    #[test]
    fn proc_view_states_map_to_words() {
        let status = vec![
            ProcStatus {
                name: "site:shop:queue".into(),
                state: ProcState::Running { pid: 7 },
            },
            ProcStatus {
                name: "site:shop:vite".into(),
                state: ProcState::Crashed {
                    last_lines: vec!["Cannot find module vite".into()],
                },
            },
            ProcStatus {
                name: "site:blog:reverb".into(),
                state: ProcState::Running { pid: 8 },
            },
        ];
        assert_eq!(
            proc_views("shop", &plan(), &status),
            vec![
                ProcView {
                    name: "queue".into(),
                    state: "running".into(),
                    last_lines: vec![]
                },
                ProcView {
                    name: "vite".into(),
                    state: "crashed".into(),
                    last_lines: vec!["Cannot find module vite".into()]
                },
                ProcView {
                    name: "reverb".into(),
                    state: "stopped".into(),
                    last_lines: vec![]
                },
            ]
        );
    }

    #[test]
    fn install_view_serializes_for_the_window() {
        let v = InstallView {
            which: Install::Npm,
            running: false,
            ok: Some(true),
        };
        assert_eq!(
            serde_json::to_value(v).unwrap(),
            serde_json::json!({ "which": "npm", "running": false, "ok": true })
        );
    }

    #[test]
    fn batch_results_match_the_frontend_kinds() {
        let json = serde_json::to_value(vec![
            to_batch_item(Ok("blog".into())),
            to_batch_item(Err(SiteError::Name(NameError::Taken("shop".into())))),
            to_batch_item(Err(SiteError::Name(NameError::Empty))),
            to_batch_item(Err(SiteError::Other("gone".into()))),
        ])
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                { "kind": "added", "name": "blog" },
                { "kind": "taken", "name": "shop" },
                { "kind": "empty" },
                { "kind": "error", "message": "gone" }
            ])
        );
    }

    #[test]
    fn an_unusable_folder_name_asks_for_a_name() {
        let json = serde_json::to_value(to_add_error(SiteError::Name(NameError::Empty))).unwrap();
        assert_eq!(json, serde_json::json!({ "kind": "empty" }));
        let json =
            serde_json::to_value(to_add_error(SiteError::Name(NameError::Taken("a".into()))))
                .unwrap();
        assert_eq!(json, serde_json::json!({ "kind": "taken", "name": "a" }));
    }
}

/// Runs blocking site work off the main thread, then tells the window and the tray.
pub(crate) async fn with_sites<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&mut locadev_core::sites::Sites<crate::effects::RealEffects>) -> T + Send + 'static,
) -> T {
    let app2 = app.clone();
    let out = tauri::async_runtime::spawn_blocking(move || {
        let state = app2.state::<AppState>();
        let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut sites)
    })
    .await
    .expect("site task panicked");
    tray::refresh(&app);
    let _ = app.emit("sites-changed", ());
    out
}

/// Like `with_sites`, for reads: off the main thread (an add or a UAC prompt
/// can hold the lock for a while), and no change events.
pub(crate) async fn read_sites<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&AppState, &locadev_core::sites::Sites<crate::effects::RealEffects>) -> T
    + Send
    + 'static,
) -> T {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        f(&state, &sites)
    })
    .await
    .expect("site task panicked")
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> SettingsView {
    let (start_with_windows, start_with_windows_error) = start_with_windows_state();
    read_sites(app, move |state, sites| {
        use locadev_core::ports;
        let installed_php = crate::php::installed_php(&sites.dirs);
        let control_port = sites.cfg.settings.control_port;
        let list = ports::port_list(&installed_php, control_port, &sites.cfg.sites);
        let running: Vec<String> = sites
            .effects
            .running_pids()
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        let all: Vec<u16> = list.iter().map(|(p, _)| *p).collect();
        let taken = ports::check_ports(&all);
        let control_up = state.control_up.load(std::sync::atomic::Ordering::Relaxed);
        SettingsView {
            version: crate::VERSION.into(),
            commit: crate::COMMIT.into(),
            data_dir: sites.dirs.root.display().to_string(),
            default_php: sites.cfg.settings.default_php.clone(),
            projects_dir: sites.cfg.settings.projects_dir.display().to_string(),
            logs_dir: sites.dirs.logs().display().to_string(),
            start_with_windows,
            start_with_windows_error,
            installed_php,
            ports: ports::classify(list, &running, control_port, control_up, &taken),
        }
    })
    .await
}

/// On only when the Run value names this exe; an old exe's value reads off.
fn start_with_windows_state() -> (bool, Option<String>) {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            return (
                false,
                Some(format!("locaDev could not find its own exe: {e}")),
            );
        }
    };
    match crate::sys::autostart::get() {
        Ok(v) => (
            v.is_some_and(|v| locadev_core::autostart::is_ours(&v, &exe)),
            None,
        ),
        Err(e) => (
            false,
            Some(format!("Could not read the startup setting: {e}")),
        ),
    }
}

#[tauri::command]
pub async fn set_projects_dir(app: AppHandle, path: String) -> Result<(), String> {
    with_sites(app, move |sites| {
        sites
            .set_projects_dir(std::path::Path::new(path.trim()))
            .map_err(|e| e.to_string())
    })
    .await
}

/// On writes the Run value for this exe (replacing an old exe's); off removes it.
#[tauri::command]
pub async fn set_start_with_windows(on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if on {
            let exe = std::env::current_exe()
                .map_err(|e| format!("locaDev could not find its own exe: {e}"))?;
            crate::sys::autostart::set(&exe)
        } else {
            crate::sys::autostart::clear()
        }
        .map_err(|e| format!("Could not change the startup setting: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_data_folder(app: AppHandle) -> Result<(), String> {
    read_sites(app, |_, sites| {
        crate::open::open(&sites.dirs.root.display().to_string())
    })
    .await
}

#[tauri::command]
pub async fn open_logs_folder(app: AppHandle) -> Result<(), String> {
    read_sites(app, |_, sites| {
        let logs = sites.dirs.logs();
        std::fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
        crate::open::open(&logs.display().to_string())
    })
    .await
}

#[tauri::command]
pub async fn setup_status(app: AppHandle) -> setup::SetupStatus {
    read_sites(app, |state, sites| {
        let missing = missing_parts(&sites.dirs, &sites.cfg.settings.default_php);
        let needed = !missing.is_empty();
        let first_run = locadev_core::setup::first_run(&missing);
        let nginx_running = sites.effects.nginx_running();
        setup::SetupStatus {
            needed,
            first_run,
            busy_ports: if nginx_running {
                vec![]
            } else {
                setup::busy_ports()
            },
            nginx_running,
            error: state.startup_error.lock().unwrap().clone(),
            warnings: state.warnings.lock().unwrap().clone(),
        }
    })
    .await
}

#[tauri::command]
pub async fn run_setup(app: AppHandle) -> Result<(), String> {
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (dirs, php) = {
            let state = app2.state::<AppState>();
            let s = state.sites.lock().unwrap_or_else(|p| p.into_inner());
            (s.dirs.clone(), s.cfg.settings.default_php.clone())
        };
        let r = setup::run(&app2, &dirs, &php);
        *app2.state::<AppState>().startup_error.lock().unwrap() = r.as_ref().err().cloned();
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn start_services(app: AppHandle) -> Result<(), String> {
    let app2 = app.clone();
    let r = tauri::async_runtime::spawn_blocking(move || setup::start_services(&app2))
        .await
        .map_err(|e| e.to_string())?;
    *app.state::<AppState>().startup_error.lock().unwrap() = r.as_ref().err().cloned();
    r
}

#[tauri::command]
pub async fn list_sites(app: AppHandle) -> Vec<SiteView> {
    read_sites(app, |_, sites| {
        sites
            .cfg
            .sites
            .iter()
            .map(|s| SiteView {
                name: s.name.clone(),
                url: format!("https://{}.bas", s.name),
                path: s.path.display().to_string(),
                php: s.php.clone(),
                kind: s.kind(),
                on: sites.on.contains(&s.name),
                services: inspect(s)
                    .needs
                    .services
                    .iter()
                    .map(|v| v.label().to_string())
                    .collect(),
                share: crate::share::view_of(sites, &s.name, false),
            })
            .collect()
    })
    .await
}

#[tauri::command]
pub async fn site_details(app: AppHandle, name: String) -> Result<SiteDetails, String> {
    read_sites(app, move |state, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        let info = inspect(site);
        let status = sites.effects.sup.status();
        let running = |n: &str| {
            status
                .iter()
                .any(|p| p.name == n && matches!(p.state, ProcState::Running { .. }))
        };
        let mut skipped = info.dev.skipped.clone();
        let ini = sites.dirs.php(&site.php).join("php.ini");
        let phpredis = std::fs::read_to_string(ini)
            .is_ok_and(|t| locadev_core::phpini::extension_on(&t, "redis"));
        skipped.extend(
            info.needs
                .notes
                .iter()
                .filter(|n| !(phpredis && *n == locadev_core::services::PHPREDIS_NOTE))
                .cloned(),
        );
        Ok(SiteDetails {
            name: site.name.clone(),
            url: format!("https://{}.bas", site.name),
            path: site.path.display().to_string(),
            php: site.php.clone(),
            on: sites.on.contains(&site.name),
            env_found: info.env_found,
            services: info
                .needs
                .services
                .iter()
                .map(|s| ServiceView {
                    label: s.label().into(),
                    running: running(proc_name(*s)),
                })
                .collect(),
            procs: proc_views(&site.name, &info.dev, &status),
            skipped,
            start_errors: sites
                .dev_errors
                .get(&site.name)
                .cloned()
                .unwrap_or_default(),
            missing_vendor: info.missing_vendor,
            missing_node_modules: info.missing_node_modules,
            install: state.installs.lock().unwrap().get(&site.name).cloned(),
            share: crate::share::view_of(sites, &site.name, true),
            env_switch: locadev_core::envswitch::status(&sites.dirs, site),
            kind: site.kind(),
            mariadb: site.mariadb,
            dumps: site.dumps,
            port: site.port,
            framework: info.framework.map(|f| f.label().to_string()),
            share_blocked: locadev_core::sites::share_allowed(site.kind()).err(),
            logs: locadev_core::logs::sources(site.kind()),
            wordpress: crate::wordpress::wp_view(
                site,
                state
                    .wp_restores
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .get(&site.name)
                    .cloned(),
            ),
            scheduler: site.scheduler,
            command: state.commands.view(&site.name),
        })
    })
    .await
}

/// Output of one tab from `offset` on (whole lines; at most 64 KB at a time).
#[tauri::command]
pub async fn site_output(
    app: AppHandle,
    name: String,
    tab: String,
    offset: u64,
) -> Result<OutputChunk, String> {
    let path = read_sites(app, move |_, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        tab_path(&sites.dirs, site, &inspect(site).dev, &tab)
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || {
        let (text, offset) = read_from(&path, offset, 64 * 1024);
        OutputChunk { text, offset }
    })
    .await
    .map_err(|e| e.to_string())
}

/// `composer install` or `npm install` for a site, on its own thread.
#[tauri::command]
pub async fn install_deps(app: AppHandle, name: String, which: Install) -> Result<(), String> {
    let app2 = app.clone();
    let job = read_sites(app, move |state, sites| {
        let site = sites
            .cfg
            .site(&name)
            .ok_or("there is no such site")?
            .clone();
        sites.check_unlocked(&name)?;
        crate::install::begin(&state.installs, &site.name, which)?;
        Ok::<_, String>((sites.dirs.clone(), site))
    })
    .await?;
    std::thread::spawn(move || crate::install::run(&app2, job.0, job.1, which));
    Ok(())
}

#[tauri::command]
pub async fn add_site(
    app: AppHandle,
    path: String,
    wanted: Option<String>,
) -> Result<String, AddError> {
    with_sites(app, move |s| {
        s.add(&PathBuf::from(path), wanted.as_deref())
            .map(|site| site.name)
            .map_err(to_add_error)
    })
    .await
}

/// Folders dropped together: one hosts change, so one Windows prompt.
#[tauri::command]
pub async fn add_sites(app: AppHandle, paths: Vec<String>) -> Vec<BatchItem> {
    let folders: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    with_sites(app, move |s| {
        s.add_many(&folders)
            .into_iter()
            .map(to_batch_item)
            .collect()
    })
    .await
}

/// What a folder holds before it is added: is it a project, or does it
/// hold projects? Reads only.
#[tauri::command]
pub async fn look_inside(app: AppHandle, path: String) -> Result<Inside, String> {
    let added: Vec<PathBuf> = read_sites(app, |_, s| {
        s.cfg.sites.iter().map(|x| x.path.clone()).collect()
    })
    .await;
    tauri::async_runtime::spawn_blocking(move || {
        locadev_core::inside::look_inside(&PathBuf::from(path), &added)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn remove_site(app: AppHandle, name: String) -> Result<(), String> {
    let site = name.clone();
    let r = with_sites(app.clone(), move |s| {
        s.remove(&name).map_err(|e| e.to_string())
    })
    .await;
    app.state::<AppState>()
        .commands
        .after_switch(&site, false, &r);
    r
}

#[tauri::command]
pub async fn set_site_on(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    let site = name.clone();
    let r = with_sites(app.clone(), move |s| {
        s.set_on(&name, on).map_err(|e| e.to_string())
    })
    .await;
    app.state::<AppState>().commands.after_switch(&site, on, &r);
    r
}

/// Change type on the details page; an on site restarts as the new type.
#[tauri::command]
pub async fn set_site_kind(app: AppHandle, name: String, kind: SiteKind) -> Result<(), String> {
    with_sites(app, move |s| {
        s.set_kind(&name, kind).map_err(|e| e.to_string())
    })
    .await
}

/// "Start MariaDB with this site"; an on site restarts.
#[tauri::command]
pub async fn set_site_mariadb(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    with_sites(app, move |s| {
        s.set_mariadb(&name, on).map_err(|e| e.to_string())
    })
    .await
}

/// Points the site's `.env` at locaDev's services, or puts it back. Returns
/// the keys left as they are because the owner changed them.
#[tauri::command]
pub async fn set_env_switch(app: AppHandle, name: String, on: bool) -> Result<Vec<String>, String> {
    with_sites(app, move |s| {
        s.set_env_switch(&name, on).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn open_site(app: AppHandle, name: String) -> Result<(), String> {
    read_sites(app, move |_, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        crate::open::open(&format!("https://{}.bas", site.name))
    })
    .await
}

#[tauri::command]
pub async fn open_folder(app: AppHandle, name: String) -> Result<(), String> {
    read_sites(app, move |_, sites| {
        let site = sites.cfg.site(&name).ok_or("there is no such site")?;
        crate::open::open(&site.path.display().to_string())
    })
    .await
}

/// Mailpit's inbox in the browser, when the window can't show it.
#[tauri::command]
pub async fn open_mail_inbox() -> Result<(), String> {
    crate::open::open(crate::open::MAIL_INBOX)
}

#[tauri::command]
pub fn update_status(state: State<'_, crate::update::UpdateState>) -> crate::update::UpdateStatus {
    state.status.lock().unwrap().clone()
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<crate::update::UpdateStatus, String> {
    tauri::async_runtime::spawn_blocking(move || crate::update::check(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || crate::update::install(&app))
        .await
        .map_err(|e| e.to_string())?
}
