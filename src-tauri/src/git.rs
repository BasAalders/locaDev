//! Git on sites (M7 §10): the branch and changed files of each site's
//! folder, and Pull / Fetch on the details page. `git` from the PATH, run
//! with argument lists; without git, nothing is shown.

use crate::AppState;
use crate::commands::read_sites;
use locadev_core::git::{GitStatus, fetch_args, is_repo, parse_status, pull_args, status_args};
use locadev_core::spawn::{kill_tree_of, quiet};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// What a site row shows.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct GitBrief {
    /// `None`: detached HEAD.
    pub branch: Option<String>,
    pub changed: usize,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct GitRun {
    pub ok: bool,
    /// What git printed (both streams).
    pub output: String,
}

/// Starts `git args…` with no prompts.
fn start(args: &[OsString]) -> std::io::Result<Child> {
    let mut cmd = Command::new("git");
    cmd.args(args)
        // Never wait on a password prompt; never take the index lock for a read.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    quiet(&mut cmd).spawn()
}

/// Runs `git args…` with no prompts, to the end or `timeout`.
fn git(args: &[OsString], timeout: Duration) -> Result<GitRun, String> {
    finish(
        start(args).map_err(|e| format!("git did not start: {e}"))?,
        timeout,
    )
}

/// Waits for git to end, or stops it after `timeout`.
fn finish(mut child: Child, timeout: Duration) -> Result<GitRun, String> {
    let reader = |r: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut r) = r {
                let _ = r.read_to_end(&mut buf);
            }
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let out = reader(child.stdout.take().map(|s| Box::new(s) as _));
    let err = reader(child.stderr.take().map(|s| Box::new(s) as _));
    let end = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                kill_tree_of(&mut child);
                return Err(format!(
                    "git took more than {} s and was stopped",
                    timeout.as_secs()
                ));
            }
            Err(e) => {
                kill_tree_of(&mut child);
                return Err(e.to_string());
            }
        }
    };
    let mut output = out.join().unwrap_or_default();
    output.push_str(&err.join().unwrap_or_default());
    Ok(GitRun {
        ok: status.success(),
        output,
    })
}

/// The folder's status; `Ok(None)` when it is not a repo or git is missing,
/// `Err` when git could not read it (so the window can say so).
pub fn read_status(folder: &Path) -> Result<Option<GitStatus>, String> {
    if !is_repo(folder) {
        return Ok(None);
    }
    let child = match start(&status_args(folder)) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("git did not start: {e}")),
    };
    let run = finish(child, Duration::from_secs(10))?;
    if run.ok {
        Ok(Some(parse_status(&run.output)))
    } else {
        Err(run.output.trim().to_string())
    }
}

/// How many sites the overview asks git about at the same time.
const AT_ONCE: usize = 4;

/// The brief of every folder that is a repo git can read, a few at a time,
/// so one slow folder does not hold up all the others.
fn overview(folders: Vec<(String, PathBuf)>) -> BTreeMap<String, GitBrief> {
    let todo = Mutex::new(folders.into_iter());
    let done = Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                loop {
                    let next = todo.lock().unwrap().next();
                    let Some((name, path)) = next else { break };
                    if let Ok(Some(s)) = read_status(&path) {
                        let brief = GitBrief {
                            branch: s.branch,
                            changed: s.changed,
                        };
                        done.lock().unwrap().insert(name, brief);
                    }
                }
            });
        }
    });
    done.into_inner().unwrap()
}

fn folder_of(
    sites: &locadev_core::sites::Sites<crate::effects::RealEffects>,
    name: &str,
) -> Result<PathBuf, String> {
    sites
        .cfg
        .site(name)
        .map(|s| s.path.clone())
        .ok_or_else(|| "there is no such site".to_string())
}

/// Branch and changed count of every site that is a git repo.
#[tauri::command]
pub async fn git_overview(app: AppHandle) -> BTreeMap<String, GitBrief> {
    let folders: Vec<(String, PathBuf)> = read_sites(app, |_, sites| {
        sites
            .cfg
            .sites
            .iter()
            .map(|s| (s.name.clone(), s.path.clone()))
            .collect()
    })
    .await;
    tauri::async_runtime::spawn_blocking(move || overview(folders))
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn git_status(app: AppHandle, name: String) -> Result<Option<GitStatus>, String> {
    let path = read_sites(app, move |_, sites| folder_of(sites, &name)).await?;
    tauri::async_runtime::spawn_blocking(move || read_status(&path))
        .await
        .map_err(|e| e.to_string())?
}

/// `git pull --ff-only` in the site's folder.
#[tauri::command]
pub async fn git_pull(app: AppHandle, name: String) -> Result<GitRun, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let lock = || state.sites.lock().unwrap_or_else(|p| p.into_inner());
        // Marked under the sites lock: no backup or restore starts meanwhile.
        let path = {
            let mut sites = lock();
            sites.check_unlocked(&name)?;
            let path = folder_of(&sites, &name)?;
            if !sites.pulling.insert(name.clone()) {
                return Err("A pull is already running.".into());
            }
            path
        };
        let r = git(&pull_args(&path), Duration::from_secs(120));
        lock().pulling.remove(&name);
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn git_fetch(app: AppHandle, name: String) -> Result<GitRun, String> {
    let path = read_sites(app, move |_, sites| folder_of(sites, &name)).await?;
    tauri::async_runtime::spawn_blocking(move || git(&fetch_args(&path), Duration::from_secs(120)))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn have_git() -> bool {
        Command::new("git").arg("--version").output().is_ok()
    }

    #[test]
    fn a_real_repo_reports_its_branch_and_changes() {
        if !have_git() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        assert_eq!(read_status(p), Ok(None));
        let ok = Command::new("git")
            .args(["init", "-q", "-b", "work"])
            .current_dir(p)
            .status()
            .unwrap();
        assert!(ok.success());
        std::fs::write(p.join("a b.txt"), "x").unwrap();
        let s = read_status(p).unwrap().unwrap();
        assert_eq!(s.branch.as_deref(), Some("work"));
        assert!(s.no_commits);
        assert_eq!(s.changed, 1);
        assert_eq!(s.files[0].path, "a b.txt");
        // The overview has every repo, and only repos.
        let other = tempfile::tempdir().unwrap();
        let mut folders: Vec<_> = (0..9).map(|i| (format!("s{i}"), p.to_path_buf())).collect();
        folders.push(("plain".into(), other.path().to_path_buf()));
        let all = overview(folders);
        assert_eq!(all.len(), 9);
        assert_eq!(all["s8"].branch.as_deref(), Some("work"));
    }

    #[test]
    fn a_failed_git_command_is_not_ok_and_keeps_its_message() {
        if !have_git() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let r = git(&pull_args(dir.path()), Duration::from_secs(10)).unwrap();
        assert!(!r.ok);
        assert!(r.output.contains("not a git repository"), "{}", r.output);
    }

    #[test]
    fn a_repo_git_cannot_read_is_an_error_not_no_repo() {
        if !have_git() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_status(dir.path()), Ok(None));
        std::fs::write(dir.path().join(".git"), "gitdir: nowhere\n").unwrap();
        let e = read_status(dir.path()).unwrap_err();
        assert!(e.contains("not a git repository"), "{e}");
    }
}
