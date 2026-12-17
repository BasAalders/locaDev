//! New Laravel site (design §6.5): the name check, the steps, and each step's
//! commands, copied from `laravel/installer` (checked 2026-12-17).

use crate::config::Config;
use crate::devscript::Program;
use crate::names::unique_name;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kit {
    None,
    React,
    Vue,
    Svelte,
    Livewire,
}

impl Kit {
    /// The Composer package `create-project` makes the site from.
    pub fn package(self) -> &'static str {
        match self {
            Kit::None => "laravel/laravel",
            Kit::React => "laravel/react-starter-kit",
            Kit::Vue => "laravel/vue-starter-kit",
            Kit::Svelte => "laravel/svelte-starter-kit",
            Kit::Livewire => "laravel/livewire-starter-kit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tests {
    Pest,
    Phpunit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewSiteOptions {
    pub name: String,
    pub php: String,
    pub kit: Kit,
    pub tests: Tests,
    pub scout: bool,
}

/// Where and as what the new site is made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    pub name: String,
    pub url: String,
    pub folder: PathBuf,
    pub database: String,
}

/// The name as `.bas` name and folder in the projects folder; refused when
/// the folder is there already (nothing is written either way).
pub fn check(cfg: &Config, wanted: &str) -> Result<Target, String> {
    let name = unique_name(cfg, wanted).map_err(|e| e.to_string())?;
    let folder = cfg.settings.projects_dir.join(&name);
    // nginx reads `$` as the start of a variable and cannot escape it.
    if folder.to_string_lossy().contains('$') {
        return Err(format!(
            "{} has a $ in its path, which nginx cannot serve.",
            folder.display()
        ));
    }
    if folder.exists() {
        return Err(format!(
            "{} already exists. Pick another name.",
            folder.display()
        ));
    }
    Ok(Target {
        url: format!("https://{name}.bas"),
        database: name.replace('-', "_"),
        folder,
        name,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    Create,
    Tests,
    Scout,
    Database,
    NpmInstall,
    Build,
    Migrate,
    AddSite,
}

impl Step {
    pub fn label(self) -> &'static str {
        match self {
            Step::Create => "Create project",
            Step::Tests => "Tests",
            Step::Scout => "Scout",
            Step::Database => "Database",
            Step::NpmInstall => "npm install",
            Step::Build => "Build",
            Step::Migrate => "Migrate",
            Step::AddSite => "Add site",
        }
    }

    /// The kebab name: the step's id in the window and its log file name.
    pub fn id(self) -> &'static str {
        match self {
            Step::Create => "create",
            Step::Tests => "tests",
            Step::Scout => "scout",
            Step::Database => "database",
            Step::NpmInstall => "npm-install",
            Step::Build => "build",
            Step::Migrate => "migrate",
            Step::AddSite => "add-site",
        }
    }
}

/// The steps that run for these options, in order.
pub fn steps(o: &NewSiteOptions) -> Vec<Step> {
    let mut out = vec![Step::Create];
    if o.tests == Tests::Pest {
        out.push(Step::Tests);
    }
    if o.scout {
        out.push(Step::Scout);
    }
    out.extend([
        Step::Database,
        Step::NpmInstall,
        Step::Build,
        Step::Migrate,
        Step::AddSite,
    ]);
    out
}

/// One command with the app's tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    pub program: Program,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(&'static str, &'static str)>,
}

fn cmd(program: Program, args: &[&str], cwd: &Path) -> Cmd {
    Cmd {
        program,
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: cwd.to_path_buf(),
        env: Vec::new(),
    }
}

pub fn create_cmds(o: &NewSiteOptions, t: &Target, projects_dir: &Path) -> Vec<Cmd> {
    let folder = t.folder.to_string_lossy().into_owned();
    let mut create = match o.kit {
        Kit::None => cmd(
            Program::Composer,
            &[
                "create-project",
                o.kit.package(),
                &folder,
                "--remove-vcs",
                "--prefer-dist",
                "--no-scripts",
                "--no-interaction",
            ],
            projects_dir,
        ),
        _ => cmd(
            Program::Composer,
            &[
                "create-project",
                o.kit.package(),
                &folder,
                "--stability=dev",
                "--remove-vcs",
                "--no-interaction",
            ],
            projects_dir,
        ),
    };
    if o.kit != Kit::None {
        // The kit's own hooks run after create-project (`hook_cmds`).
        create.env.push(("LARAVEL_INSTALLER_DEFER_HOOKS", "1"));
    }
    vec![
        create,
        cmd(
            Program::Composer,
            &["run", "post-root-package-install", "--no-interaction"],
            &t.folder,
        ),
        cmd(
            Program::Php,
            &["artisan", "key:generate", "--ansi"],
            &t.folder,
        ),
    ]
}

/// A starter kit's `extra.laravel.installer.post-create-project` hooks.
pub fn hook_cmds(composer_json: &str, folder: &Path) -> Result<Vec<Cmd>, String> {
    let json: serde_json::Value = serde_json::from_str(composer_json)
        .map_err(|e| format!("the new project's composer.json can't be read: {e}"))?;
    let hooks = &json["extra"]["laravel"]["installer"]["post-create-project"];
    let mut out = Vec::new();
    for hook in hooks.as_array().into_iter().flatten() {
        let Some(hook) = hook.as_str().filter(|h| !h.is_empty()) else {
            continue;
        };
        let words = crate::devscript::split_args(hook);
        let program = match words.first().map(String::as_str) {
            Some("@php") => Program::Php,
            Some("@composer") => Program::Composer,
            _ => {
                return Err(format!(
                    "the starter kit asks to run \"{hook}\", which locaDev does not run"
                ));
            }
        };
        out.push(Cmd {
            program,
            args: words[1..].to_vec(),
            cwd: folder.to_path_buf(),
            env: Vec::new(),
        });
    }
    Ok(out)
}

pub fn pest_cmds(folder: &Path) -> Vec<Cmd> {
    let c = Program::Composer;
    let p = Program::Php;
    let list: [(Program, &[&str]); 7] = [
        (c, &["remove", "phpunit/phpunit", "--dev", "--no-update"]),
        (
            c,
            &[
                "require",
                "pestphp/pest",
                "pestphp/pest-plugin-laravel",
                "--no-update",
                "--dev",
            ],
        ),
        (c, &["update"]),
        (p, &["vendor/bin/pest", "--init"]),
        (c, &["require", "pestphp/pest-plugin-drift", "--dev"]),
        (p, &["vendor/bin/pest", "--drift"]),
        (c, &["remove", "pestphp/pest-plugin-drift", "--dev"]),
    ];
    list.into_iter()
        .map(|(program, args)| {
            let mut c = cmd(program, args, folder);
            if program == Program::Composer {
                c.args.push("--no-interaction".into());
            }
            c.env.push(("PEST_NO_SUPPORT", "true"));
            c
        })
        .collect()
}

pub fn pint_cmd(folder: &Path) -> Cmd {
    cmd(Program::Php, &["vendor/bin/pint", "tests"], folder)
}

pub fn scout_cmds(folder: &Path) -> Vec<Cmd> {
    vec![
        cmd(
            Program::Composer,
            &[
                "require",
                "laravel/scout",
                "meilisearch/meilisearch-php",
                "http-interop/http-factory-guzzle",
                "--no-interaction",
            ],
            folder,
        ),
        cmd(
            Program::Php,
            &[
                "artisan",
                "vendor:publish",
                "--provider=Laravel\\Scout\\ScoutServiceProvider",
                "--no-interaction",
            ],
            folder,
        ),
    ]
}

/// `npm install`, `npm run build` or `php artisan migrate`.
pub fn node_cmds(step: Step, folder: &Path) -> Vec<Cmd> {
    match step {
        Step::NpmInstall => vec![cmd(Program::Npm, &["install"], folder)],
        Step::Build => vec![cmd(Program::Npm, &["run", "build"], folder)],
        Step::Migrate => vec![cmd(
            Program::Php,
            &["artisan", "migrate", "--force", "--no-interaction"],
            folder,
        )],
        _ => Vec::new(),
    }
}

/// What the new site's `.env` gets (design §6.5).
pub fn env_values(t: &Target, scout: bool) -> Vec<(&'static str, String)> {
    let mut v = vec![
        ("APP_URL", t.url.clone()),
        ("DB_CONNECTION", "mysql".into()),
        ("DB_HOST", "127.0.0.1".into()),
        ("DB_PORT", "3306".into()),
        ("DB_DATABASE", t.database.clone()),
        ("DB_USERNAME", "root".into()),
        ("DB_PASSWORD", String::new()),
        ("MAIL_MAILER", "smtp".into()),
        ("MAIL_HOST", "127.0.0.1".into()),
        ("MAIL_PORT", "1025".into()),
    ];
    if scout {
        v.push(("SCOUT_DRIVER", "meilisearch".into()));
        v.push(("MEILISEARCH_HOST", "http://127.0.0.1:7700".into()));
        v.push(("MEILISEARCH_KEY", String::new()));
    }
    v
}

/// The installer's Pest edits for a starter kit. Missing files are skipped.
pub fn kit_test_edits(folder: &Path) -> std::io::Result<()> {
    replace_in(
        &folder.join(".github/workflows/tests.yml"),
        "./vendor/bin/phpunit",
        "./vendor/bin/pest",
    )?;
    replace_in(
        &folder.join("tests/Pest.php"),
        " // ->use(RefreshDatabase::class)",
        "    ->use(RefreshDatabase::class)",
    )?;
    let mut files = Vec::new();
    files_under(&folder.join("tests"), &mut files)?;
    for f in files {
        replace_in(
            &f,
            "\n\nuses(\\Illuminate\\Foundation\\Testing\\RefreshDatabase::class);",
            "",
        )?;
    }
    Ok(())
}

/// Replaces every `from` in a file; a missing file is left alone.
fn replace_in(file: &Path, from: &str, to: &str) -> std::io::Result<()> {
    match std::fs::read_to_string(file) {
        Ok(text) if text.contains(from) => std::fs::write(file, text.replace(from, to)),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let ty = entry.file_type()?;
        if ty.is_dir() {
            files_under(&entry.path(), out)?;
        } else if ty.is_file() {
            out.push(entry.path());
        }
    }
    Ok(())
}

/// `php-version: 'N.N'` in the kit's test workflow → the chosen PHP.
pub fn workflow_php(folder: &Path, php: &str) -> std::io::Result<()> {
    let file = folder.join(".github/workflows/tests.yml");
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    const KEY: &str = "php-version: '";
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find(KEY) {
        out.push_str(&rest[..i + KEY.len()]);
        rest = &rest[i + KEY.len()..];
        let end = rest.find('\'').unwrap_or(0);
        let value = &rest[..end];
        let is_version = value
            .split_once('.')
            .is_some_and(|(a, b)| is_digits(a) && is_digits(b));
        if is_version {
            out.push_str(php);
            rest = &rest[end..];
        }
    }
    out.push_str(rest);
    if out != text {
        std::fs::write(&file, out)?;
    }
    Ok(())
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Site;

    fn opts(kit: Kit, tests: Tests, scout: bool) -> NewSiteOptions {
        NewSiteOptions {
            name: "shop".into(),
            php: "8.4".into(),
            kit,
            tests,
            scout,
        }
    }

    fn cfg_in(dir: &Path) -> Config {
        let mut cfg = Config::default();
        cfg.settings.projects_dir = dir.join("Sites");
        cfg
    }

    fn target(folder: &Path) -> Target {
        Target {
            name: "my-shop".into(),
            url: "https://my-shop.bas".into(),
            folder: folder.into(),
            database: "my_shop".into(),
        }
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn check_cleans_the_name_and_builds_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_in(dir.path());
        let t = check(&cfg, "My Shop!").unwrap();
        assert_eq!(
            t,
            Target {
                name: "my-shop".into(),
                url: "https://my-shop.bas".into(),
                folder: dir.path().join("Sites").join("my-shop"),
                database: "my_shop".into(),
            }
        );
        assert!(!dir.path().join("Sites").exists(), "check writes nothing");
    }

    #[test]
    fn check_refuses_an_existing_folder_a_taken_name_and_a_dollar() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = cfg_in(dir.path());
        std::fs::create_dir_all(dir.path().join("Sites").join("blog")).unwrap();
        let e = check(&cfg, "blog").unwrap_err();
        assert!(e.contains("already exists"), "{e}");

        cfg.sites
            .push(Site::new("shop".into(), "/x/shop".into(), "8.4".into()));
        let e = check(&cfg, "Shop").unwrap_err();
        assert_eq!(e, "a site called \"shop\" already exists");

        cfg.settings.projects_dir = dir.path().join("my$sites");
        let e = check(&cfg, "news").unwrap_err();
        assert!(e.contains("has a $ in its path"), "{e}");

        assert!(check(&cfg_in(dir.path()), "---").is_err());
    }

    #[test]
    fn steps_show_only_what_runs() {
        use Step as S;
        assert_eq!(
            steps(&opts(Kit::None, Tests::Phpunit, false)),
            [
                S::Create,
                S::Database,
                S::NpmInstall,
                S::Build,
                S::Migrate,
                S::AddSite
            ]
        );
        assert_eq!(
            steps(&opts(Kit::React, Tests::Pest, true)),
            [
                S::Create,
                S::Tests,
                S::Scout,
                S::Database,
                S::NpmInstall,
                S::Build,
                S::Migrate,
                S::AddSite
            ]
        );
    }

    #[test]
    fn steps_serialize_as_kebab_ids() {
        for step in [Step::Create, Step::NpmInstall, Step::AddSite] {
            assert_eq!(
                serde_json::to_value(step).unwrap(),
                serde_json::json!(step.id())
            );
        }
    }

    #[test]
    fn create_without_a_kit_is_the_installers_skeleton_command() {
        let folder = Path::new("/p/my-shop");
        let c = create_cmds(
            &opts(Kit::None, Tests::Phpunit, false),
            &target(folder),
            Path::new("/p"),
        );
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].program, Program::Composer);
        assert_eq!(
            c[0].args,
            s(&[
                "create-project",
                "laravel/laravel",
                "/p/my-shop",
                "--remove-vcs",
                "--prefer-dist",
                "--no-scripts",
                "--no-interaction"
            ])
        );
        assert_eq!(c[0].cwd, PathBuf::from("/p"));
        assert!(c[0].env.is_empty());
        assert_eq!(c[1].program, Program::Composer);
        assert_eq!(
            c[1].args,
            s(&["run", "post-root-package-install", "--no-interaction"])
        );
        assert_eq!(c[1].cwd, folder);
        assert_eq!(c[2].program, Program::Php);
        assert_eq!(c[2].args, s(&["artisan", "key:generate", "--ansi"]));
        assert_eq!(c[2].cwd, folder);
    }

    #[test]
    fn a_kit_is_made_from_its_dev_code_with_hooks_deferred() {
        let c = create_cmds(
            &opts(Kit::Svelte, Tests::Pest, false),
            &target(Path::new("/p/my-shop")),
            Path::new("/p"),
        );
        assert_eq!(
            c[0].args,
            s(&[
                "create-project",
                "laravel/svelte-starter-kit",
                "/p/my-shop",
                "--stability=dev",
                "--remove-vcs",
                "--no-interaction"
            ])
        );
        assert_eq!(c[0].env, [("LARAVEL_INSTALLER_DEFER_HOOKS", "1")]);
        assert_eq!(c.len(), 3);
    }

    #[test]
    fn kit_hooks_map_php_and_composer_and_refuse_the_rest() {
        let folder = Path::new("/p/shop");
        let json = r#"{"extra":{"laravel":{"installer":{"post-create-project":
            ["@php artisan install:features --ansi", "@composer dump-autoload", ""]}}}}"#;
        let c = hook_cmds(json, folder).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].program, Program::Php);
        assert_eq!(c[0].args, s(&["artisan", "install:features", "--ansi"]));
        assert_eq!(c[0].cwd, folder);
        assert_eq!(c[1].program, Program::Composer);
        assert_eq!(c[1].args, s(&["dump-autoload"]));

        let bad = r#"{"extra":{"laravel":{"installer":{"post-create-project":["rm -rf x"]}}}}"#;
        let e = hook_cmds(bad, folder).unwrap_err();
        assert!(e.contains("\"rm -rf x\""), "{e}");

        assert_eq!(hook_cmds(r#"{"name":"x"}"#, folder).unwrap(), vec![]);
        assert!(hook_cmds("not json", folder).is_err());
    }

    #[test]
    fn pest_is_set_up_like_the_installer() {
        let folder = Path::new("/p/shop");
        let c = pest_cmds(folder);
        let args: Vec<_> = c.iter().map(|c| (c.program, c.args.clone())).collect();
        assert_eq!(
            args,
            vec![
                (
                    Program::Composer,
                    s(&[
                        "remove",
                        "phpunit/phpunit",
                        "--dev",
                        "--no-update",
                        "--no-interaction"
                    ])
                ),
                (
                    Program::Composer,
                    s(&[
                        "require",
                        "pestphp/pest",
                        "pestphp/pest-plugin-laravel",
                        "--no-update",
                        "--dev",
                        "--no-interaction"
                    ])
                ),
                (Program::Composer, s(&["update", "--no-interaction"])),
                (Program::Php, s(&["vendor/bin/pest", "--init"])),
                (
                    Program::Composer,
                    s(&[
                        "require",
                        "pestphp/pest-plugin-drift",
                        "--dev",
                        "--no-interaction"
                    ])
                ),
                (Program::Php, s(&["vendor/bin/pest", "--drift"])),
                (
                    Program::Composer,
                    s(&[
                        "remove",
                        "pestphp/pest-plugin-drift",
                        "--dev",
                        "--no-interaction"
                    ])
                ),
            ]
        );
        assert!(
            c.iter()
                .all(|c| c.env == [("PEST_NO_SUPPORT", "true")] && c.cwd == folder)
        );
        assert_eq!(pint_cmd(folder).args, s(&["vendor/bin/pint", "tests"]));
    }

    #[test]
    fn scout_and_node_steps() {
        let folder = Path::new("/p/shop");
        let c = scout_cmds(folder);
        assert_eq!(
            c[0].args,
            s(&[
                "require",
                "laravel/scout",
                "meilisearch/meilisearch-php",
                "http-interop/http-factory-guzzle",
                "--no-interaction"
            ])
        );
        assert_eq!(c[1].program, Program::Php);
        assert_eq!(
            c[1].args,
            s(&[
                "artisan",
                "vendor:publish",
                "--provider=Laravel\\Scout\\ScoutServiceProvider",
                "--no-interaction"
            ])
        );
        assert_eq!(
            node_cmds(Step::NpmInstall, folder)[0],
            Cmd {
                program: Program::Npm,
                args: s(&["install"]),
                cwd: folder.into(),
                env: vec![]
            }
        );
        assert_eq!(node_cmds(Step::Build, folder)[0].args, s(&["run", "build"]));
        let m = &node_cmds(Step::Migrate, folder)[0];
        assert_eq!(m.program, Program::Php);
        assert_eq!(
            m.args,
            s(&["artisan", "migrate", "--force", "--no-interaction"])
        );
    }

    #[test]
    fn env_values_are_the_spec_list() {
        let t = target(Path::new("/p/my-shop"));
        let v = env_values(&t, false);
        let want = [
            ("APP_URL", "https://my-shop.bas"),
            ("DB_CONNECTION", "mysql"),
            ("DB_HOST", "127.0.0.1"),
            ("DB_PORT", "3306"),
            ("DB_DATABASE", "my_shop"),
            ("DB_USERNAME", "root"),
            ("DB_PASSWORD", ""),
            ("MAIL_MAILER", "smtp"),
            ("MAIL_HOST", "127.0.0.1"),
            ("MAIL_PORT", "1025"),
        ];
        let got: Vec<(&str, &str)> = v.iter().map(|(k, v)| (*k, v.as_str())).collect();
        assert_eq!(got, want);
        let v = env_values(&t, true);
        let tail: Vec<(&str, &str)> = v[10..].iter().map(|(k, v)| (*k, v.as_str())).collect();
        assert_eq!(
            tail,
            [
                ("SCOUT_DRIVER", "meilisearch"),
                ("MEILISEARCH_HOST", "http://127.0.0.1:7700"),
                ("MEILISEARCH_KEY", "")
            ]
        );
    }

    #[test]
    fn kit_test_edits_switch_to_pest_and_refresh_database() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path();
        std::fs::create_dir_all(f.join(".github/workflows")).unwrap();
        std::fs::create_dir_all(f.join("tests/Feature/Auth")).unwrap();
        std::fs::write(
            f.join(".github/workflows/tests.yml"),
            "run: ./vendor/bin/phpunit\n",
        )
        .unwrap();
        std::fs::write(
            f.join("tests/Pest.php"),
            "pest()->extend(TestCase::class)\n // ->use(RefreshDatabase::class)\n",
        )
        .unwrap();
        std::fs::write(
            f.join("tests/Feature/Auth/LoginTest.php"),
            "<?php\n\nuses(\\Illuminate\\Foundation\\Testing\\RefreshDatabase::class);\n\ntest('x');\n",
        )
        .unwrap();
        kit_test_edits(f).unwrap();
        assert_eq!(
            std::fs::read_to_string(f.join(".github/workflows/tests.yml")).unwrap(),
            "run: ./vendor/bin/pest\n"
        );
        assert_eq!(
            std::fs::read_to_string(f.join("tests/Pest.php")).unwrap(),
            "pest()->extend(TestCase::class)\n    ->use(RefreshDatabase::class)\n"
        );
        assert_eq!(
            std::fs::read_to_string(f.join("tests/Feature/Auth/LoginTest.php")).unwrap(),
            "<?php\n\ntest('x');\n"
        );
        // A project without those files is fine.
        kit_test_edits(&dir.path().join("empty")).unwrap();
    }

    #[test]
    fn workflow_php_sets_the_chosen_version() {
        let dir = tempfile::tempdir().unwrap();
        let wf = dir.path().join(".github/workflows/tests.yml");
        std::fs::create_dir_all(wf.parent().unwrap()).unwrap();
        std::fs::write(&wf, "php-version: '8.2'\nphp-version: 'x'\n").unwrap();
        workflow_php(dir.path(), "8.4").unwrap();
        assert_eq!(
            std::fs::read_to_string(&wf).unwrap(),
            "php-version: '8.4'\nphp-version: 'x'\n"
        );
        workflow_php(&dir.path().join("none"), "8.4").unwrap();
    }
}
