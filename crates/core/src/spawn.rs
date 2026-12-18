//! A `Spawner` over `std::process`. On Windows the app puts itself into a Job
//! Object at start (src-tauri `sys::job`), so every child is in it too.

use crate::supervisor::{ProcSpec, Spawner};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Default)]
pub struct StdSpawner {
    children: Mutex<HashMap<u32, Child>>,
}

/// No console window, own process group (Windows); nothing on other OSes.
pub fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    cmd
}

/// `cmd.spawn()`, waiting out Linux's "text file busy" (a script still open
/// for writing in a process that is about to exec) for up to half a second.
/// Windows never returns it.
pub fn start(cmd: &mut Command) -> std::io::Result<Child> {
    const ETXTBSY: i32 = 26;
    let mut tries = 0;
    loop {
        match cmd.spawn() {
            Err(e) if cfg!(unix) && e.raw_os_error() == Some(ETXTBSY) && tries < 25 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            r => return r,
        }
    }
}

impl Spawner for StdSpawner {
    fn spawn(&self, s: &ProcSpec) -> Result<u32> {
        if let Some(dir) = s.log.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&s.log)
            .with_context(|| format!("cannot open the log {}", s.log.display()))?;
        let err = out.try_clone()?;
        let mut cmd = Command::new(&s.exe);
        apply_env(&mut cmd, s);
        cmd.args(&s.args)
            .current_dir(&s.cwd)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err);
        let child =
            start(quiet(&mut cmd)).with_context(|| format!("cannot start {}", s.exe.display()))?;
        let pid = child.id();
        self.children.lock().unwrap().insert(pid, child);
        Ok(pid)
    }

    fn alive(&self, pid: u32) -> bool {
        let mut children = self.children.lock().unwrap();
        let running = match children.get_mut(&pid) {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => return false,
        };
        if !running {
            // Reaped by try_wait; drop the handle too.
            children.remove(&pid);
        }
        running
    }

    fn run(&self, exe: &Path, args: &[String]) -> Result<()> {
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = start(quiet(&mut cmd))
            .and_then(|mut c| c.wait())
            .with_context(|| format!("cannot run {}", exe.display()))?;
        anyhow::ensure!(status.success(), "{} exited with {status}", exe.display());
        Ok(())
    }

    fn kill_tree(&self, pid: u32) -> Result<()> {
        let Some(mut child) = self.children.lock().unwrap().remove(&pid) else {
            return Ok(());
        };
        kill_tree_of(&mut child);
        Ok(())
    }
}

/// Kills a child and, on Windows, everything it started (nginx's workers,
/// Composer's git and unzip). Arguments, not a shell string.
pub fn kill_tree_of(child: &mut Child) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let _ = quiet(&mut cmd).status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// How a command run to the end went wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// A sentence: "stopped with exit code: 1", "cannot start …".
    Failed(String),
    Cancelled,
}

/// Runs `s` to the end with its output appended to `s.log`. Turning `cancel`
/// on kills its whole tree. A failure adds a `locaDev: …` line to the log.
pub fn run_to_end(s: &ProcSpec, cancel: &AtomicBool) -> std::result::Result<(), RunError> {
    let note = |text: &str| {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&s.log)
        {
            let _ = writeln!(f, "\nlocaDev: {text}");
        }
    };
    let failed = |text: String| {
        note(&text);
        RunError::Failed(text)
    };
    if let Some(dir) = s.log.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| RunError::Failed(format!("cannot make {}: {e}", dir.display())))?;
    }
    let out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&s.log)
        .map_err(|e| RunError::Failed(format!("cannot open the log {}: {e}", s.log.display())))?;
    let err = out
        .try_clone()
        .map_err(|e| RunError::Failed(e.to_string()))?;
    let mut cmd = Command::new(&s.exe);
    apply_env(&mut cmd, s);
    cmd.args(&s.args)
        .current_dir(&s.cwd)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    let mut child = start(quiet(&mut cmd))
        .map_err(|e| failed(format!("cannot start {}: {e}", s.exe.display())))?;
    loop {
        if cancel.load(Ordering::SeqCst) {
            kill_tree_of(&mut child);
            note("cancelled");
            return Err(RunError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(failed(format!("stopped with {status}"))),
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                kill_tree_of(&mut child);
                return Err(failed(format!("lost track of {}: {e}", s.exe.display())));
            }
        }
    }
}

/// The inherited variables (from `vars`) a process must not get.
pub fn inherited_to_drop(
    vars: impl Iterator<Item = std::ffi::OsString>,
    prefixes: &[String],
) -> Vec<std::ffi::OsString> {
    if prefixes.is_empty() {
        return Vec::new();
    }
    let upper: Vec<String> = prefixes.iter().map(|p| p.to_uppercase()).collect();
    vars.filter(|k| {
        let k = k.to_string_lossy().to_uppercase();
        upper.iter().any(|p| k.starts_with(p.as_str()))
    })
    .collect()
}

/// `s.env` on top of the inherited environment, minus its dropped prefixes.
fn apply_env(cmd: &mut Command, s: &ProcSpec) {
    for k in inherited_to_drop(std::env::vars_os().map(|(k, _)| k), &s.env_drop_prefixes) {
        cmd.env_remove(k);
    }
    cmd.envs(s.env.iter().map(|(k, v)| (k, v)));
}

#[cfg(test)]
mod env_tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn inherited_variables_with_a_dropped_prefix_are_found_in_any_case() {
        let vars = [
            "PATH",
            "TUNNEL_HOSTNAME",
            "tunnel_loglevel",
            "MY_TUNNEL_X",
            "TUNNEL",
        ]
        .map(OsString::from)
        .into_iter();
        assert_eq!(
            inherited_to_drop(vars, &["TUNNEL_".to_string()]),
            vec![
                OsString::from("TUNNEL_HOSTNAME"),
                OsString::from("tunnel_loglevel")
            ]
        );
        let none = ["TUNNEL_HOSTNAME"].map(OsString::from).into_iter();
        assert!(inherited_to_drop(none, &[]).is_empty());
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::supervisor::Supervisor;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    fn sh(name: &str, script: &str, log: &Path) -> ProcSpec {
        ProcSpec {
            name: name.into(),
            exe: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            cwd: log.parent().unwrap().into(),
            env: vec![("LOCADEV_TEST".into(), "hello".into())],
            env_drop_prefixes: vec![],
            log: log.into(),
            graceful: None,
        }
    }

    #[test]
    fn run_to_end_reports_failure_and_logs_it() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("logs/job.log");
        let cancel = AtomicBool::new(false);
        let r = run_to_end(&sh("job", "echo hi; exit 3", &log), &cancel);
        match r {
            Err(RunError::Failed(m)) => assert!(m.contains('3'), "{m}"),
            other => panic!("{other:?}"),
        }
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("hi\n"), "{text}");
        assert!(text.contains("locaDev: "), "{text}");
    }

    #[test]
    fn run_to_end_succeeds_and_appends() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("job.log");
        std::fs::write(&log, "before\n").unwrap();
        let cancel = AtomicBool::new(false);
        run_to_end(&sh("job", "echo after", &log), &cancel).unwrap();
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "before\nafter\n");
    }

    #[test]
    fn run_to_end_says_when_it_cannot_start() {
        let dir = tempfile::tempdir().unwrap();
        let mut spec = sh("job", "true", &dir.path().join("job.log"));
        spec.exe = dir.path().join("no-such-program");
        let r = run_to_end(&spec, &AtomicBool::new(false));
        assert!(matches!(r, Err(RunError::Failed(m)) if m.starts_with("cannot start")));
    }

    #[test]
    fn run_to_end_can_be_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("job.log");
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            c2.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        let started = std::time::Instant::now();
        let r = run_to_end(&sh("job", "sleep 30", &log), &cancel);
        assert_eq!(r, Err(RunError::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn spawn_writes_output_and_env_to_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("logs/a.log");
        let s = StdSpawner::default();
        let pid = s
            .spawn(&sh("a", "echo out $LOCADEV_TEST; echo err >&2", &log))
            .unwrap();
        for _ in 0..100 {
            if !s.alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!s.alive(pid));
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("out hello") && text.contains("err"), "{text}");
    }

    #[test]
    fn a_dropped_prefix_is_not_inherited_but_own_env_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("logs/d.log");
        let cancel = AtomicBool::new(false);
        let mut spec = sh("d", "echo home=[$HOME] test=[$LOCADEV_TEST]", &log);
        spec.env_drop_prefixes = vec!["home".into()];
        run_to_end(&spec, &cancel).unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("home=[] test=[hello]"), "{text}");
    }

    #[test]
    fn an_exited_child_is_let_go() {
        let dir = tempfile::tempdir().unwrap();
        let s = StdSpawner::default();
        let pid = s
            .spawn(&sh("c", "true", &dir.path().join("c.log")))
            .unwrap();
        for _ in 0..100 {
            if !s.alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!s.alive(pid));
        assert_eq!(
            s.children.lock().unwrap().len(),
            0,
            "handle kept after exit"
        );
        s.kill_tree(pid).unwrap();
    }

    #[test]
    fn kill_tree_stops_a_running_process() {
        let dir = tempfile::tempdir().unwrap();
        let s = StdSpawner::default();
        let pid = s
            .spawn(&sh("b", "sleep 30", &dir.path().join("b.log")))
            .unwrap();
        assert!(s.alive(pid));
        s.kill_tree(pid).unwrap();
        assert!(!s.alive(pid));
    }

    #[test]
    fn missing_exe_is_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut spec = sh("c", "", &dir.path().join("c.log"));
        spec.exe = dir.path().join("nope.exe");
        assert!(StdSpawner::default().spawn(&spec).is_err());
    }

    #[test]
    fn run_reports_failure() {
        let s = StdSpawner::default();
        s.run(Path::new("/bin/sh"), &["-c".into(), "exit 0".into()])
            .unwrap();
        assert!(
            s.run(Path::new("/bin/sh"), &["-c".into(), "exit 3".into()])
                .is_err()
        );
    }

    #[test]
    fn supervisor_with_real_processes() {
        let dir = tempfile::tempdir().unwrap();
        let mut sup =
            Supervisor::new(StdSpawner::default()).with_stop_timeout(Duration::from_millis(200));
        sup.start(sh("long", "sleep 30", &dir.path().join("l.log")))
            .unwrap();
        sup.stop_all();
        assert!(
            sup.status()
                .iter()
                .all(|p| p.state == crate::supervisor::ProcState::Stopped)
        );
    }

    /// Linux refuses to run a file that is open for writing (ETXTBSY). A test
    /// thread that forks while another test writes its script holds the file
    /// open for a moment; starting must wait that out.
    #[cfg(unix)]
    #[test]
    fn start_waits_out_a_script_that_is_still_open_for_writing() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("tool");
        let mut f = std::fs::File::create(&script).unwrap();
        f.write_all(b"#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Still open: a plain spawn fails with "text file busy".
        let busy = Command::new(&script).spawn().unwrap_err();
        assert_eq!(busy.raw_os_error(), Some(26));
        let closer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            drop(f);
        });
        let mut child = start(&mut Command::new(&script)).unwrap();
        assert!(child.wait().unwrap().success());
        closer.join().unwrap();
    }
}
