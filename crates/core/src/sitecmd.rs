//! The details page's Commands tab (M7 §7): the project's own scripts as
//! buttons, and a box for an Artisan command. Every command runs as an
//! argument list with the app's tools; nothing is passed to a shell.

use crate::config::Site;
use crate::devscript::{Program, command, dev_proc_name, run_env, split_args};
use crate::paths::DataDirs;
use crate::supervisor::ProcSpec;
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::Path;

/// Where a script comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScriptSource {
    Npm,
    Composer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Script {
    pub source: ScriptSource,
    pub name: String,
}

/// What the window asks to run.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SiteCommand {
    Npm { script: String },
    Composer { script: String },
    Artisan { line: String },
}

impl SiteCommand {
    /// How the command reads in the window: `npm run build`, `composer
    /// test`, `php artisan migrate`.
    pub fn label(&self) -> String {
        match self {
            SiteCommand::Npm { script } => format!("npm run {script}"),
            SiteCommand::Composer { script } => format!("composer {script}"),
            SiteCommand::Artisan { line } => match artisan_args(line) {
                Ok(words) => format!("php {}", words.join(" ")),
                Err(_) => "php artisan".into(),
            },
        }
    }
}

/// The tab and log name of the running command.
pub const COMMAND_TAB: &str = "command";

/// The scripts a project can run: `package.json`'s (without the `pre…`/
/// `post…` hooks npm runs by itself) and `composer.json`'s (without its
/// `pre-…`/`post-…` event hooks), each sorted by name.
pub fn scripts(folder: &Path) -> Vec<Script> {
    let keys = |file: &str| -> Vec<String> {
        std::fs::read_to_string(folder.join(file))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| {
                v["scripts"]
                    .as_object()
                    .map(|m| m.keys().cloned().collect())
            })
            .unwrap_or_default()
    };
    let npm = keys("package.json");
    let is_npm_hook = |k: &str| {
        ["pre", "post"].iter().any(|p| {
            k.strip_prefix(p)
                .is_some_and(|rest| npm.iter().any(|n| n == rest))
        })
    };
    let mut out: Vec<Script> = npm
        .iter()
        .filter(|k| !is_npm_hook(k))
        .map(|k| Script {
            source: ScriptSource::Npm,
            name: k.clone(),
        })
        .collect();
    out.extend(
        keys("composer.json")
            .into_iter()
            .filter(|k| !k.starts_with("pre-") && !k.starts_with("post-"))
            .map(|name| Script {
                source: ScriptSource::Composer,
                name,
            }),
    );
    out
}

/// The Artisan box's line as `php`'s arguments: `artisan` and the words
/// (quotes group). A leading `php artisan` or `artisan` is dropped.
pub fn artisan_args(line: &str) -> Result<Vec<String>, String> {
    let mut words = split_args(line);
    if words.first().map(String::as_str) == Some("php") {
        words.remove(0);
    }
    if words.first().map(String::as_str) == Some("artisan") {
        words.remove(0);
    }
    if words.iter().all(|w| w.trim().is_empty()) {
        return Err("Type an Artisan command, like migrate.".into());
    }
    Ok(std::iter::once("artisan".to_string())
        .chain(words)
        .collect())
}

/// How a command runs: only a script the project has, or Artisan in a
/// folder with an `artisan` file; with the site's PHP and the app's tools.
pub fn command_spec(
    dirs: &DataDirs,
    site: &Site,
    cmd: &SiteCommand,
    base_path: &OsStr,
) -> Result<ProcSpec, String> {
    if site.kind() == crate::config::SiteKind::Proxy {
        return Err("A Proxy site has no project to run commands in.".into());
    }
    let known = |source: ScriptSource, name: &str| {
        scripts(&site.path)
            .iter()
            .any(|s| s.source == source && s.name == name)
    };
    let (program, args) = match cmd {
        SiteCommand::Npm { script } => {
            if !known(ScriptSource::Npm, script) {
                return Err(format!("package.json has no script called {script}"));
            }
            (Program::Npm, vec!["run".to_string(), script.clone()])
        }
        SiteCommand::Composer { script } => {
            if !known(ScriptSource::Composer, script) {
                return Err(format!("composer.json has no script called {script}"));
            }
            (
                Program::Composer,
                vec!["run-script".to_string(), script.clone()],
            )
        }
        SiteCommand::Artisan { line } => {
            if !site.path.join("artisan").is_file() {
                return Err("This site has no artisan file.".into());
            }
            (Program::Php, artisan_args(line)?)
        }
    };
    let (exe, args) = command(dirs, &site.php, program, &args);
    Ok(ProcSpec {
        name: dev_proc_name(&site.name, COMMAND_TAB),
        exe,
        args,
        cwd: site.path.clone(),
        env: run_env(dirs, &site.php, base_path),
        env_drop_prefixes: vec![],
        log: dirs
            .site_logs(&site.name)
            .join(format!("{COMMAND_TAB}.log")),
        graceful: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (f, text) in files {
            std::fs::write(dir.path().join(f), text).unwrap();
        }
        dir
    }

    fn named(list: &[Script], source: ScriptSource) -> Vec<&str> {
        list.iter()
            .filter(|s| s.source == source)
            .map(|s| s.name.as_str())
            .collect()
    }

    #[test]
    fn scripts_come_from_package_json_and_composer_json() {
        let dir = folder(&[
            (
                "package.json",
                r#"{"scripts":{"dev":"vite","build":"vite build","prebuild":"x","postdev":"y","prepare":"husky"}}"#,
            ),
            (
                "composer.json",
                r#"{"scripts":{"test":"phpunit","post-autoload-dump":["x"],"pre-install-cmd":"y","lint":"pint"}}"#,
            ),
        ]);
        let list = scripts(dir.path());
        assert_eq!(named(&list, ScriptSource::Npm), ["build", "dev", "prepare"]);
        assert_eq!(named(&list, ScriptSource::Composer), ["lint", "test"]);
    }

    #[test]
    fn a_command_is_shown_as_it_runs() {
        let l = |c: SiteCommand| c.label();
        assert_eq!(
            l(SiteCommand::Npm {
                script: "build".into()
            }),
            "npm run build"
        );
        assert_eq!(
            l(SiteCommand::Composer {
                script: "test".into()
            }),
            "composer test"
        );
        assert_eq!(
            l(SiteCommand::Artisan {
                line: "php artisan make:model Post -m".into()
            }),
            "php artisan make:model Post -m"
        );
        assert_eq!(
            l(SiteCommand::Artisan {
                line: "migrate".into()
            }),
            "php artisan migrate"
        );
    }

    #[test]
    fn no_or_bad_files_give_no_scripts() {
        assert!(scripts(folder(&[]).path()).is_empty());
        let dir = folder(&[
            ("package.json", "not json"),
            ("composer.json", r#"{"scripts":[]}"#),
        ]);
        assert!(scripts(dir.path()).is_empty());
    }

    #[test]
    fn artisan_args_split_words_and_keep_quotes_together() {
        assert_eq!(
            artisan_args("make:model Post -m").unwrap(),
            ["artisan", "make:model", "Post", "-m"]
        );
        assert_eq!(
            artisan_args(r#"tinker --execute "echo 1;""#).unwrap(),
            ["artisan", "tinker", "--execute", "echo 1;"]
        );
    }

    #[test]
    fn artisan_args_strip_a_leading_php_artisan() {
        for line in [
            "php artisan migrate",
            "  artisan migrate",
            "php  artisan   migrate ",
        ] {
            assert_eq!(
                artisan_args(line).unwrap(),
                ["artisan", "migrate"],
                "{line}"
            );
        }
    }

    #[test]
    fn command_spec_refuses_a_proxy() {
        let dir = folder(&[("package.json", r#"{"scripts":{"build":"vite build"}}"#)]);
        let mut s = laravel(dir.path());
        s.kind = Some(crate::config::SiteKind::Proxy);
        let d = DataDirs::new("/data".into());
        let cmd = SiteCommand::Npm {
            script: "build".into(),
        };
        let e = command_spec(&d, &s, &cmd, std::ffi::OsStr::new("")).unwrap_err();
        assert!(e.contains("Proxy"), "{e}");
    }

    #[test]
    fn artisan_args_refuse_empty_input() {
        for line in ["", "   ", "php artisan", "artisan", "\"\""] {
            assert!(artisan_args(line).is_err(), "{line:?}");
        }
    }

    fn laravel(dir: &Path) -> Site {
        let mut s = Site::new("shop".into(), dir.to_path_buf(), "8.4".into());
        s.kind = Some(crate::config::SiteKind::Laravel);
        s
    }

    #[test]
    fn command_spec_runs_the_scripts_with_the_apps_tools() {
        let dir = folder(&[
            ("package.json", r#"{"scripts":{"build":"vite build"}}"#),
            ("composer.json", r#"{"scripts":{"test":"phpunit"}}"#),
            ("artisan", ""),
        ]);
        let d = DataDirs::new("/data".into());
        let site = laravel(dir.path());
        let npm = command_spec(
            &d,
            &site,
            &SiteCommand::Npm {
                script: "build".into(),
            },
            OsStr::new(""),
        )
        .unwrap();
        assert!(npm.exe.ends_with(crate::setup::exe_name("node")));
        assert_eq!(&npm.args[1..], ["run", "build"]);
        assert_eq!(npm.cwd, dir.path());
        assert_eq!(npm.log, d.site_logs("shop").join("command.log"));
        assert_eq!(npm.name, "site:shop:command");
        let c = command_spec(
            &d,
            &site,
            &SiteCommand::Composer {
                script: "test".into(),
            },
            OsStr::new(""),
        )
        .unwrap();
        assert!(c.args[0].ends_with("composer.phar"));
        assert_eq!(&c.args[1..], ["run-script", "test"]);
        let a = command_spec(
            &d,
            &site,
            &SiteCommand::Artisan {
                line: "migrate --seed".into(),
            },
            OsStr::new(""),
        )
        .unwrap();
        assert!(a.exe.ends_with(crate::setup::exe_name("php")));
        assert_eq!(a.args, ["artisan", "migrate", "--seed"]);
        assert!(a.env.iter().any(|(k, _)| k == "PHPRC"));
    }

    #[test]
    fn command_spec_refuses_unknown_scripts_and_artisan_without_artisan() {
        let dir = folder(&[("package.json", r#"{"scripts":{"build":"vite build"}}"#)]);
        let d = DataDirs::new("/data".into());
        let site = laravel(dir.path());
        let e = |c: SiteCommand| command_spec(&d, &site, &c, OsStr::new("")).unwrap_err();
        assert_eq!(
            e(SiteCommand::Npm {
                script: "build; rm -rf /".into()
            }),
            "package.json has no script called build; rm -rf /"
        );
        assert_eq!(
            e(SiteCommand::Composer {
                script: "build".into()
            }),
            "composer.json has no script called build"
        );
        assert_eq!(
            e(SiteCommand::Artisan {
                line: "migrate".into()
            }),
            "This site has no artisan file."
        );
    }
}
