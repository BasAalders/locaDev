//! Keeps track of the child processes (nginx, php-cgi, …). How a process is
//! started and killed is the `Spawner`'s job: a Job Object on Windows, a fake in tests.

use anyhow::Result;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcSpecStop {
    pub exe: PathBuf,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcSpec {
    pub name: String,
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// Inherited variables whose name starts with one of these (any case)
    /// are not passed on, e.g. `TUNNEL_` for cloudflared.
    pub env_drop_prefixes: Vec<String>,
    pub log: PathBuf,
    /// How to ask the process to stop (e.g. `nginx -s quit`); `None` = kill it.
    pub graceful: Option<ProcSpecStop>,
}

pub trait Spawner {
    fn spawn(&self, s: &ProcSpec) -> Result<u32>;
    fn alive(&self, pid: u32) -> bool;
    /// Runs a command to the end (used for graceful stops).
    fn run(&self, exe: &Path, args: &[String]) -> Result<()>;
    fn kill_tree(&self, pid: u32) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcState {
    Running { pid: u32 },
    Stopped,
    Crashed { last_lines: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcStatus {
    pub name: String,
    pub state: ProcState,
}

/// How long a graceful stop may take before the process tree is killed.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(5);
/// Log lines shown for a crashed process.
pub const CRASH_LINES: usize = 20;

pub struct Supervisor<S: Spawner> {
    spawner: S,
    stop_timeout: Duration,
    procs: Vec<(ProcSpec, Option<u32>)>,
}

impl<S: Spawner> Supervisor<S> {
    pub fn new(spawner: S) -> Self {
        Supervisor {
            spawner,
            stop_timeout: STOP_TIMEOUT,
            procs: Vec::new(),
        }
    }

    pub fn with_stop_timeout(mut self, t: Duration) -> Self {
        self.stop_timeout = t;
        self
    }

    pub fn spawner(&self) -> &S {
        &self.spawner
    }

    /// Starts `s` unless a process with that name is running.
    pub fn start(&mut self, s: ProcSpec) -> Result<()> {
        if let Some(i) = self.procs.iter().position(|(p, _)| p.name == s.name) {
            if let (_, Some(pid)) = &self.procs[i]
                && self.spawner.alive(*pid)
            {
                return Ok(());
            }
            // Stopped or crashed: start it again, now last in start order.
            self.procs.remove(i);
        }
        let pid = self.spawner.spawn(&s)?;
        self.procs.push((s, Some(pid)));
        Ok(())
    }

    /// Graceful stop, then kill the tree after the timeout.
    pub fn stop(&mut self, name: &str) -> Result<()> {
        let Some(entry) = self.procs.iter_mut().find(|(p, _)| p.name == name) else {
            return Ok(());
        };
        let Some(pid) = entry.1.take() else {
            return Ok(());
        };
        if !self.spawner.alive(pid) {
            return Ok(());
        }
        if let Some(g) = &entry.0.graceful {
            // A failed graceful command just means we go straight to the kill.
            let _ = self.spawner.run(&g.exe, &g.args);
            let deadline = std::time::Instant::now() + self.stop_timeout;
            while self.spawner.alive(pid) && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            if !self.spawner.alive(pid) {
                return Ok(());
            }
        }
        self.spawner.kill_tree(pid)
    }

    /// Stops everything, last started first.
    pub fn stop_all(&mut self) {
        let names: Vec<String> = self
            .procs
            .iter()
            .rev()
            .map(|(p, _)| p.name.clone())
            .collect();
        for n in names {
            let _ = self.stop(&n);
        }
    }

    pub fn status(&self) -> Vec<ProcStatus> {
        self.procs
            .iter()
            .map(|(spec, pid)| ProcStatus {
                name: spec.name.clone(),
                state: match pid {
                    None => ProcState::Stopped,
                    Some(pid) if self.spawner.alive(*pid) => ProcState::Running { pid: *pid },
                    Some(_) => ProcState::Crashed {
                        last_lines: last_lines(&spec.log, CRASH_LINES),
                    },
                },
            })
            .collect()
    }
}

/// The last `n` lines of a log file (empty if it can't be read).
fn last_lines(path: &Path, n: usize) -> Vec<String> {
    let bytes = std::fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..]
        .iter()
        .map(|l| l.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    #[derive(Default)]
    struct Fake {
        next_pid: RefCell<u32>,
        alive: RefCell<BTreeSet<u32>>,
        /// Whether a graceful stop makes the process exit.
        graceful_works: bool,
        calls: RefCell<Vec<String>>,
    }

    impl Spawner for Fake {
        fn spawn(&self, s: &ProcSpec) -> Result<u32> {
            *self.next_pid.borrow_mut() += 1;
            let pid = *self.next_pid.borrow();
            self.alive.borrow_mut().insert(pid);
            self.calls.borrow_mut().push(format!("spawn {}", s.name));
            Ok(pid)
        }
        fn alive(&self, pid: u32) -> bool {
            self.alive.borrow().contains(&pid)
        }
        fn run(&self, exe: &Path, args: &[String]) -> Result<()> {
            self.calls
                .borrow_mut()
                .push(format!("run {} {}", exe.display(), args.join(" ")));
            if self.graceful_works {
                self.alive.borrow_mut().clear();
            }
            Ok(())
        }
        fn kill_tree(&self, pid: u32) -> Result<()> {
            self.alive.borrow_mut().remove(&pid);
            self.calls.borrow_mut().push(format!("kill {pid}"));
            Ok(())
        }
    }

    fn spec(name: &str, graceful: bool) -> ProcSpec {
        ProcSpec {
            name: name.into(),
            exe: format!("{name}.exe").into(),
            args: vec![],
            cwd: ".".into(),
            env: vec![],
            env_drop_prefixes: vec![],
            log: format!("{name}.log").into(),
            graceful: graceful.then(|| ProcSpecStop {
                exe: "nginx.exe".into(),
                args: vec!["-s".into(), "quit".into()],
            }),
        }
    }

    fn sup(graceful_works: bool) -> Supervisor<Fake> {
        Supervisor::new(Fake {
            graceful_works,
            ..Fake::default()
        })
        .with_stop_timeout(Duration::from_millis(50))
    }

    fn calls(s: &Supervisor<Fake>) -> Vec<String> {
        s.spawner().calls.borrow().clone()
    }

    #[test]
    fn start_twice_spawns_once() {
        let mut s = sup(true);
        s.start(spec("nginx", true)).unwrap();
        s.start(spec("nginx", true)).unwrap();
        assert_eq!(calls(&s), vec!["spawn nginx"]);
        assert_eq!(s.status()[0].state, ProcState::Running { pid: 1 });
    }

    #[test]
    fn stop_uses_graceful_then_kill_after_timeout() {
        let mut s = sup(false);
        s.start(spec("nginx", true)).unwrap();
        s.stop("nginx").unwrap();
        assert_eq!(
            calls(&s),
            vec!["spawn nginx", "run nginx.exe -s quit", "kill 1"]
        );
        assert_eq!(s.status()[0].state, ProcState::Stopped);
    }

    #[test]
    fn graceful_stop_that_works_does_not_kill() {
        let mut s = sup(true);
        s.start(spec("nginx", true)).unwrap();
        s.stop("nginx").unwrap();
        assert_eq!(calls(&s), vec!["spawn nginx", "run nginx.exe -s quit"]);
    }

    #[test]
    fn stop_without_graceful_kills() {
        let mut s = sup(true);
        s.start(spec("php-8.4-0", false)).unwrap();
        s.stop("php-8.4-0").unwrap();
        assert_eq!(calls(&s), vec!["spawn php-8.4-0", "kill 1"]);
    }

    #[test]
    fn stopped_process_can_start_again() {
        let mut s = sup(true);
        s.start(spec("a", false)).unwrap();
        s.stop("a").unwrap();
        s.start(spec("a", false)).unwrap();
        assert_eq!(s.status()[0].state, ProcState::Running { pid: 2 });
    }

    #[test]
    fn stop_all_reverse_order() {
        let mut s = sup(true);
        for n in ["a", "b", "c"] {
            s.start(spec(n, false)).unwrap();
        }
        s.stop_all();
        assert_eq!(
            calls(&s)[3..],
            ["kill 3".to_string(), "kill 2".into(), "kill 1".into()]
        );
        assert!(s.status().iter().all(|p| p.state == ProcState::Stopped));
    }

    #[test]
    fn crashed_process_reports_last_log_lines() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("php.log");
        let text: String = (1..=30).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&log, text).unwrap();
        let mut s = sup(true);
        s.start(ProcSpec {
            log,
            ..spec("php", false)
        })
        .unwrap();
        s.spawner().alive.borrow_mut().clear();
        let expected: Vec<String> = (11..=30).map(|i| format!("line {i}")).collect();
        assert_eq!(
            s.status()[0].state,
            ProcState::Crashed {
                last_lines: expected
            }
        );
    }
}
