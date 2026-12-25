//! Self-update (design §6.10): fetch `main` into the app's own source folder,
//! build it at below-normal priority, and only after a good build swap the exe
//! and restart. The commands themselves come from core (`update`).

use crate::{AppState, setup};
use locadev_core::gate::Work;
use locadev_core::update::{
    Cmd, CmdRunner, Found, Missing, SwapStep, build_cmds, build_then_swap, count_cmd, fetch_cmds,
    known_commit_cmd, missing_build_tools, new_commits_cmd, notes_from_subjects, short_commit_cmd,
    swap_plan, version_config_json, version_from_count,
};
use serde::Serialize;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};

/// Set by `--after-update`: turn the remembered sites back on after start.
pub static AFTER_UPDATE: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
}

#[derive(Serialize, Clone, Default)]
pub struct UpdateStatus {
    pub current: String,
    pub commit: String,
    pub available: Option<UpdateInfo>,
    pub missing: Vec<Missing>,
    /// Seconds since 1970 of the last check.
    pub last_check: Option<u64>,
    pub error: Option<String>,
    pub running: bool,
}

#[derive(Default)]
pub struct UpdateState {
    pub status: Mutex<UpdateStatus>,
    pub busy: AtomicBool,
    /// Held while a check runs.
    pub checking: Mutex<()>,
}

#[cfg(windows)]
fn flags(cmd: &mut Command, below_normal: bool) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
    cmd.creation_flags(
        CREATE_NO_WINDOW
            | if below_normal {
                BELOW_NORMAL_PRIORITY_CLASS
            } else {
                0
            },
    );
}

#[cfg(not(windows))]
fn flags(_cmd: &mut Command, _below_normal: bool) {}

fn command(c: &Cmd, below_normal: bool) -> Command {
    let mut cmd = Command::new(&c.program);
    cmd.args(&c.args).current_dir(&c.cwd).stdin(Stdio::null());
    for (k, v) in &c.env {
        cmd.env(k, v);
    }
    flags(&mut cmd, below_normal);
    cmd
}

/// stdout of a short command, or its error output.
fn output(c: &Cmd) -> Result<String, String> {
    let out = command(c, false)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", c.program))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Runs the build steps with their output streamed line by line.
pub(crate) struct Runner;

impl CmdRunner for Runner {
    fn run(&mut self, c: &Cmd, line: &mut dyn FnMut(&str)) -> anyhow::Result<()> {
        line(&format!("> {} {}", c.program, c.args.join(" ")));
        let mut child = command(c, true)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| anyhow::anyhow!("cannot run {}: {e}", c.program))?;
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let readers: Vec<_> = [
            child
                .stdout
                .take()
                .map(|o| Box::new(o) as Box<dyn std::io::Read + Send>),
            child
                .stderr
                .take()
                .map(|o| Box::new(o) as Box<dyn std::io::Read + Send>),
        ]
        .into_iter()
        .flatten()
        .map(|r| {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for l in BufReader::new(r).lines().map_while(Result::ok) {
                    let _ = tx.send(l);
                }
            })
        })
        .collect();
        drop(tx);
        for l in rx {
            line(&l);
        }
        for r in readers {
            let _ = r.join();
        }
        let status = child.wait()?;
        anyhow::ensure!(status.success(), "{} stopped with {status}", c.program);
        Ok(())
    }
}

/// How long a git step of the update may take before it is stopped.
/// (A first clone over a slow line is the longest case.)
const GIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

/// Like `output`, but stops the command when it takes longer than `limit`.
fn output_within(c: &Cmd, limit: std::time::Duration) -> Result<String, String> {
    let out = capture_within(c, limit)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Runs a short command (no window) and returns all it printed and its
/// exit status; stops it when it takes longer than `limit`.
pub(crate) fn capture_within(
    c: &Cmd,
    limit: std::time::Duration,
) -> Result<std::process::Output, String> {
    let mut child = command(c, false)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", c.program))?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} did not answer within {} seconds",
                    c.program,
                    limit.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    }
    child.wait_with_output().map_err(|e| e.to_string())
}

fn run_ok(c: &Cmd) -> bool {
    command(c, false)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn probe(program: &str) -> Option<String> {
    let c = Cmd {
        program: program.into(),
        args: vec!["--version".into()],
        cwd: std::env::temp_dir(),
        env: vec![],
    };
    output(&c).ok()
}

pub fn found_tools() -> Found {
    let npm_major = probe(locadev_core::update::npm_program())
        .and_then(|v| v.trim().split('.').next().and_then(|m| m.parse().ok()));
    let msvc = std::env::var_os("ProgramFiles(x86)")
        .map(|pf| PathBuf::from(pf).join("Microsoft Visual Studio/Installer/vswhere.exe"))
        .filter(|p| p.is_file())
        .and_then(|vswhere| {
            let c = Cmd {
                program: vswhere.to_string_lossy().into_owned(),
                args: [
                    "-products",
                    "*",
                    "-requires",
                    "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                    "-property",
                    "installationPath",
                ]
                .map(String::from)
                .to_vec(),
                cwd: std::env::temp_dir(),
                env: vec![],
            };
            output(&c).ok()
        })
        .is_some_and(|o| !o.trim().is_empty());
    Found {
        git: probe("git").is_some(),
        node: probe("node").is_some(),
        npm_major,
        cargo: probe("cargo").is_some(),
        rustup: probe("rustup").is_some(),
        msvc,
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn source(app: &AppHandle) -> PathBuf {
    let state = app.state::<AppState>();
    let s = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    s.dirs.source()
}

/// Fetches and lists new commits. Errors (offline, no access) go in the status.
pub fn check(app: &AppHandle) -> UpdateStatus {
    let state = app.state::<UpdateState>();
    // The update fetches itself; and an hourly check may meet a manual one.
    let Ok(_one_at_a_time) = state.checking.try_lock() else {
        return state.status.lock().unwrap().clone();
    };
    if state.busy.load(Ordering::SeqCst) {
        return state.status.lock().unwrap().clone();
    }
    let mut st = UpdateStatus {
        current: crate::VERSION.into(),
        commit: crate::COMMIT.into(),
        missing: missing_build_tools(&found_tools()),
        last_check: Some(now()),
        running: app.state::<UpdateState>().busy.load(Ordering::SeqCst),
        ..Default::default()
    };
    let src = source(app);
    let result = (|| -> Result<Option<UpdateInfo>, String> {
        for c in fetch_cmds(&src) {
            output_within(&c, GIT_TIMEOUT)
                .map_err(|e| format!("could not fetch new versions: {e}"))?;
        }
        let known = run_ok(&known_commit_cmd(&src, crate::COMMIT));
        let log = output(&new_commits_cmd(&src, crate::COMMIT, known))?;
        let subjects: Vec<String> = log
            .lines()
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        if subjects.is_empty() {
            return Ok(None);
        }
        let count: u32 = output(&count_cmd(&src))?
            .trim()
            .parse()
            .map_err(|_| "bad commit count")?;
        Ok(Some(UpdateInfo {
            version: version_from_count(count),
            notes: notes_from_subjects(&subjects),
        }))
    })();
    match result {
        Ok(a) => st.available = a,
        Err(e) => st.error = Some(e),
    }
    *app.state::<UpdateState>().status.lock().unwrap() = st.clone();
    let _ = app.emit("update-status", st.clone());
    st
}

/// On start and hourly.
pub fn start_checks(app: AppHandle) {
    std::thread::spawn(move || {
        loop {
            check(&app);
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    });
}

fn apply_swap(steps: &[SwapStep]) -> Result<(), String> {
    let mut renamed: Option<(PathBuf, PathBuf)> = None;
    for step in steps {
        let r = match step {
            SwapStep::Remove(p) => match std::fs::remove_file(p) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    // Still running (an earlier version not yet gone): Windows
                    // lets a running exe be renamed, so move it aside and
                    // remove it at a later start.
                    let aside = p.with_file_name(format!("locadev.old-{}.exe", now_nanos()));
                    std::fs::rename(p, aside).or(Err(e))
                }
                _ => Ok(()),
            },
            SwapStep::Rename(a, b) => {
                std::fs::rename(a, b).inspect(|_| renamed = Some((a.clone(), b.clone())))
            }
            SwapStep::Copy(a, b) => std::fs::copy(a, b).map(|_| ()),
        };
        if let Err(e) = r {
            // Put the running version back.
            if let Some((current, previous)) = &renamed {
                let _ = std::fs::rename(previous, current);
            }
            return Err(format!("the new version could not be put in place: {e}"));
        }
    }
    Ok(())
}

fn now_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Removes exes an earlier swap moved aside (best effort: one still running stays).
pub fn remove_old_exes(install_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(install_dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("locadev.old-") && name.ends_with(".exe") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Takes a finished swap back: the new copy goes, `previous` becomes current
/// again. (Windows lets a running exe be renamed, so this works from it.)
fn undo_swap(install_dir: &Path) -> Result<(), String> {
    let current = install_dir.join("locadev.exe");
    let previous = install_dir.join("locadev.previous.exe");
    std::fs::remove_file(&current).map_err(|e| e.to_string())?;
    std::fs::rename(&previous, &current).map_err(|e| e.to_string())
}

/// Starts the new exe outside the Job Object, so it outlives this one.
fn start_new(exe: &Path) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    cmd.args([
        "--after-update",
        "--wait-pid",
        &std::process::id().to_string(),
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        cmd.creation_flags(CREATE_BREAKAWAY_FROM_JOB);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("the new version did not start: {e}"))
}

/// Builds and installs. Blocking: call off the main thread.
pub fn install(app: &AppHandle) -> Result<(), String> {
    let _pass = app
        .state::<crate::AppState>()
        .gate
        .begin(Work::Update)
        .map_err(|w| match w {
            Work::NewSite => {
                "A new site is being made. Wait until it is done, then update.".to_string()
            }
            Work::Update => "an update is already running".to_string(),
            Work::Php => {
                "PHP is being installed or changed. Wait until it is done, then update.".to_string()
            }
            Work::Import => {
                "A database is being brought in. Wait until it is done, then update.".to_string()
            }
            Work::Backup => {
                "A site is being backed up or restored. Wait until it is done, then update."
                    .to_string()
            }
        })?;
    let st = app.state::<UpdateState>();
    st.busy.store(true, Ordering::SeqCst);
    // Waits for a check that is fetching right now; later checks skip while busy.
    let r = {
        let _no_check = st.checking.lock().unwrap_or_else(|p| p.into_inner());
        install_inner(app)
    };
    st.busy.store(false, Ordering::SeqCst);
    let _ = app.emit(
        "update-state",
        if r.is_ok() { "restarting" } else { "failed" },
    );
    r
}

fn install_inner(app: &AppHandle) -> Result<(), String> {
    let missing = missing_build_tools(&found_tools());
    if !missing.is_empty() {
        let names: Vec<&str> = missing.iter().map(|m| m.name.as_str()).collect();
        return Err(format!(
            "these build tools are missing: {}",
            names.join(", ")
        ));
    }
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let install_dir = current.parent().ok_or("no install folder")?.to_path_buf();
    let src = source(app);
    let built = src
        .join("target")
        .join("release")
        .join(locadev_core::setup::exe_name("locadev"));
    if built == current {
        return Err(
            "this copy runs from the build folder; install it with install.ps1 first".into(),
        );
    }
    let data_root = src.parent().ok_or("no data folder")?.to_path_buf();
    let _ = app.emit("update-state", "building");

    for c in fetch_cmds(&src) {
        output_within(&c, GIT_TIMEOUT).map_err(|e| format!("could not fetch: {e}"))?;
    }
    let count: u32 = output(&count_cmd(&src))?
        .trim()
        .parse()
        .map_err(|_| "bad commit count")?;
    let commit = output(&short_commit_cmd(&src))?.trim().to_string();
    let version = version_from_count(count);
    let version_file = data_root.join("build-version.json");
    std::fs::write(&version_file, version_config_json(&version)).map_err(|e| e.to_string())?;
    let https_git = run_ok(&Cmd {
        program: "git".into(),
        args: [
            "ls-remote",
            "https://github.com/BasAalders/family-ui.git",
            "HEAD",
        ]
        .map(String::from)
        .to_vec(),
        cwd: src.clone(),
        env: vec![],
    });
    let build = build_cmds(&src, &version, &commit, &version_file, https_git);

    let logs = data_root.join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let mut log =
        std::fs::File::create(logs.join("update-build.log")).map_err(|e| e.to_string())?;
    let mut line = |l: &str| {
        let _ = writeln!(log, "{l}");
        let _ = app.emit("update-log", l.to_string());
    };

    let mut was_on: Vec<String> = Vec::new();
    let swap = || -> anyhow::Result<()> {
        let _ = app.emit("update-state", "swapping");
        let state = app.state::<AppState>();
        let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
        let on: Vec<String> = sites.on.iter().cloned().collect();
        was_on = on.clone();
        sites.cfg.settings.resume_after_update = on.clone();
        sites.cfg.save(&sites.dirs.config_file())?;
        sites.effects.stop_all();
        sites.on.clear();
        drop(sites);
        if let Err(e) = apply_swap(&swap_plan(&install_dir, &built)) {
            // The old version stays: bring its sites back.
            let _ = setup::start_services(app);
            resume(app, on);
            anyhow::bail!(e);
        }
        Ok(())
    };
    build_then_swap(&mut Runner, &build, &mut line, swap).map_err(|e| {
        format!("the update did not finish and nothing changed: {e:#}. The build log is in logs\\update-build.log.")
    })?;

    if let Err(e) = start_new(&current) {
        // Keep this version running rather than leave everything stopped.
        let undo = undo_swap(&install_dir);
        let _ = setup::start_services(app);
        resume(app, was_on);
        return Err(match undo {
            Ok(()) => format!("{e}. This version stays; the update was taken back."),
            Err(u) => format!(
                "{e}. Putting this version back also failed ({u}); reinstall with install.ps1."
            ),
        });
    }
    app.exit(0);
    Ok(())
}

/// Turns `names` on again (after an update, or after a failed swap).
pub fn resume(app: &AppHandle, names: Vec<String>) {
    let state = app.state::<AppState>();
    for name in names {
        let r = state
            .sites
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .set_on(&name, true);
        if let Err(e) = r {
            let _ = app.emit("site-error", e.to_string());
        }
    }
}

/// At start: the list saved before an update restart, cleared either way.
pub fn take_resume_list(app: &AppHandle) -> Vec<String> {
    let state = app.state::<AppState>();
    let mut sites = state.sites.lock().unwrap_or_else(|p| p.into_inner());
    let list = std::mem::take(&mut sites.cfg.settings.resume_after_update);
    if !list.is_empty() {
        let _ = sites.cfg.save(&sites.dirs.config_file());
    }
    if AFTER_UPDATE.load(Ordering::SeqCst) {
        list
    } else {
        vec![]
    }
}

/// `--wait-pid <pid>`: wait (up to a minute) for the old version to exit,
/// before the single-instance check would hand over to it.
pub fn wait_for_pid(args: &[String]) {
    let Some(i) = args.iter().position(|a| a == "--wait-pid") else {
        return;
    };
    let Some(pid) = args.get(i + 1).and_then(|p| p.parse::<u32>().ok()) else {
        return;
    };
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
        };
        // SAFETY: the handle is checked and closed once.
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                WaitForSingleObject(h, 60_000);
                let _ = CloseHandle(h);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = pid;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_copy_puts_the_running_exe_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(dir.join("locadev.exe"), "old").unwrap();
        std::fs::write(dir.join("locadev.previous.exe"), "older").unwrap();
        let missing_build = dir.join("nope/locadev.exe");
        assert!(apply_swap(&swap_plan(dir, &missing_build)).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.join("locadev.exe")).unwrap(),
            "old"
        );
    }

    #[test]
    fn good_swap_keeps_previous() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(dir.join("locadev.exe"), "old").unwrap();
        let built = dir.join("built.exe");
        std::fs::write(&built, "new").unwrap();
        apply_swap(&swap_plan(dir, &built)).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("locadev.exe")).unwrap(),
            "new"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("locadev.previous.exe")).unwrap(),
            "old"
        );
    }

    #[test]
    fn undo_swap_puts_the_old_exe_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(dir.join("locadev.exe"), "old").unwrap();
        let built = dir.join("built.exe");
        std::fs::write(&built, "new").unwrap();
        apply_swap(&swap_plan(dir, &built)).unwrap();
        undo_swap(dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("locadev.exe")).unwrap(),
            "old"
        );
        assert!(!dir.join("locadev.previous.exe").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_command_that_hangs_is_stopped() {
        let c = Cmd {
            program: "sleep".into(),
            args: vec!["10".into()],
            cwd: std::env::temp_dir(),
            env: vec![],
        };
        let started = std::time::Instant::now();
        let err = output_within(&c, std::time::Duration::from_millis(300)).unwrap_err();
        assert!(err.contains("did not answer"), "{err}");
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
    }

    #[test]
    fn a_previous_exe_that_cannot_be_deleted_is_moved_aside() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(dir.join("locadev.exe"), "old").unwrap();
        // Stands in for a previous.exe that is still running (cannot be deleted).
        std::fs::create_dir(dir.join("locadev.previous.exe")).unwrap();
        let built = dir.join("built.exe");
        std::fs::write(&built, "new").unwrap();
        apply_swap(&swap_plan(dir, &built)).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("locadev.exe")).unwrap(),
            "new"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("locadev.previous.exe")).unwrap(),
            "old"
        );
        let aside = std::fs::read_dir(dir)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("locadev.old-")
            })
            .count();
        assert_eq!(aside, 1);
    }

    #[test]
    fn old_exes_moved_aside_are_removed_later() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(dir.join("locadev.old-1.exe"), "x").unwrap();
        std::fs::write(dir.join("locadev.exe"), "me").unwrap();
        std::fs::write(dir.join("notes.txt"), "keep").unwrap();
        remove_old_exes(dir);
        assert!(!dir.join("locadev.old-1.exe").exists());
        assert!(dir.join("locadev.exe").exists() && dir.join("notes.txt").exists());
    }
}
