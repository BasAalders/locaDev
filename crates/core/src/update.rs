//! Self-update by building on the PC (design §6.10): the fixed commands, the
//! version, the notes, the missing build tools and the exe swap. Running them
//! is the app's job; everything here is plain data, so it is tested on any OS.

use anyhow::Result;
use std::path::{Path, PathBuf};

pub const REPO: &str = "https://github.com/BasAalders/locaDev.git";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
}

fn cmd(program: &str, args: &[&str], cwd: &Path) -> Cmd {
    Cmd {
        program: program.into(),
        args: args.iter().map(|s| s.to_string()).collect(),
        cwd: cwd.to_path_buf(),
        env: vec![],
    }
}

/// `npm.cmd` on Windows (Rust only finds `.exe` on PATH by itself).
pub fn npm_program() -> &'static str {
    if cfg!(windows) { "npm.cmd" } else { "npm" }
}

/// The frontend's own copy of the Tauri CLI.
pub fn tauri_program(source: &Path) -> String {
    let bin = source.join("frontend").join("node_modules").join(".bin");
    let name = if cfg!(windows) { "tauri.cmd" } else { "tauri" };
    bin.join(name).to_string_lossy().into_owned()
}

/// Clone when the source folder has no git checkout yet, else fetch.
/// Runs in the background, so git may never wait for an answer: no terminal
/// prompt and no Git Credential Manager window; it fails instead.
pub fn fetch_cmds(source: &Path) -> Vec<Cmd> {
    let mut c = if source.join(".git").is_dir() {
        cmd("git", &["fetch", "origin", "main"], source)
    } else {
        let parent = source.parent().unwrap_or(source);
        let target = source.to_string_lossy();
        cmd("git", &["clone", "--branch", "main", REPO, &target], parent)
    };
    c.env.push(("GIT_TERMINAL_PROMPT".into(), "0".into()));
    c.env.push(("GCM_INTERACTIVE".into(), "never".into()));
    vec![c]
}

/// Checks that `own` is a commit git knows (exit 0).
pub fn known_commit_cmd(source: &Path, own: &str) -> Cmd {
    let rev = format!("{own}^{{commit}}");
    cmd("git", &["cat-file", "-e", &rev], source)
}

/// Subjects of the commits on `origin/main` after `own`; the last 20 when
/// `own` is `dev` or unknown to git.
pub fn new_commits_cmd(source: &Path, own: &str, known: bool) -> Cmd {
    if own == "dev" || !known {
        return cmd(
            "git",
            &["log", "--format=%s", "-n", "20", "origin/main"],
            source,
        );
    }
    let range = format!("{own}..origin/main");
    cmd("git", &["log", "--format=%s", &range], source)
}

/// `git rev-list --count origin/main` and `git rev-parse --short origin/main`.
pub fn count_cmd(source: &Path) -> Cmd {
    cmd("git", &["rev-list", "--count", "origin/main"], source)
}

pub fn short_commit_cmd(source: &Path) -> Cmd {
    cmd("git", &["rev-parse", "--short", "origin/main"], source)
}

pub fn version_from_count(n: u32) -> String {
    format!("0.1.{n}")
}

/// The file passed to `tauri build --config` (a file, not inline JSON).
pub fn version_config_json(version: &str) -> String {
    serde_json::json!({ "version": version }).to_string()
}

/// Env that makes npm's git use HTTPS for the lock file's `ssh://` URL (for a
/// PC that signs in with Git Credential Manager, not an SSH key).
pub fn https_git_env() -> Vec<(String, String)> {
    vec![
        ("GIT_CONFIG_COUNT".into(), "1".into()),
        (
            "GIT_CONFIG_KEY_0".into(),
            "url.https://github.com/.insteadOf".into(),
        ),
        ("GIT_CONFIG_VALUE_0".into(), "ssh://git@github.com/".into()),
    ]
}

/// reset to origin/main, `npm ci`, `tauri build --no-bundle --config <file>`,
/// then the PATH shim.
/// `cargo build --release -p locadev-shim` in the source folder (design §6.14).
pub fn shim_build_cmd(source: &Path) -> Cmd {
    cmd(
        "cargo",
        &["build", "--release", "-p", "locadev-shim"],
        source,
    )
}

pub fn build_cmds(
    source: &Path,
    version: &str,
    commit: &str,
    version_file: &Path,
    https_git: bool,
) -> Vec<Cmd> {
    let mut npm = cmd(npm_program(), &["ci"], &source.join("frontend"));
    if https_git {
        npm.env = https_git_env();
    }
    let file = version_file.to_string_lossy();
    let mut tauri = cmd(
        &tauri_program(source),
        &["build", "--no-bundle", "--config", &file],
        &source.join("src-tauri"),
    );
    tauri.env = vec![
        ("LOCADEV_VERSION".into(), version.into()),
        ("LOCADEV_COMMIT".into(), commit.into()),
    ];
    if https_git {
        tauri.env.extend(https_git_env());
    }
    vec![
        cmd("git", &["reset", "--hard", "origin/main"], source),
        npm,
        tauri,
        shim_build_cmd(source),
    ]
}

/// One `- subject` per line, at most 20, then `- and N more`.
pub fn notes_from_subjects(subjects: &[String]) -> String {
    const MAX: usize = 20;
    let mut lines: Vec<String> = subjects
        .iter()
        .take(MAX)
        .map(|s| format!("- {s}"))
        .collect();
    if subjects.len() > MAX {
        lines.push(format!("- and {} more", subjects.len() - MAX));
    }
    lines.join("\n")
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub git: bool,
    pub node: bool,
    pub npm_major: Option<u32>,
    pub cargo: bool,
    pub rustup: bool,
    pub msvc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Missing {
    pub name: String,
    pub winget: String,
}

pub fn missing_build_tools(f: &Found) -> Vec<Missing> {
    let m = |name: &str, winget: &str| Missing {
        name: name.into(),
        winget: winget.into(),
    };
    let mut out = Vec::new();
    if !f.git {
        out.push(m("Git", "winget install --id Git.Git -e"));
    }
    if !f.node || f.npm_major.unwrap_or(0) < 11 {
        out.push(m(
            "Node.js with npm 11",
            "winget install --id OpenJS.NodeJS.LTS -e   (then: npm install -g npm@11)",
        ));
    }
    if !f.cargo || !f.rustup {
        out.push(m("Rust", "winget install --id Rustlang.Rustup -e"));
    }
    if !f.msvc {
        out.push(m(
            "Visual Studio C++ Build Tools",
            "winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override \"--quiet --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended\"",
        ));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwapStep {
    Remove(PathBuf),
    Rename(PathBuf, PathBuf),
    Copy(PathBuf, PathBuf),
}

/// Remove `locadev.previous.exe` if there is one, rename `locadev.exe` to it,
/// copy the new build in.
pub fn swap_plan(install_dir: &Path, built: &Path) -> Vec<SwapStep> {
    let current = install_dir.join("locadev.exe");
    let previous = install_dir.join("locadev.previous.exe");
    vec![
        SwapStep::Remove(previous.clone()),
        SwapStep::Rename(current.clone(), previous),
        SwapStep::Copy(built.to_path_buf(), current),
    ]
}

/// Runs one command to the end, giving each output line to `line`.
pub trait CmdRunner {
    fn run(&mut self, c: &Cmd, line: &mut dyn FnMut(&str)) -> Result<()>;
}

/// Runs the build commands in order; `swap` runs only if every one succeeded.
pub fn build_then_swap(
    runner: &mut dyn CmdRunner,
    build: &[Cmd],
    line: &mut dyn FnMut(&str),
    swap: impl FnOnce() -> Result<()>,
) -> Result<()> {
    for c in build {
        runner.run(c, line)?;
    }
    swap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src() -> PathBuf {
        PathBuf::from("/data/locaDev/source")
    }

    #[test]
    fn notes_cap_at_20() {
        let subjects: Vec<String> = (1..=23).map(|i| format!("change {i}")).collect();
        let notes = notes_from_subjects(&subjects);
        let lines: Vec<&str> = notes.lines().collect();
        assert_eq!(lines.len(), 21);
        assert_eq!(lines[0], "- change 1");
        assert_eq!(lines[19], "- change 20");
        assert_eq!(lines[20], "- and 3 more");
        assert_eq!(notes_from_subjects(&["a".into()]), "- a");
        assert_eq!(notes_from_subjects(&[]), "");
    }

    #[test]
    fn version_is_0_1_count() {
        assert_eq!(version_from_count(57), "0.1.57");
    }

    #[test]
    fn build_cmds_have_separate_args_and_env() {
        let vf = PathBuf::from("/data/locaDev/build-version.json");
        let c = build_cmds(&src(), "0.1.57", "abc1234", &vf, true);
        assert_eq!(c.len(), 4);
        assert_eq!(
            c[0],
            cmd("git", &["reset", "--hard", "origin/main"], &src())
        );
        assert_eq!(c[1].program, npm_program());
        assert_eq!(c[1].args, ["ci"]);
        assert_eq!(c[1].cwd, src().join("frontend"));
        assert!(
            c[1].env
                .contains(&("GIT_CONFIG_VALUE_0".into(), "ssh://git@github.com/".into()))
        );
        assert_eq!(c[2].program, tauri_program(&src()));
        assert_eq!(
            c[2].args,
            [
                "build",
                "--no-bundle",
                "--config",
                "/data/locaDev/build-version.json"
            ]
        );
        assert_eq!(c[2].cwd, src().join("src-tauri"));
        assert!(
            c[2].env
                .contains(&("LOCADEV_VERSION".into(), "0.1.57".into()))
        );
        assert!(
            c[2].env
                .contains(&("LOCADEV_COMMIT".into(), "abc1234".into()))
        );
        for x in &c {
            assert!(
                !["cmd", "cmd.exe", "sh", "powershell"].contains(&x.program.as_str()),
                "no shell"
            );
        }
        assert!(
            build_cmds(&src(), "0.1.57", "abc1234", &vf, false)[1]
                .env
                .is_empty()
        );
        assert_eq!(version_config_json("0.1.57"), r#"{"version":"0.1.57"}"#);
    }

    #[test]
    fn git_fetch_never_waits_for_a_login_prompt() {
        let tmp = tempfile::tempdir().unwrap();
        for c in fetch_cmds(&tmp.path().join("source")) {
            assert!(c.env.contains(&("GIT_TERMINAL_PROMPT".into(), "0".into())));
            assert!(c.env.contains(&("GCM_INTERACTIVE".into(), "never".into())));
        }
    }

    #[test]
    fn fetch_clones_when_no_git_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        let c = fetch_cmds(&source);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].program, "git");
        let s = source.to_string_lossy().into_owned();
        assert_eq!(c[0].args, ["clone", "--branch", "main", REPO, s.as_str()]);
        std::fs::create_dir_all(source.join(".git")).unwrap();
        assert_eq!(fetch_cmds(&source)[0].args, ["fetch", "origin", "main"]);
    }

    #[test]
    fn unknown_own_commit_lists_last_20() {
        let known = new_commits_cmd(&src(), "abc1234", true);
        assert_eq!(known.args, ["log", "--format=%s", "abc1234..origin/main"]);
        let unknown = new_commits_cmd(&src(), "abc1234", false);
        assert_eq!(
            unknown.args,
            ["log", "--format=%s", "-n", "20", "origin/main"]
        );
        assert_eq!(new_commits_cmd(&src(), "dev", true).args, unknown.args);
        assert_eq!(
            known_commit_cmd(&src(), "abc1234").args,
            ["cat-file", "-e", "abc1234^{commit}"]
        );
    }

    #[test]
    fn missing_tools_listed_with_winget() {
        let all = Found {
            git: true,
            node: true,
            npm_major: Some(11),
            cargo: true,
            rustup: true,
            msvc: true,
        };
        assert!(missing_build_tools(&all).is_empty());
        let old_npm = Found {
            npm_major: Some(10),
            ..all.clone()
        };
        let m = missing_build_tools(&old_npm);
        assert_eq!(m.len(), 1);
        assert!(m[0].winget.contains("OpenJS.NodeJS.LTS"));
        let none = missing_build_tools(&Found::default());
        let ids: Vec<&str> = none.iter().map(|m| m.winget.as_str()).collect();
        assert_eq!(none.len(), 4);
        assert!(ids[0].contains("Git.Git"));
        assert!(ids[2].contains("Rustlang.Rustup"));
        assert!(ids[3].contains("Microsoft.VisualStudio.2022.BuildTools"));
        assert!(ids[3].contains("Microsoft.VisualStudio.Workload.VCTools"));
    }

    #[test]
    fn swap_plan_replaces_previous() {
        let dir = PathBuf::from("C:/Users/b/AppData/Local/locaDev-app");
        let built = PathBuf::from("C:/src/target/release/locadev.exe");
        assert_eq!(
            swap_plan(&dir, &built),
            vec![
                SwapStep::Remove(dir.join("locadev.previous.exe")),
                SwapStep::Rename(dir.join("locadev.exe"), dir.join("locadev.previous.exe")),
                SwapStep::Copy(built.clone(), dir.join("locadev.exe")),
            ]
        );
    }

    struct FakeRunner {
        fail_at: Option<usize>,
        ran: Vec<String>,
    }

    impl CmdRunner for FakeRunner {
        fn run(&mut self, c: &Cmd, line: &mut dyn FnMut(&str)) -> Result<()> {
            self.ran.push(c.program.clone());
            line(&format!("running {}", c.program));
            if self.fail_at == Some(self.ran.len() - 1) {
                anyhow::bail!("{} failed", c.program);
            }
            Ok(())
        }
    }

    #[test]
    fn build_ends_with_shim_build() {
        let vf = PathBuf::from("v.json");
        let c = build_cmds(&src(), "0.1.1", "a", &vf, false);
        let last = c.last().unwrap();
        assert_eq!(last, &shim_build_cmd(&src()));
        assert_eq!(last.program, "cargo");
        assert_eq!(last.args, ["build", "--release", "-p", "locadev-shim"]);
        assert_eq!(last.cwd, src());
    }

    #[test]
    fn swap_only_after_successful_build() {
        let vf = PathBuf::from("v.json");
        let build = build_cmds(&src(), "0.1.1", "a", &vf, false);
        let mut lines = Vec::new();
        let mut swapped = false;
        let mut r = FakeRunner {
            fail_at: Some(1),
            ran: vec![],
        };
        let res = build_then_swap(&mut r, &build, &mut |l| lines.push(l.to_string()), || {
            swapped = true;
            Ok(())
        });
        assert!(res.is_err());
        assert!(!swapped, "a failed build never swaps");
        assert_eq!(r.ran.len(), 2, "stops at the failing step");

        let mut r = FakeRunner {
            fail_at: None,
            ran: vec![],
        };
        build_then_swap(&mut r, &build, &mut |_| {}, || {
            swapped = true;
            Ok(())
        })
        .unwrap();
        assert!(swapped);
        assert_eq!(lines[0], "running git");
    }
}
