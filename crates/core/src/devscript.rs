//! `composer dev` without `artisan serve` (design §6.3): the commands of a
//! project's `scripts.dev`, each run as its own process.

use crate::config::Site;
use crate::paths::DataDirs;
use crate::setup::exe_name;
use crate::supervisor::ProcSpec;
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The programs locaDev can run with its own tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Php,
    Npm,
    Npx,
    Node,
    Composer,
    /// WP-CLI: `php wp-cli.phar`, with MariaDB's client on `PATH`.
    Wp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevProc {
    pub name: String,
    pub program: Program,
    pub args: Vec<String>,
    /// Extra environment for this process only (a Node site's port).
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DevPlan {
    pub procs: Vec<DevProc>,
    /// Each command not run, with why.
    pub skipped: Vec<String>,
    /// The script could not be used; locaDev's defaults run instead.
    pub fallback: bool,
}

/// Splits a command line into words: `"…"` and `'…'` group, `\"` is a quote.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') => quote = None,
            (Some('\''), _) => cur.push(c),
            (_, '\\') if matches!(chars.peek(), Some('"' | '\\')) => {
                cur.push(chars.next().unwrap_or('\\'));
                in_word = true;
            }
            (Some('"'), '"') => quote = None,
            (Some(_), _) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            (None, _) => {
                cur.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        out.push(cur);
    }
    out
}

/// A Node project's framework, read from `package.json`'s dependencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framework {
    Next,
    Nuxt,
    Vite,
    Unknown,
}

impl Framework {
    pub fn label(self) -> &'static str {
        match self {
            Framework::Next => "Next.js",
            Framework::Nuxt => "Nuxt",
            Framework::Vite => "Vite",
            Framework::Unknown => "unknown",
        }
    }
}

/// Next wins over Nuxt over Vite (Nuxt and others bring Vite along).
pub fn framework(package_json: &str) -> Framework {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(package_json) else {
        return Framework::Unknown;
    };
    let has = |dep: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|k| v[*k].get(dep).is_some())
    };
    if has("next") {
        Framework::Next
    } else if has("nuxt") {
        Framework::Nuxt
    } else if has("vite") {
        Framework::Vite
    } else {
        Framework::Unknown
    }
}

/// A Node site's `npm run dev` on `port`, on 127.0.0.1 only (M6 design,
/// "Node sites"). Frameworks that ignore `PORT`/`HOST` get their own flags.
pub fn node_dev_proc(site: &Site, port: u16, fw: Framework) -> DevProc {
    let loopback = fw == Framework::Next && name_is_loopback_only(&format!("{}.bas", site.name));
    node_dev_proc_with(site, port, fw, loopback)
}

/// Every address `host` resolves to is 127.0.0.1 (and there is one).
pub fn name_is_loopback_only(host: &str) -> bool {
    use std::net::ToSocketAddrs;
    match (host, 0).to_socket_addrs() {
        Ok(addrs) => {
            let addrs: Vec<_> = addrs.collect();
            !addrs.is_empty()
                && addrs
                    .iter()
                    .all(|a| a.ip() == std::net::IpAddr::from([127, 0, 0, 1]))
        }
        Err(_) => false,
    }
}

/// `node_dev_proc`, told whether `<name>.bas` resolves to 127.0.0.1 only.
/// Next gets `-H <name>.bas` only then, so it never listens beyond 127.0.0.1;
/// otherwise `-H 127.0.0.1` (safe, but Next then refuses live reload).
pub fn node_dev_proc_with(
    site: &Site,
    port: u16,
    fw: Framework,
    name_is_loopback: bool,
) -> DevProc {
    let port_s = port.to_string();
    let host = "127.0.0.1";
    let site_host = format!("{}.bas", site.name);
    let flags: Vec<&str> = match fw {
        Framework::Vite => vec!["--port", &port_s, "--strictPort", "--host", host],
        // Next serves dev resources (and live reload) only to its own -H host
        // or localhost. The name resolves to 127.0.0.1 through the hosts block,
        // so it still listens on 127.0.0.1 only.
        Framework::Next if name_is_loopback => vec!["-p", &port_s, "-H", &site_host],
        Framework::Next => vec!["-p", &port_s, "-H", host],
        Framework::Nuxt => vec!["--port", &port_s, "--host", host],
        Framework::Unknown => vec![],
    };
    let mut args = vec!["run".to_string(), "dev".to_string()];
    if !flags.is_empty() {
        args.push("--".into());
        args.extend(flags.into_iter().map(String::from));
    }
    DevProc {
        name: "dev".into(),
        program: Program::Npm,
        args,
        env: vec![
            ("PORT".into(), port_s.clone()),
            ("HOST".into(), host.into()),
            // Newer Vite refuses Host headers it does not know.
            (
                "__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS".into(),
                site_host.clone(),
            ),
        ],
    }
}

/// A site's dev process in the supervisor: `site:<site>:<proc>`.
pub fn dev_proc_name(site: &str, proc: &str) -> String {
    format!("site:{site}:{proc}")
}

/// What the Install button runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Install {
    Composer,
    Npm,
}

/// How a dev process runs: the app's own PHP (the site's version), Node and
/// Composer, with Vite's HTTPS settings in its own environment only.
pub fn dev_spec(
    dirs: &DataDirs,
    site: &Site,
    cert: &Path,
    key: &Path,
    p: &DevProc,
    base_path: &OsStr,
) -> ProcSpec {
    let (exe, args) = command(dirs, &site.php, p.program, &p.args);
    let mut env = run_env(dirs, &site.php, base_path);
    env.push(("APP_URL".into(), format!("https://{}.bas", site.name)));
    env.push(("VITE_DEV_SERVER_KEY".into(), path_str(key)));
    env.push(("VITE_DEV_SERVER_CERT".into(), path_str(cert)));
    env.extend(p.env.iter().cloned());
    ProcSpec {
        name: dev_proc_name(&site.name, &p.name),
        exe,
        args,
        cwd: site.path.clone(),
        env,
        env_drop_prefixes: vec![],
        log: dirs.site_logs(&site.name).join(format!("{}.log", p.name)),
        graceful: None,
    }
}

/// `composer install` or `npm install` in the site's folder.
pub fn install_spec(dirs: &DataDirs, site: &Site, which: Install, base_path: &OsStr) -> ProcSpec {
    let (program, args) = match which {
        Install::Composer => (Program::Composer, vec!["install", "--no-interaction"]),
        Install::Npm => (Program::Npm, vec!["install"]),
    };
    let args: Vec<String> = args.into_iter().map(String::from).collect();
    let (exe, args) = command(dirs, &site.php, program, &args);
    ProcSpec {
        name: dev_proc_name(&site.name, "install"),
        exe,
        args,
        cwd: site.path.clone(),
        env: run_env(dirs, &site.php, base_path),
        env_drop_prefixes: vec![],
        log: dirs.site_logs(&site.name).join("install.log"),
        graceful: None,
    }
}

/// A one-off command with the app's tools (PHP `php`, Node, Composer), for
/// work that is not a site's dev process (New Laravel site).
#[allow(clippy::too_many_arguments)]
pub fn tool_spec(
    dirs: &DataDirs,
    php: &str,
    program: Program,
    args: &[String],
    cwd: &Path,
    log: &Path,
    extra_env: &[(&str, &str)],
    base_path: &OsStr,
) -> ProcSpec {
    let (exe, args) = command(dirs, php, program, args);
    let mut env = if program == Program::Wp {
        wp_env(dirs, php, base_path)
    } else {
        run_env(dirs, php, base_path)
    };
    // Xdebug (when the site's PHP has it on) only slows Composer and WP-CLI.
    if matches!(program, Program::Composer | Program::Wp) {
        env.push(("XDEBUG_MODE".into(), "off".into()));
    }
    env.extend(
        extra_env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string())),
    );
    ProcSpec {
        name: "job".into(),
        exe,
        args,
        cwd: cwd.to_path_buf(),
        env,
        env_drop_prefixes: vec![],
        log: log.to_path_buf(),
        graceful: None,
    }
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// The exe and arguments for `program args…`; npm and npx run as
/// `node <cli.js>`, Composer as `php composer.phar`.
pub(crate) fn command(
    dirs: &DataDirs,
    php: &str,
    program: Program,
    args: &[String],
) -> (PathBuf, Vec<String>) {
    let node_dir = dirs.tool("node");
    let node = node_dir.join(exe_name("node"));
    let php = dirs.php(php).join(exe_name("php"));
    let npm_bin = node_dir.join("node_modules").join("npm").join("bin");
    let with = |first: PathBuf| {
        std::iter::once(path_str(&first))
            .chain(args.iter().cloned())
            .collect()
    };
    match program {
        Program::Php => (php, args.to_vec()),
        Program::Node => (node, args.to_vec()),
        Program::Npm => (node, with(npm_bin.join("npm-cli.js"))),
        Program::Npx => (node, with(npm_bin.join("npx-cli.js"))),
        Program::Composer => (php, with(dirs.tool("composer").join("composer.phar"))),
        Program::Wp => (php, with(dirs.tool("wp-cli").join("wp-cli.phar"))),
    }
}

/// `PATH` = the app's Node, the site's PHP, the app's Composer, then the
/// app's own `PATH`, so scripts (and the terminal) that call `node`, `php`,
/// `npm` or `composer` get the app's tools; and the app's own `php.ini` for
/// every PHP they start.
pub fn run_env(dirs: &DataDirs, php: &str, base_path: &OsStr) -> Vec<(String, String)> {
    let dirs_first = [dirs.tool("node"), dirs.php(php), dirs.tool("composer")];
    let all: Vec<PathBuf> = dirs_first
        .into_iter()
        .chain(std::env::split_paths(base_path).filter(|p| !p.as_os_str().is_empty()))
        .collect();
    let path = std::env::join_paths(&all)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| base_path.to_string_lossy().into_owned());
    vec![
        ("PATH".into(), path),
        // php.exe reads PHPRC before its own folder: point it at the app's
        // php.ini, and let no other install add its ini files.
        ("PHPRC".into(), path_str(&dirs.php(php))),
        ("PHP_INI_SCAN_DIR".into(), String::new()),
    ]
}

/// `run_env` with MariaDB's `bin` first on `PATH`: WP-CLI's `db` commands
/// call `mysql` and `mysqldump` (MariaDB's Windows zip has them beside
/// `mariadb.exe`).
pub fn wp_env(dirs: &DataDirs, php: &str, base_path: &OsStr) -> Vec<(String, String)> {
    let mut env = run_env(dirs, php, base_path);
    if let Some((_, path)) = env.iter_mut().find(|(k, _)| k == "PATH") {
        let all: Vec<PathBuf> = std::iter::once(dirs.tool("mariadb").join("bin"))
            .chain(std::env::split_paths(path.as_str()))
            .collect();
        if let Ok(p) = std::env::join_paths(&all) {
            *path = p.to_string_lossy().into_owned();
        }
    }
    env
}

/// Tab names the details page uses itself; a process can't take them.
const RESERVED: [&str; 5] = ["all", "logs", "install", "scheduler", "command"];

pub fn dev_plan(composer_json: Option<&str>, has_artisan: bool, has_npm_dev: bool) -> DevPlan {
    let mut plan = DevPlan::default();
    let dev = composer_json
        .and_then(|j| serde_json::from_str::<serde_json::Value>(j).ok())
        .map(|v| v["scripts"]["dev"].clone())
        .unwrap_or(serde_json::Value::Null);
    if dev_entries(&dev).into_iter().any(is_artisan_dev) {
        return artisan_dev_plan(has_artisan, has_npm_dev);
    }
    let entry = concurrently_entry(&dev);
    if entry.is_none() {
        // A dev script locaDev can't split: name each of its commands.
        for e in dev_entries(&dev) {
            if !e.starts_with("Composer\\") {
                plan.skipped.push(format!(
                    "{e}: locaDev only runs the commands of a \"concurrently\" line"
                ));
            }
        }
    }
    let had_script = !dev_entries(&dev).is_empty();
    if let Some(words) = entry {
        let (commands, names) = commands_and_names(&words);
        let mut taken: Vec<String> = RESERVED.map(String::from).to_vec();
        for (i, cmd) in commands.iter().enumerate() {
            let parts = split_args(cmd);
            let Some((first, args)) = parts.split_first() else {
                continue;
            };
            let joined = parts.join(" ");
            if joined.contains("artisan serve") {
                plan.skipped
                    .push("php artisan serve: locaDev serves the site itself".into());
                continue;
            }
            if joined.contains("artisan pail") {
                plan.skipped
                    .push("php artisan pail: shown in the Logs tab instead".into());
                continue;
            }
            let Some(program) = program(first) else {
                plan.skipped
                    .push(format!("{joined}: locaDev can't run {first} yet"));
                continue;
            };
            let derived = derived_name(program, first, args);
            let given = names
                .get(i)
                .map(|n| clean_name(n))
                .filter(|n| !n.is_empty());
            if (derived == "vite" || given.as_deref() == Some("vite") || is_npm_dev(program, args))
                && !has_npm_dev
            {
                plan.skipped
                    .push("npm run dev: package.json has no dev script".into());
                continue;
            }
            let name = unique(given.unwrap_or(derived), &mut taken);
            plan.procs.push(DevProc {
                name,
                program,
                args: args.to_vec(),
                env: vec![],
            });
        }
    }
    if plan.procs.is_empty() {
        plan.fallback = true;
        if has_artisan {
            plan.procs.push(DevProc {
                name: "queue".into(),
                program: Program::Php,
                args: ["artisan", "queue:listen", "--tries=1"]
                    .map(String::from)
                    .to_vec(),
                env: vec![],
            });
        }
        if has_npm_dev {
            plan.procs.push(DevProc {
                name: "vite".into(),
                program: Program::Npm,
                args: ["run", "dev"].map(String::from).to_vec(),
                env: vec![],
            });
        }
        if had_script && !plan.procs.is_empty() {
            let names: Vec<&str> = plan.procs.iter().map(|p| p.name.as_str()).collect();
            plan.skipped.push(format!(
                "composer dev could not be used as it is, so locaDev runs its defaults instead: {}",
                names.join(", ")
            ));
        }
    }
    plan
}

/// `php artisan dev` (Laravel 13), with or without `@` and options.
fn is_artisan_dev(entry: &str) -> bool {
    let words = split_args(entry);
    let first = words.first().map(|w| w.trim_start_matches('@'));
    first == Some("php")
        && words.get(1).map(String::as_str) == Some("artisan")
        && words.get(2).map(String::as_str) == Some("dev")
}

/// What `artisan dev` runs by default, minus `serve` (locaDev serves the
/// site) and `pail` (needs `pcntl`; the Logs tab shows the log instead).
fn artisan_dev_plan(has_artisan: bool, has_npm_dev: bool) -> DevPlan {
    let mut plan = DevPlan::default();
    if has_artisan {
        plan.procs.push(DevProc {
            name: "queue".into(),
            program: Program::Php,
            args: ["artisan", "queue:listen", "--tries=1", "--timeout=0"]
                .map(String::from)
                .to_vec(),
            env: vec![],
        });
    }
    if has_npm_dev {
        plan.procs.push(DevProc {
            name: "vite".into(),
            program: Program::Npm,
            args: ["run", "dev"].map(String::from).to_vec(),
            env: vec![],
        });
    } else {
        plan.skipped
            .push("npm run dev: package.json has no dev script".into());
    }
    let names: Vec<&str> = plan.procs.iter().map(|p| p.name.as_str()).collect();
    plan.skipped.insert(
        0,
        format!(
            "php artisan dev: locaDev runs Laravel's default dev processes itself ({}); processes a package adds to artisan dev are not run",
            names.join(", ")
        ),
    );
    plan
}

/// The entries of `scripts.dev` (a string or an array of strings).
fn dev_entries(dev: &serde_json::Value) -> Vec<&str> {
    match dev {
        serde_json::Value::String(s) => vec![s.as_str()],
        serde_json::Value::Array(a) => a.iter().filter_map(|v| v.as_str()).collect(),
        _ => vec![],
    }
}

/// The words of the first `concurrently` / `npx concurrently` entry, after it.
fn concurrently_entry(dev: &serde_json::Value) -> Option<Vec<String>> {
    dev_entries(dev).into_iter().find_map(|e| {
        let words = split_args(e);
        match words.first().map(String::as_str) {
            Some("concurrently") => Some(words[1..].to_vec()),
            Some("npx") if words.get(1).map(String::as_str) == Some("concurrently") => {
                Some(words[2..].to_vec())
            }
            _ => None,
        }
    })
}

/// concurrently's commands, and the names given with `-n`/`--names`.
fn commands_and_names(words: &[String]) -> (Vec<String>, Vec<String>) {
    let mut commands = Vec::new();
    let mut names = Vec::new();
    let mut it = words.iter();
    while let Some(w) = it.next() {
        if let Some(v) = w.strip_prefix("--names=") {
            names = v.split(',').map(String::from).collect();
        } else if w == "-n" || w == "--names" {
            if let Some(v) = it.next() {
                names = v.split(',').map(String::from).collect();
            }
        } else if w == "-c" || w == "--prefix-colors" {
            it.next();
        } else if !w.starts_with('-') {
            commands.push(w.clone());
        }
    }
    (commands, names)
}

fn program(word: &str) -> Option<Program> {
    Some(match word {
        "php" => Program::Php,
        "npm" => Program::Npm,
        "npx" => Program::Npx,
        "node" => Program::Node,
        "composer" => Program::Composer,
        _ => return None,
    })
}

fn is_npm_dev(program: Program, args: &[String]) -> bool {
    program == Program::Npm && args.len() == 2 && args[0] == "run" && args[1] == "dev"
}

fn derived_name(program: Program, first: &str, args: &[String]) -> String {
    if program == Program::Php
        && args.first().map(String::as_str) == Some("artisan")
        && args.get(1).is_some_and(|a| a.starts_with("queue:"))
    {
        "queue".into()
    } else if is_npm_dev(program, args) {
        "vite".into()
    } else {
        first.to_string()
    }
}

/// Names become log file names and tab ids: lower-case letters, digits, `-`, `_`.
fn clean_name(n: &str) -> String {
    n.trim()
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(32)
        .collect()
}

fn unique(name: String, taken: &mut Vec<String>) -> String {
    let mut out = name.clone();
    let mut n = 2;
    while taken.contains(&out) {
        out = format!("{name}-{n}");
        n += 1;
    }
    taken.push(out.clone());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LARAVEL: &str = r##"{"scripts":{"dev":["Composer\\Config::disableProcessTimeout",
 "npx concurrently -c \"#93c5fd,#c4b5fd,#fb7185,#fdba74\" \"php artisan serve\" \"php artisan queue:listen --tries=1 --timeout=0\" \"php artisan pail --timeout=0\" \"npm run dev\" --names=server,queue,logs,vite --kill-others"]}}"##;

    const LARAVEL13: &str =
        r#"{"scripts":{"dev":["Composer\\Config::disableProcessTimeout","@php artisan dev"]}}"#;

    #[test]
    fn laravel_13_artisan_dev_runs_the_framework_defaults() {
        let p = dev_plan(Some(LARAVEL13), true, true);
        assert!(!p.fallback);
        assert_eq!(names(&p), ["queue", "vite"]);
        assert_eq!(
            p.procs[0].args,
            ["artisan", "queue:listen", "--tries=1", "--timeout=0"]
        );
        assert_eq!(p.procs[1].program, Program::Npm);
        assert!(
            p.skipped.iter().any(|s| s.starts_with(
                "php artisan dev: locaDev runs Laravel's default dev processes itself (queue, vite)"
            )),
            "{:?}",
            p.skipped
        );
        assert!(!p.skipped.iter().any(|s| s.contains("could not be used")));
    }

    #[test]
    fn artisan_dev_without_a_vite_script_runs_only_the_queue() {
        let p = dev_plan(
            Some(r#"{"scripts":{"dev":"php artisan dev --timestamps"}}"#),
            true,
            false,
        );
        assert_eq!(names(&p), ["queue"]);
        assert!(!p.fallback);
        assert!(
            p.skipped
                .iter()
                .any(|s| s == "npm run dev: package.json has no dev script")
        );
    }

    fn names(p: &DevPlan) -> Vec<&str> {
        p.procs.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn laravel_default_runs_queue_and_vite() {
        let p = dev_plan(Some(LARAVEL), true, true);
        assert_eq!(
            p.procs,
            vec![
                DevProc {
                    name: "queue".into(),
                    program: Program::Php,
                    args: vec![
                        "artisan".into(),
                        "queue:listen".into(),
                        "--tries=1".into(),
                        "--timeout=0".into()
                    ],
                    env: vec![],
                },
                DevProc {
                    name: "vite".into(),
                    program: Program::Npm,
                    args: vec!["run".into(), "dev".into()],
                    env: vec![],
                }
            ]
        );
        assert_eq!(p.skipped.len(), 2, "{:?}", p.skipped);
        assert!(p.skipped.iter().any(|s| s.contains("artisan serve")));
        assert!(p.skipped.iter().any(|s| s.contains("Logs tab")));
        assert!(!p.fallback);
    }

    #[test]
    fn no_dev_script_uses_defaults() {
        for json in [Some(r#"{"scripts":{}}"#), None, Some("not json")] {
            let p = dev_plan(json, true, true);
            assert!(p.fallback);
            assert_eq!(names(&p), ["queue", "vite"]);
            assert_eq!(
                p.procs[0].args,
                ["artisan", "queue:listen", "--tries=1"].map(String::from)
            );
            assert_eq!(p.procs[1].program, Program::Npm);
        }
        let p = dev_plan(None, true, false);
        assert_eq!(names(&p), ["queue"]);
        let p = dev_plan(None, false, false);
        assert!(p.procs.is_empty() && p.fallback);
    }

    #[test]
    fn string_script_and_unknown_programs() {
        let json = r#"{"scripts":{"dev":"concurrently \"php artisan horizon\" \"bun run dev\""}}"#;
        let p = dev_plan(Some(json), true, true);
        assert_eq!(p.procs.len(), 1);
        assert_eq!(p.procs[0].program, Program::Php);
        assert_eq!(p.procs[0].args, ["artisan", "horizon"].map(String::from));
        assert!(
            p.skipped.iter().any(|s| s.contains("can't run bun")),
            "{:?}",
            p.skipped
        );
        assert!(!p.fallback);
    }

    #[test]
    fn names_without_names_flag() {
        let json = r#"{"scripts":{"dev":"npx concurrently \"php artisan queue:listen\" \"npm run dev\" \"php artisan horizon\" \"php artisan reverb:start\""}}"#;
        let p = dev_plan(Some(json), true, true);
        assert_eq!(names(&p), ["queue", "vite", "php", "php-2"]);
    }

    #[test]
    fn names_flag_with_separate_value() {
        let json = r#"{"scripts":{"dev":"concurrently -n web,q \"npm run dev\" \"php artisan queue:work\" -k"}}"#;
        let p = dev_plan(Some(json), true, true);
        assert_eq!(names(&p), ["web", "q"]);
    }

    #[test]
    fn vite_without_npm_dev_is_skipped() {
        let p = dev_plan(Some(LARAVEL), true, false);
        assert_eq!(names(&p), ["queue"]);
        assert!(
            p.skipped
                .iter()
                .any(|s| s == "npm run dev: package.json has no dev script"),
            "{:?}",
            p.skipped
        );
    }

    #[test]
    fn a_dev_script_without_concurrently_names_what_is_not_run() {
        let json = r#"{"scripts":{"dev":["@php artisan horizon", "npm run dev:ssr"]}}"#;
        let p = dev_plan(Some(json), true, true);
        assert!(p.fallback);
        assert_eq!(names(&p), ["queue", "vite"]);
        assert!(
            p.skipped
                .iter()
                .any(|s| s.starts_with("@php artisan horizon:")),
            "{:?}",
            p.skipped
        );
        assert!(p.skipped.iter().any(|s| s.starts_with("npm run dev:ssr:")));
        assert!(
            p.skipped
                .iter()
                .any(|s| s.contains("locaDev runs its defaults instead: queue, vite")),
            "{:?}",
            p.skipped
        );
    }

    #[test]
    fn no_dev_script_at_all_needs_no_note() {
        let p = dev_plan(Some(r#"{"scripts":{}}"#), true, true);
        assert!(p.skipped.is_empty(), "{:?}", p.skipped);
    }

    #[test]
    fn only_dropped_commands_fall_back() {
        let json = r#"{"scripts":{"dev":"concurrently \"php artisan serve\""}}"#;
        let p = dev_plan(Some(json), true, true);
        assert!(p.fallback);
        assert_eq!(names(&p), ["queue", "vite"]);
        assert!(p.skipped.iter().any(|s| s.contains("artisan serve")));
        assert!(
            p.skipped
                .iter()
                .any(|s| s.contains("defaults instead: queue, vite")),
            "{:?}",
            p.skipped
        );
    }

    #[test]
    fn given_names_are_made_safe_and_never_a_tab_name() {
        let json = r#"{"scripts":{"dev":"concurrently --names=../../etc,logs,Web \"php artisan horizon\" \"php artisan reverb:start\" \"node server.js\""}}"#;
        let p = dev_plan(Some(json), true, true);
        assert_eq!(names(&p), ["etc", "logs-2", "web"]);
    }

    #[test]
    fn the_scheduler_and_command_tabs_are_never_taken() {
        let json = r#"{"scripts":{"dev":"concurrently --names=scheduler,command \"php artisan horizon\" \"node server.js\""}}"#;
        let p = dev_plan(Some(json), true, true);
        assert_eq!(names(&p), ["scheduler-2", "command-2"]);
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

    fn env_of<'a>(s: &'a ProcSpec, k: &str) -> Option<&'a str> {
        s.env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn dev_spec_runs_npm_through_node_with_vite_env() {
        let d = DataDirs::new("/data".into());
        let p = DevProc {
            name: "vite".into(),
            program: Program::Npm,
            args: vec!["run".into(), "dev".into()],
            env: vec![],
        };
        let s = dev_spec(
            &d,
            &site(),
            Path::new("/c/shop.pem"),
            Path::new("/c/shop-key.pem"),
            &p,
            OsStr::new("/usr/bin"),
        );
        assert_eq!(s.name, "site:shop:vite");
        assert!(
            s.exe.ends_with(format!("node/{}", exe_name("node"))),
            "{:?}",
            s.exe
        );
        assert!(s.args[0].ends_with("npm-cli.js"), "{:?}", s.args);
        assert!(s.args[0].contains("node_modules"));
        assert_eq!(&s.args[1..], ["run", "dev"]);
        assert_eq!(env_of(&s, "APP_URL"), Some("https://shop.bas"));
        assert_eq!(env_of(&s, "VITE_DEV_SERVER_CERT"), Some("/c/shop.pem"));
        assert_eq!(env_of(&s, "VITE_DEV_SERVER_KEY"), Some("/c/shop-key.pem"));
        let path = env_of(&s, "PATH").unwrap();
        assert!(
            path.starts_with(&d.tool("node").to_string_lossy().into_owned()),
            "{path}"
        );
        assert!(
            path.contains(&d.php("8.4").to_string_lossy().into_owned()),
            "{path}"
        );
        assert!(path.ends_with("/usr/bin"), "{path}");
        // The app's own php.ini, never one from Laragon/XAMPP's PHPRC.
        let phprc = d.php("8.4").to_string_lossy().into_owned();
        assert_eq!(env_of(&s, "PHPRC"), Some(phprc.as_str()));
        assert_eq!(env_of(&s, "PHP_INI_SCAN_DIR"), Some(""));
        assert_eq!(s.cwd, PathBuf::from("/sites/shop"));
        assert_eq!(s.log, d.site_logs("shop").join("vite.log"));
        assert!(s.graceful.is_none());
    }

    #[test]
    fn tool_spec_runs_composer_with_the_chosen_php_and_extra_env() {
        let d = DataDirs::new("/data".into());
        let s = tool_spec(
            &d,
            "8.3",
            Program::Composer,
            &["create-project".into()],
            Path::new("/p"),
            Path::new("/l/create.log"),
            &[("LARAVEL_INSTALLER_DEFER_HOOKS", "1")],
            OsStr::new(""),
        );
        assert_eq!(s.exe, d.php("8.3").join(exe_name("php")));
        assert!(s.args[0].ends_with("composer.phar"), "{:?}", s.args);
        assert_eq!(s.args[1], "create-project");
        assert_eq!(s.cwd, PathBuf::from("/p"));
        assert_eq!(s.log, PathBuf::from("/l/create.log"));
        let phprc = d.php("8.3").to_string_lossy().into_owned();
        assert_eq!(env_of(&s, "PHPRC"), Some(phprc.as_str()));
        assert_eq!(env_of(&s, "LARAVEL_INSTALLER_DEFER_HOOKS"), Some("1"));
        assert!(s.graceful.is_none());
    }

    #[test]
    fn composer_and_wp_cli_run_without_xdebug() {
        let d = DataDirs::new("/data".into());
        for program in [Program::Composer, Program::Wp] {
            let s = tool_spec(
                &d,
                "8.3",
                program,
                &[],
                Path::new("/p"),
                Path::new("/l/x.log"),
                &[],
                OsStr::new(""),
            );
            assert_eq!(env_of(&s, "XDEBUG_MODE"), Some("off"), "{program:?}");
        }
    }

    #[test]
    fn wp_runs_the_phar_with_the_sites_php() {
        let d = DataDirs::new("/data".into());
        let (exe, args) = command(&d, "8.4", Program::Wp, &["core".into(), "version".into()]);
        assert_eq!(exe, d.php("8.4").join(exe_name("php")));
        assert_eq!(
            args,
            [
                path_str(&d.tool("wp-cli").join("wp-cli.phar")),
                "core".into(),
                "version".into()
            ]
        );
    }

    #[test]
    fn wp_env_puts_mariadb_bin_first() {
        let d = DataDirs::new("/data".into());
        let env = wp_env(&d, "8.4", OsStr::new("/usr/bin"));
        let path = &env.iter().find(|(k, _)| k == "PATH").unwrap().1;
        let parts: Vec<PathBuf> = std::env::split_paths(path).collect();
        assert_eq!(parts[0], d.tool("mariadb").join("bin"));
        assert_eq!(parts[1..], run_path(&d, "8.4", "/usr/bin")[..]);
        let phprc = path_str(&d.php("8.4"));
        assert!(env.contains(&("PHPRC".to_string(), phprc)));
        assert!(env.contains(&("PHP_INI_SCAN_DIR".to_string(), String::new())));
    }

    #[test]
    fn tool_spec_runs_wp_with_wp_env() {
        let d = DataDirs::new("/data".into());
        let s = tool_spec(
            &d,
            "8.3",
            Program::Wp,
            &["core".into()],
            Path::new("/p"),
            Path::new("/l/x.log"),
            &[],
            OsStr::new(""),
        );
        let path = env_of(&s, "PATH").unwrap();
        assert_eq!(
            std::env::split_paths(path).next().unwrap(),
            d.tool("mariadb").join("bin")
        );
    }

    fn run_path(d: &DataDirs, php: &str, base: &str) -> Vec<PathBuf> {
        let env = run_env(d, php, OsStr::new(base));
        let path = &env.iter().find(|(k, _)| k == "PATH").unwrap().1;
        std::env::split_paths(path).collect()
    }

    #[test]
    fn run_path_has_node_php_then_composer_first() {
        let d = DataDirs::new("/data".into());
        let env = run_env(&d, "8.4", OsStr::new("/usr/bin"));
        let path = &env.iter().find(|(k, _)| k == "PATH").unwrap().1;
        let parts: Vec<PathBuf> = std::env::split_paths(path).collect();
        assert_eq!(
            parts,
            [
                d.tool("node"),
                d.php("8.4"),
                d.tool("composer"),
                PathBuf::from("/usr/bin")
            ]
        );
    }

    #[test]
    fn dev_spec_programs() {
        let d = DataDirs::new("/data".into());
        let mk = |program| DevProc {
            name: "x".into(),
            program,
            args: vec!["a".into()],
            env: vec![],
        };
        let spec = |p| {
            dev_spec(
                &d,
                &site(),
                Path::new("c"),
                Path::new("k"),
                &p,
                OsStr::new(""),
            )
        };
        let php = spec(mk(Program::Php));
        assert_eq!(php.exe, d.php("8.4").join(exe_name("php")));
        assert_eq!(php.args, ["a"]);
        let npx = spec(mk(Program::Npx));
        assert!(npx.args[0].ends_with("npx-cli.js"));
        let node = spec(mk(Program::Node));
        assert_eq!(node.args, ["a"]);
        let composer = spec(mk(Program::Composer));
        assert_eq!(composer.exe, d.php("8.4").join(exe_name("php")));
        assert!(composer.args[0].ends_with("composer.phar"));
    }

    #[test]
    fn install_spec_composer_uses_own_php() {
        let d = DataDirs::new("/data".into());
        let s = install_spec(&d, &site(), Install::Composer, OsStr::new(""));
        assert_eq!(s.exe, d.php("8.4").join(exe_name("php")));
        assert_eq!(
            s.args,
            vec![
                d.tool("composer")
                    .join("composer.phar")
                    .to_string_lossy()
                    .into_owned(),
                "install".into(),
                "--no-interaction".into()
            ]
        );
        assert_eq!(s.name, "site:shop:install");
        assert_eq!(s.log, d.site_logs("shop").join("install.log"));
        let n = install_spec(&d, &site(), Install::Npm, OsStr::new(""));
        assert!(n.args[0].ends_with("npm-cli.js"));
        assert_eq!(n.args[1], "install");
        assert!(n.env.iter().any(|(k, _)| k == "PATH"));
        assert!(s.env.iter().any(|(k, _)| k == "PHPRC"));
    }

    #[test]
    fn framework_from_dependencies() {
        assert_eq!(
            framework(r#"{"dependencies":{"next":"16"}}"#),
            Framework::Next
        );
        assert_eq!(
            framework(r#"{"devDependencies":{"nuxt":"4"}}"#),
            Framework::Nuxt
        );
        assert_eq!(
            framework(r#"{"devDependencies":{"vite":"7"}}"#),
            Framework::Vite
        );
        assert_eq!(
            framework(r#"{"dependencies":{"next":"16"},"devDependencies":{"vite":"7"}}"#),
            Framework::Next
        );
        assert_eq!(framework(r#"{"dependencies":{}}"#), Framework::Unknown);
        assert_eq!(framework("not json"), Framework::Unknown);
    }

    #[test]
    fn node_dev_proc_sets_port_host_and_flags() {
        let s = site();
        let args = |fw| node_dev_proc_with(&s, 3100, fw, true).args;
        assert_eq!(
            args(Framework::Vite),
            [
                "run",
                "dev",
                "--",
                "--port",
                "3100",
                "--strictPort",
                "--host",
                "127.0.0.1"
            ]
        );
        assert_eq!(
            args(Framework::Next),
            // Next only lets its own -H host load dev resources (live
            // reload); the name resolves to 127.0.0.1 through the hosts block.
            ["run", "dev", "--", "-p", "3100", "-H", "shop.bas"]
        );
        assert_eq!(
            args(Framework::Nuxt),
            ["run", "dev", "--", "--port", "3100", "--host", "127.0.0.1"]
        );
        assert_eq!(args(Framework::Unknown), ["run", "dev"]);
        for fw in [
            Framework::Vite,
            Framework::Next,
            Framework::Nuxt,
            Framework::Unknown,
        ] {
            let p = node_dev_proc(&s, 3100, fw);
            assert_eq!(p.name, "dev");
            assert_eq!(p.program, Program::Npm);
            for kv in [
                ("PORT", "3100"),
                ("HOST", "127.0.0.1"),
                ("__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS", "shop.bas"),
            ] {
                assert!(
                    p.env.contains(&(kv.0.to_string(), kv.1.to_string())),
                    "{fw:?} {kv:?}"
                );
            }
        }
    }

    #[test]
    fn next_falls_back_to_127_when_the_name_is_not_loopback_only() {
        let s = site();
        let p = node_dev_proc_with(&s, 3100, Framework::Next, false);
        assert_eq!(
            p.args,
            ["run", "dev", "--", "-p", "3100", "-H", "127.0.0.1"]
        );
        assert!(name_is_loopback_only("127.0.0.1"));
        assert!(!name_is_loopback_only("no-such-name.invalid"));
    }

    #[test]
    fn dev_spec_adds_the_procs_own_env() {
        let d = DataDirs::new("/data".into());
        let p = DevProc {
            name: "dev".into(),
            program: Program::Npm,
            args: vec![],
            env: vec![("PORT".into(), "3100".into())],
        };
        let s = dev_spec(
            &d,
            &site(),
            Path::new("c"),
            Path::new("k"),
            &p,
            OsStr::new(""),
        );
        let path_at = s.env.iter().position(|(k, _)| k == "PATH").unwrap();
        let port_at = s
            .env
            .iter()
            .position(|(k, v)| k == "PORT" && v == "3100")
            .unwrap();
        assert!(port_at > path_at);
    }

    #[test]
    fn split_args_handles_quotes() {
        assert_eq!(
            split_args(r#"a "b c" 'd e' f\"g"#),
            ["a", "b c", "d e", "f\"g"].map(String::from)
        );
        assert_eq!(split_args("  x   y "), ["x", "y"].map(String::from));
        assert_eq!(split_args(r#""" a"#), ["", "a"].map(String::from));
    }
}
