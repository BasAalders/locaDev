//! A `Spawner` over `std::process`. On Windows the app puts itself into a Job
//! Object at start (src-tauri `sys::job`), so every child is in it too.

use crate::supervisor::{ProcSpec, Spawner};
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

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
        cmd.args(&s.args)
            .current_dir(&s.cwd)
            .envs(s.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err);
        let child = quiet(&mut cmd)
            .spawn()
            .with_context(|| format!("cannot start {}", s.exe.display()))?;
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
        let status = quiet(&mut cmd)
            .status()
            .with_context(|| format!("cannot run {}", exe.display()))?;
        anyhow::ensure!(status.success(), "{} exited with {status}", exe.display());
        Ok(())
    }

    fn kill_tree(&self, pid: u32) -> Result<()> {
        let Some(mut child) = self.children.lock().unwrap().remove(&pid) else {
            return Ok(());
        };
        #[cfg(windows)]
        {
            // The whole tree (nginx's workers too). Arguments, not a shell string.
            let mut cmd = Command::new("taskkill");
            cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let _ = quiet(&mut cmd).status();
        }
        let _ = child.kill();
        let _ = child.wait();
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::supervisor::Supervisor;
    use std::time::Duration;

    fn sh(name: &str, script: &str, log: &Path) -> ProcSpec {
        ProcSpec {
            name: name.into(),
            exe: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            cwd: log.parent().unwrap().into(),
            env: vec![("LOCADEV_TEST".into(), "hello".into())],
            log: log.into(),
            graceful: None,
        }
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
}
