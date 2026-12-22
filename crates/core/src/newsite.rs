//! New Laravel site (design §6.5): the name check, the steps, and each step's
//! commands, copied from `laravel/installer` (checked 2026-12-17).

use crate::config::{Config, SiteKind};
use crate::devscript::Program;
use crate::names::unique_name;
use crate::services::DbNeed;
use crate::spawn::RunError;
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

/// What a new site needs (`wanted`) that Setup has not installed yet
/// (`missing` is `setup::missing_parts`), said in one sentence; `None` when nothing.
pub fn needs_setup(
    missing: &[crate::setup::Part],
    wanted: &[crate::setup::Part],
) -> Option<String> {
    use crate::setup::Part;
    let names: Vec<&str> = [
        (Part::Composer, "Composer"),
        (Part::Node, "Node"),
        (Part::MariaDb, "MariaDB"),
        (Part::WpCli, "WP-CLI"),
    ]
    .into_iter()
    .filter(|(p, _)| missing.contains(p) && wanted.contains(p))
    .map(|(_, n)| n)
    .collect();
    let list = match names.as_slice() {
        [] => return None,
        [one] => format!("{one} is"),
        [rest @ .., last] => format!("{} and {last} are", rest.join(", ")),
    };
    Some(format!(
        "{list} not installed yet. Run Setup from the Sites page first."
    ))
}

/// What the New site job makes: a Laravel site or a Node app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewRequest {
    Laravel(NewSiteOptions),
    Node(crate::newnode::NewNodeOptions),
    WordPress(crate::newwp::NewWpOptions),
}

impl NewRequest {
    pub fn name(&self) -> &str {
        match self {
            NewRequest::Laravel(o) => &o.name,
            NewRequest::Node(o) => &o.name,
            NewRequest::WordPress(o) => &o.name,
        }
    }

    pub fn steps(&self) -> Vec<Step> {
        match self {
            NewRequest::Laravel(o) => steps(o),
            NewRequest::Node(_) => crate::newnode::steps(),
            NewRequest::WordPress(_) => crate::newwp::steps(),
        }
    }

    /// The Setup parts it runs with.
    pub fn wanted_parts(&self) -> Vec<crate::setup::Part> {
        use crate::setup::Part;
        match self {
            NewRequest::Laravel(_) => vec![Part::Composer, Part::Node, Part::MariaDb],
            NewRequest::Node(_) => vec![Part::Node],
            NewRequest::WordPress(_) => vec![Part::MariaDb, Part::WpCli],
        }
    }

    pub fn kind(&self) -> SiteKind {
        match self {
            NewRequest::Laravel(_) => SiteKind::Laravel,
            NewRequest::Node(_) => SiteKind::Node,
            NewRequest::WordPress(_) => SiteKind::WordPress,
        }
    }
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
    Download,
    Config,
    Install,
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
            Step::Download => "Download WordPress",
            Step::Config => "Config",
            Step::Install => "Install",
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
            Step::Download => "download",
            Step::Config => "config",
            Step::Install => "install",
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
    /// What the step log shows instead of `args` (a password masked).
    pub log_args: Option<Vec<String>>,
}

fn cmd(program: Program, args: &[&str], cwd: &Path) -> Cmd {
    Cmd {
        program,
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: cwd.to_path_buf(),
        env: Vec::new(),
        log_args: None,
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
        let mut args = words[1..].to_vec();
        // The job has no keyboard: an artisan command or Composer that asks
        // (install:features asks which auth features) takes its defaults.
        let asks = program == Program::Composer || args.first().is_some_and(|a| a == "artisan");
        if asks && !args.iter().any(|a| a == "--no-interaction" || a == "-n") {
            args.push("--no-interaction".into());
        }
        out.push(Cmd {
            program,
            args,
            cwd: folder.to_path_buf(),
            // npm install and Build are steps of their own.
            env: vec![("LARAVEL_INSTALLER_NO_NODE", "1")],
            log_args: None,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
    Pending,
    Running,
    Done,
    Failed,
    Cancelled,
}

/// What the run needs from the app: running commands, MariaDB, the site list.
pub trait NewSiteEffects {
    fn step(&mut self, step: Step, state: StepState);
    fn run(&mut self, step: Step, cmd: &Cmd) -> Result<(), RunError>;
    /// A line in the step's log.
    fn note(&mut self, step: Step, text: &str);
    fn hold_mariadb(&mut self) -> Result<(), String>;
    fn release_mariadb(&mut self);
    fn ensure_database(&mut self, db: &DbNeed) -> Result<(), String>;
    fn add_site(&mut self, t: &Target, php: &str, kind: SiteKind) -> Result<(), String>;
    /// Whether the owner pressed Cancel.
    fn cancelled(&self) -> bool;
}

/// Runs every step in order; stops at the first that fails or is cancelled.
pub fn run(
    o: &NewSiteOptions,
    t: &Target,
    projects_dir: &Path,
    fx: &mut impl NewSiteEffects,
) -> Result<(), (Step, RunError)> {
    let mut held = false;
    let result = run_steps(&steps(o), fx, |fx, step| {
        do_step(o, t, projects_dir, fx, step, &mut held)
    });
    if held {
        fx.release_mariadb();
    }
    result
}

/// Runs `steps` in order with `each`; stops at the first that fails or is
/// cancelled. A panic in a step fails that step like any failure, so the
/// caller can let go of what it holds and the folder keeps its Delete / Add
/// choices.
pub(crate) fn run_steps<E: NewSiteEffects>(
    steps: &[Step],
    fx: &mut E,
    mut each: impl FnMut(&mut E, Step) -> Result<(), RunError>,
) -> Result<(), (Step, RunError)> {
    let mut result = Ok(());
    for &step in steps {
        // Also between steps: Database and Add site run no command that sees it.
        let r = if fx.cancelled() {
            Err(RunError::Cancelled)
        } else {
            fx.step(step, StepState::Running);
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| each(fx, step)));
            caught.unwrap_or_else(|p| Err(fail(fx, step, internal_error(p.as_ref()))))
        };
        match r {
            Ok(()) => fx.step(step, StepState::Done),
            Err(e) => {
                let state = match e {
                    RunError::Cancelled => StepState::Cancelled,
                    RunError::Failed(_) => StepState::Failed,
                };
                fx.step(step, state);
                result = Err((step, e));
                break;
            }
        }
    }
    result
}

/// What a caught panic says, for the job's error.
pub fn internal_error(p: &(dyn std::any::Any + Send)) -> String {
    let what = p
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    format!("locaDev stopped at an internal error: {what}")
}

/// A failure that is not a command's: said in the step's log too.
pub(crate) fn fail(fx: &mut impl NewSiteEffects, step: Step, text: String) -> RunError {
    fx.note(step, &text);
    RunError::Failed(text)
}

fn run_all(fx: &mut impl NewSiteEffects, step: Step, cmds: &[Cmd]) -> Result<(), RunError> {
    cmds.iter().try_for_each(|c| fx.run(step, c))
}

fn do_step(
    o: &NewSiteOptions,
    t: &Target,
    projects_dir: &Path,
    fx: &mut impl NewSiteEffects,
    step: Step,
    held: &mut bool,
) -> Result<(), RunError> {
    let folder = &t.folder;
    match step {
        Step::Create => {
            if folder.exists() {
                return Err(fail(
                    fx,
                    step,
                    format!("{} already exists", folder.display()),
                ));
            }
            std::fs::create_dir_all(projects_dir).map_err(|e| {
                fail(
                    fx,
                    step,
                    format!("cannot make {}: {e}", projects_dir.display()),
                )
            })?;
            run_all(fx, step, &create_cmds(o, t, projects_dir))?;
            if o.kit != Kit::None {
                let json = std::fs::read_to_string(folder.join("composer.json"))
                    .map_err(|e| fail(fx, step, format!("cannot read composer.json: {e}")))?;
                let hooks = hook_cmds(&json, folder).map_err(|e| fail(fx, step, e))?;
                run_all(fx, step, &hooks)?;
                workflow_php(folder, &o.php).map_err(|e| {
                    fail(fx, step, format!("cannot set the tests' PHP version: {e}"))
                })?;
            }
            Ok(())
        }
        Step::Tests => {
            run_all(fx, step, &pest_cmds(folder))?;
            if o.kit != Kit::None {
                kit_test_edits(folder)
                    .map_err(|e| fail(fx, step, format!("cannot switch the tests to Pest: {e}")))?;
            }
            if folder.join("vendor/bin/pint").is_file() {
                fx.run(step, &pint_cmd(folder))?;
            }
            Ok(())
        }
        Step::Scout => run_all(fx, step, &scout_cmds(folder)),
        Step::Database => {
            let env_file = folder.join(".env");
            let text = std::fs::read_to_string(&env_file)
                .map_err(|_| fail(fx, step, ".env was not made by the Create step".into()))?;
            std::fs::write(
                &env_file,
                crate::envfile::set_keys(&text, &env_values(t, o.scout)),
            )
            .map_err(|e| fail(fx, step, format!("cannot write .env: {e}")))?;
            fx.hold_mariadb().map_err(|e| fail(fx, step, e))?;
            *held = true;
            let db = DbNeed {
                database: t.database.clone(),
                user: "root".into(),
                password: String::new(),
                from_wp_config: false,
            };
            fx.ensure_database(&db).map_err(|e| {
                fail(
                    fx,
                    step,
                    format!("the database {} could not be made: {e}", db.database),
                )
            })
        }
        Step::NpmInstall | Step::Build | Step::Migrate => {
            run_all(fx, step, &node_cmds(step, folder))
        }
        Step::AddSite => fx
            .add_site(t, &o.php, SiteKind::Laravel)
            .map_err(|e| fail(fx, step, e)),
        Step::Download | Step::Config | Step::Install => Err(fail(
            fx,
            step,
            format!("{} is not a Laravel step", step.label()),
        )),
    }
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

    #[derive(Default)]
    struct FakeNewSite {
        calls: Vec<String>,
        states: Vec<(Step, StepState)>,
        /// A command whose words are exactly this fails; one containing
        /// `cancel_on` is cancelled.
        fail_on: Option<&'static str>,
        cancel_on: Option<&'static str>,
        add_error: Option<String>,
        /// The owner presses Cancel while a command containing this runs, and
        /// the command still ends well (it was nearly done).
        cancel_after: Option<&'static str>,
        cancel_pressed: bool,
        /// A command whose words are exactly this panics (a bug in locaDev).
        panic_on: Option<&'static str>,
        /// Written into the folder when create-project runs.
        composer_json: String,
    }

    impl NewSiteEffects for FakeNewSite {
        fn step(&mut self, step: Step, state: StepState) {
            self.states.push((step, state));
        }
        fn run(&mut self, step: Step, cmd: &Cmd) -> Result<(), RunError> {
            let words = cmd.args.join(" ");
            self.calls.push(format!("run {} {words}", step.id()));
            if self.cancel_on.is_some_and(|w| words.contains(w)) {
                return Err(RunError::Cancelled);
            }
            if self.panic_on.is_some_and(|w| words == w) {
                panic!("index out of bounds");
            }
            if self.cancel_after.is_some_and(|w| words.contains(w)) {
                self.cancel_pressed = true;
            }
            if self.fail_on.is_some_and(|w| words == w) {
                return Err(RunError::Failed("stopped with exit code: 1".into()));
            }
            if cmd.args[0] == "create-project" {
                let folder = Path::new(&cmd.args[2]);
                std::fs::create_dir_all(folder).unwrap();
                std::fs::write(folder.join("composer.json"), &self.composer_json).unwrap();
                std::fs::write(
                    folder.join(".env"),
                    "APP_URL=http://localhost\nDB_CONNECTION=sqlite\n# DB_HOST=127.0.0.1\n",
                )
                .unwrap();
            }
            Ok(())
        }
        fn note(&mut self, step: Step, text: &str) {
            self.calls.push(format!("note {} {text}", step.id()));
        }
        fn hold_mariadb(&mut self) -> Result<(), String> {
            self.calls.push("hold".into());
            Ok(())
        }
        fn release_mariadb(&mut self) {
            self.calls.push("release".into());
        }
        fn ensure_database(&mut self, db: &DbNeed) -> Result<(), String> {
            self.calls
                .push(format!("db {}:{}:{}", db.database, db.user, db.password));
            Ok(())
        }
        fn add_site(&mut self, t: &Target, php: &str, kind: SiteKind) -> Result<(), String> {
            assert_eq!(kind, SiteKind::Laravel);
            self.calls.push(format!("add {} {php}", t.name));
            match &self.add_error {
                Some(e) => Err(e.clone()),
                None => Ok(()),
            }
        }
        fn cancelled(&self) -> bool {
            self.cancel_pressed
        }
    }

    const HOOKED: &str = r#"{"extra":{"laravel":{"installer":{"post-create-project":["@php artisan install:features --ansi"]}}}}"#;

    fn run_target(dir: &Path) -> Target {
        Target {
            name: "shop".into(),
            url: "https://shop.bas".into(),
            folder: dir.join("Sites").join("shop"),
            database: "shop".into(),
        }
    }

    fn count(calls: &[String], what: &str) -> usize {
        calls.iter().filter(|c| *c == what).count()
    }

    #[test]
    fn a_full_run_goes_through_every_step_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let t = run_target(dir.path());
        let o = NewSiteOptions {
            php: "8.3".into(),
            ..opts(Kit::React, Tests::Pest, true)
        };
        let mut fx = FakeNewSite {
            composer_json: HOOKED.into(),
            ..Default::default()
        };
        run(&o, &t, &dir.path().join("Sites"), &mut fx).unwrap();
        let mut want = Vec::new();
        for step in steps(&o) {
            want.push((step, StepState::Running));
            want.push((step, StepState::Done));
        }
        assert_eq!(fx.states, want);
        assert!(
            fx.calls.contains(
                &"run create artisan install:features --ansi --no-interaction".to_string()
            )
        );
        assert!(fx.calls.contains(&"db shop:root:".to_string()));
        assert!(fx.calls.contains(&"add shop 8.3".to_string()));
        assert_eq!(count(&fx.calls, "hold"), 1);
        assert_eq!(count(&fx.calls, "release"), 1);
        let hold = fx.calls.iter().position(|c| c == "hold").unwrap();
        let migrate = fx
            .calls
            .iter()
            .position(|c| c.starts_with("run migrate"))
            .unwrap();
        let release = fx.calls.iter().position(|c| c == "release").unwrap();
        assert!(hold < migrate && migrate < release);
        let env = std::fs::read_to_string(t.folder.join(".env")).unwrap();
        assert!(env.contains("DB_CONNECTION=mysql\n"), "{env}");
        assert!(env.contains("DB_HOST=127.0.0.1\n"), "{env}");
        assert!(env.contains("APP_URL=https://shop.bas\n"), "{env}");
        assert!(env.contains("SCOUT_DRIVER=meilisearch\n"), "{env}");
    }

    #[test]
    fn a_failed_step_stops_the_run_and_lets_mariadb_go() {
        let dir = tempfile::tempdir().unwrap();
        let t = run_target(dir.path());
        let o = opts(Kit::None, Tests::Phpunit, false);
        let mut fx = FakeNewSite {
            fail_on: Some("install"),
            composer_json: "{}".into(),
            ..Default::default()
        };
        let r = run(&o, &t, &dir.path().join("Sites"), &mut fx);
        assert!(
            matches!(r, Err((Step::NpmInstall, RunError::Failed(_)))),
            "{r:?}"
        );
        assert_eq!(
            fx.states.last().unwrap(),
            &(Step::NpmInstall, StepState::Failed)
        );
        for later in [Step::Build, Step::Migrate, Step::AddSite] {
            assert!(!fx.states.iter().any(|(s, _)| *s == later));
        }
        assert_eq!(count(&fx.calls, "release"), 1);
        assert!(t.folder.is_dir(), "the folder is kept");
    }

    #[test]
    fn cancel_marks_the_step_and_runs_nothing_after() {
        let dir = tempfile::tempdir().unwrap();
        let t = run_target(dir.path());
        let mut fx = FakeNewSite {
            cancel_on: Some("create-project"),
            ..Default::default()
        };
        let r = run(
            &opts(Kit::None, Tests::Pest, false),
            &t,
            &dir.path().join("Sites"),
            &mut fx,
        );
        assert_eq!(r, Err((Step::Create, RunError::Cancelled)));
        assert_eq!(
            fx.states,
            [
                (Step::Create, StepState::Running),
                (Step::Create, StepState::Cancelled)
            ]
        );
        assert_eq!(fx.calls.iter().filter(|c| c.starts_with("run ")).count(), 1);
        assert_eq!(count(&fx.calls, "hold"), 0);
        assert_eq!(count(&fx.calls, "release"), 0);
    }

    #[test]
    fn a_new_site_needs_composer_node_and_mariadb_installed() {
        use crate::setup::Part;
        let laravel = NewRequest::Laravel(opts(Kit::None, Tests::Pest, false)).wanted_parts();
        let laravel_parts = laravel.as_slice();
        assert_eq!(needs_setup(&[], laravel_parts), None);
        // Tools a new site doesn't use don't matter.
        assert_eq!(
            needs_setup(&[Part::Meilisearch, Part::Mailpit, Part::Ca], laravel_parts),
            None
        );
        assert_eq!(
            needs_setup(&[Part::Node], laravel_parts).unwrap(),
            "Node is not installed yet. Run Setup from the Sites page first."
        );
        assert_eq!(
            needs_setup(
                &[Part::Composer, Part::Mailpit, Part::MariaDb],
                laravel_parts
            )
            .unwrap(),
            "Composer and MariaDB are not installed yet. Run Setup from the Sites page first."
        );
        assert_eq!(
            needs_setup(&[Part::MariaDb, Part::Node, Part::Composer], laravel_parts).unwrap(),
            "Composer, Node and MariaDB are not installed yet. Run Setup from the Sites page first."
        );
    }

    #[test]
    fn a_panic_in_a_step_fails_it_and_lets_mariadb_go() {
        let dir = tempfile::tempdir().unwrap();
        let t = run_target(dir.path());
        // npm install runs after Database, so MariaDB is held.
        let mut fx = FakeNewSite {
            panic_on: Some("install"),
            ..Default::default()
        };
        let r = run(
            &opts(Kit::None, Tests::Phpunit, false),
            &t,
            &dir.path().join("Sites"),
            &mut fx,
        );
        let Err((step, RunError::Failed(msg))) = r else {
            panic!("{r:?}");
        };
        assert_eq!(step, Step::NpmInstall);
        assert!(
            msg.contains("internal error") && msg.contains("index out of bounds"),
            "{msg}"
        );
        assert_eq!(
            fx.states.last(),
            Some(&(Step::NpmInstall, StepState::Failed))
        );
        assert_eq!(count(&fx.calls, "release"), 1);
        assert!(!fx.calls.iter().any(|c| c.starts_with("add ")));
    }

    #[test]
    fn a_cancel_pressed_as_the_last_command_ends_adds_no_site() {
        let dir = tempfile::tempdir().unwrap();
        let t = run_target(dir.path());
        let mut fx = FakeNewSite {
            cancel_after: Some("migrate"),
            ..Default::default()
        };
        let r = run(
            &opts(Kit::None, Tests::Phpunit, false),
            &t,
            &dir.path().join("Sites"),
            &mut fx,
        );
        assert_eq!(r, Err((Step::AddSite, RunError::Cancelled)));
        assert_eq!(
            fx.states[fx.states.len() - 2..],
            [
                (Step::Migrate, StepState::Done),
                (Step::AddSite, StepState::Cancelled)
            ]
        );
        assert!(
            !fx.calls.iter().any(|c| c.starts_with("add ")),
            "{:?}",
            fx.calls
        );
        assert_eq!(count(&fx.calls, "release"), 1);
    }

    #[test]
    fn a_declined_add_fails_only_the_last_step() {
        let dir = tempfile::tempdir().unwrap();
        let t = run_target(dir.path());
        let msg = "shop.bas was not added: Windows asked for permission to change the hosts file and it was not given.";
        let mut fx = FakeNewSite {
            add_error: Some(msg.into()),
            composer_json: "{}".into(),
            ..Default::default()
        };
        let r = run(
            &opts(Kit::None, Tests::Phpunit, false),
            &t,
            &dir.path().join("Sites"),
            &mut fx,
        );
        assert_eq!(r, Err((Step::AddSite, RunError::Failed(msg.into()))));
        let failed: Vec<_> = fx
            .states
            .iter()
            .filter(|(_, st)| *st == StepState::Failed)
            .collect();
        assert_eq!(failed, [&(Step::AddSite, StepState::Failed)]);
        assert_eq!(count(&fx.calls, "release"), 1);
    }

    #[test]
    fn a_folder_that_appeared_meanwhile_is_not_touched() {
        let dir = tempfile::tempdir().unwrap();
        let t = run_target(dir.path());
        std::fs::create_dir_all(&t.folder).unwrap();
        std::fs::write(t.folder.join("mine.txt"), "keep").unwrap();
        let mut fx = FakeNewSite::default();
        let r = run(
            &opts(Kit::None, Tests::Phpunit, false),
            &t,
            &dir.path().join("Sites"),
            &mut fx,
        );
        assert!(matches!(r, Err((Step::Create, RunError::Failed(_)))));
        assert!(!fx.calls.iter().any(|c| c.starts_with("run ")));
        assert_eq!(
            std::fs::read_to_string(t.folder.join("mine.txt")).unwrap(),
            "keep"
        );
    }

    #[test]
    fn a_kit_hook_locadev_will_not_run_fails_create() {
        let dir = tempfile::tempdir().unwrap();
        let t = run_target(dir.path());
        let mut fx = FakeNewSite {
            composer_json:
                r#"{"extra":{"laravel":{"installer":{"post-create-project":["bash x.sh"]}}}}"#
                    .into(),
            ..Default::default()
        };
        let r = run(
            &opts(Kit::Vue, Tests::Phpunit, false),
            &t,
            &dir.path().join("Sites"),
            &mut fx,
        );
        match r {
            Err((Step::Create, RunError::Failed(m))) => assert!(m.contains("bash x.sh"), "{m}"),
            other => panic!("{other:?}"),
        }
        assert!(
            fx.calls
                .iter()
                .any(|c| c.starts_with("note create") && c.contains("bash x.sh"))
        );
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
        // No keyboard behind the job: the kit's prompts take their defaults.
        assert_eq!(
            c[0].args,
            s(&["artisan", "install:features", "--ansi", "--no-interaction"])
        );
        assert_eq!(c[0].cwd, folder);
        // npm install and Build are steps of their own.
        assert_eq!(c[0].env, [("LARAVEL_INSTALLER_NO_NODE", "1")]);
        assert_eq!(c[1].program, Program::Composer);
        assert_eq!(c[1].args, s(&["dump-autoload", "--no-interaction"]));
        assert_eq!(c[1].env, [("LARAVEL_INSTALLER_NO_NODE", "1")]);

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
                env: vec![],
                log_args: None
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
