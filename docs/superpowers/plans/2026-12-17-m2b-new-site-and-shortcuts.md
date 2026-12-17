# M2b — New site and shortcuts: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** "New Laravel site" makes a working Laravel project with the owner's choices, adds it as an off site, and shows each step's live output. Every site also gets **Open terminal here** and **Open in PhpStorm**.

**Architecture:** As in M2a, the logic that can be tested on any OS lives in `crates/core`:
- the name and folder check;
- the step list and each step's commands, copied from the current `laravel/installer`;
- the `.env` edits and the starter-kit test edits;
- the step-by-step run, behind a `NewSiteEffects` trait, with every failure and cancel path tested on Linux.

`src-tauri` runs the job on its own thread. Each command runs through a new `spawn::run_to_end`, which can be cancelled and stays inside the Job Object. The job takes the sites lock only for short moments: holding MariaDB, making the database and adding the site. The frontend gets a dialog on the Sites page and a `/new` progress page. The shortcuts are a small core module (find PhpStorm, build the terminal's environment) plus two commands. Both start the owner's programs **outside** the Job Object, like `open.rs` already does for the browser.

**Tech Stack:** As M2a. No new crates.

**Spec:** `docs/superpowers/specs/2026-12-17-locadev-design.md`. M2b is §10 item 2, second bullet. The details are in §5.2, §6.5, §6.7 ("Open terminal here"), §7 and §13a. The M1b and M2a rulings (`2026-12-17-m1b-rulings.md`, `2026-12-17-m2a-rulings.md`) still hold.

## What the installer does today (checked 2026-12-17 against `laravel/installer` master, `src/NewCommand.php`)

The spec asked the builder to confirm this; these are the facts the tasks copy:

- **No kit:** `composer create-project laravel/laravel "<dir>" --remove-vcs --prefer-dist --no-scripts`, then `composer run post-root-package-install -d "<dir>"` and `php "<dir>/artisan" key:generate --ansi`.
- **Kit:** `composer create-project laravel/<kit>-starter-kit "<dir>" --stability=dev`, with `LARAVEL_INSTALLER_DEFER_HOOKS=1` in the environment (the kit's own `post-create-project-cmd` runs: key, SQLite file, `migrate --graceful`). Then the same two "initialized" commands. Then the kit's hooks from `composer.json` → `extra.laravel.installer.post-create-project` (today `["@php artisan install:features --ansi"]`), where `@php`/`@composer` mean the installer's own PHP/Composer. Then `.github/workflows/tests.yml`'s `php-version: 'X.Y'` is set to the PHP that made it.
- **Pest** (the env has `PEST_NO_SUPPORT=true`):
  - `composer remove phpunit/phpunit --dev --no-update`
  - `composer require pestphp/pest pestphp/pest-plugin-laravel --no-update --dev`
  - `composer update`
  - `php ./vendor/bin/pest --init`
  - `composer require pestphp/pest-plugin-drift --dev`
  - `php ./vendor/bin/pest --drift`
  - `composer remove pestphp/pest-plugin-drift --dev`

  With a kit it also edits files: in `tests.yml`, `./vendor/bin/phpunit` → `./vendor/bin/pest`; in `tests/Pest.php`, `' // ->use(RefreshDatabase::class)'` → `'    ->use(RefreshDatabase::class)'`; in every file under `tests/`, it removes `"\n\nuses(\Illuminate\Foundation\Testing\RefreshDatabase::class);"`. Last, when `vendor/bin/pint` exists, it runs `php ./vendor/bin/pint tests`.
- **Node:** `npm install`, then `npm run build`.
- **Laravel 13's `composer dev` is `["Composer\\Config::disableProcessTimeout", "@php artisan dev"]`**, no longer `npx concurrently …`, in the skeleton and in every kit. `artisan dev`'s defaults are `artisan serve` (server), `artisan queue:listen --tries=1 --timeout=0` (queue), `artisan pail --timeout=0` (logs, only with `pcntl`), and `npm run dev` (vite) when `package.json` exists. Packages can add more. M2a's reader doesn't know `artisan dev`. Every new site, and every new Laravel 13 project, would get "composer dev could not be used as it is". Task 1 fixes that.

## Small calls in this plan *(my call, the owner may override)*

- **Terminal:** always `cmd.exe` in a new console, not `wt.exe`. On Windows 11, where Windows Terminal is the default terminal, that console opens in Windows Terminal anyway. Starting `wt.exe` directly doesn't reliably pass the app's PATH: a running Windows Terminal opens the new window itself, with its own environment. Spec §6.7 gets that sentence.
- **The terminal's PATH:** the site's PHP folder, the app's Node, the app's Composer folder, then the app's PATH; plus `PHPRC` and an empty `PHP_INI_SCAN_DIR`, like dev processes. `tools\composer\composer.bat` (`@php "%~dp0composer.phar" %*`) makes `composer` work there. The `bin\` shims stay in M5.
- **The terminal and PhpStorm run outside the Job Object** (breakaway, like the browser in `open.rs`). They are the owner's own programs, and quitting locaDev must not close the owner's editor or shell. The hard rule's purpose is "nothing *the app runs for a site* outlives the app", and these are not that.
- **The database name** is the site name with `-` → `_` (`my-shop` → `my_shop`), as the installer does.
- The `.env` edits go to `.env` only, not `.env.example`.
- **A kit's create-project** also gets `--remove-vcs`: a new project should not carry the kit's git history. Every Composer call gets `--no-interaction`.
- **A kit hook that isn't `@php …` or `@composer …` fails the Create step**, naming the hook. locaDev never runs a hook as a shell string.
- **One new site at a time.** The step list shows only the steps that run: Tests only for Pest, Scout only when chosen.
- **The choices are a dialog on the Sites page; the progress is its own page `/new`.** Live output doesn't fit a dialog.
- MariaDB is **held** for the job (started if needed), so turning another site off can't stop it mid-migrate. It is let go at the end. If no site that is on uses MariaDB, it then stops.
- An update can't be installed while a new site is being made.

## Global Constraints

- Everything listens on `127.0.0.1`. The new site's `.env` points at `127.0.0.1:3306` (MariaDB), `127.0.0.1:1025` (Mailpit) and `http://127.0.0.1:7700` (Meilisearch).
- Never build shell command strings: `std::process::Command` with argument lists. Composer runs as `php composer.phar …`, npm as `node npm-cli.js …` (`devscript`'s existing rules).
- Uses only the app's own PHP (the version picked in the dialog), Composer and Node (spec §6.5).
- Every job command is a child of the app, inside the Job Object. A cancel kills its whole process tree. Only the terminal and PhpStorm break away (see the small calls above).
- New Laravel site writes only into the new folder it created, plus the app's own data folder. A folder that already exists is refused before anything runs. Existing projects are never written; Open terminal and Open in PhpStorm write nothing.
- `.env` of a new site gets exactly (spec §6.5):
  - `APP_URL=https://<name>.bas`
  - `DB_CONNECTION=mysql`, `DB_HOST=127.0.0.1`, `DB_PORT=3306`, `DB_DATABASE=<db>`, `DB_USERNAME=root`, `DB_PASSWORD=`
  - `MAIL_MAILER=smtp`, `MAIL_HOST=127.0.0.1`, `MAIL_PORT=1025`
  - with Scout, also `SCOUT_DRIVER=meilisearch`, `MEILISEARCH_HOST=http://127.0.0.1:7700`, `MEILISEARCH_KEY=`
- Step labels, in this order (spec §6.5): Create project · Tests · Scout · Database · npm install · Build · Migrate · Add site.
- The site is added like Add folder (one UAC prompt) and left **off**.
- On a failure, the folder is kept and the app offers **Delete folder** and **Add as site anyway**.
- Before every commit:
  - `cargo fmt --all`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test`
  - `cargo check -p locadev --target x86_64-pc-windows-msvc`
  - `cd frontend && npm run check && npm run build && npm test`

  Linux sessions first run `apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev` and use npm 11 (`npx -y npm@11 install`).
- UI: family-ui components and tokens only. Every new screen has empty, loading and error states. Plain-language messages.

## Review Focus

1. **A name or folder that can't be used.** Examples: "My Shop!" (→ `my-shop`), a name a site already has, a folder that already exists in the projects folder, a projects folder that doesn't exist yet (make it), a `$` in the path. Expected: the dialog says so before Create, and nothing is written. Tests in Task 3 (`check_*`).
2. **A step fails halfway.** Examples: no internet, Packagist or GitHub down, npm errors. Expected: that step shows "failed" with its output, later steps stay "not run", the folder is kept, MariaDB is let go, and **Delete folder** and **Add as site anyway** both work. Tests in Task 4 (`a_failed_step_stops_the_run_and_lets_mariadb_go`) and Task 5 (`delete_folder_only_takes_the_jobs_own_folder`).
3. **Cancel during `composer create-project`**, when PHP has child processes (git, unzip). Expected: the whole tree is gone, the step says "cancelled", nothing is left running, and the folder is offered for deletion. Tests in Task 2 (`run_to_end_can_be_cancelled`) and Task 4 (`cancel_marks_the_step_and_runs_nothing_after`).
4. **Another site is turned off while the new site migrates.** Expected: MariaDB keeps running until the job lets it go. Tests in Task 4 (`a_held_service_survives_the_last_site_turning_off`).
5. **The owner says No to the UAC prompt at "Add site".** Expected: the step fails with the hosts-file message, the folder is kept, and **Add as site anyway** asks again. Tests in Task 4 (`a_declined_add_fails_only_the_last_step`).

---

### Task 1: Laravel 13's `artisan dev` in the dev-script reader

**Files:**
- Modify: `crates/core/src/devscript.rs`
- Modify: `docs/superpowers/specs/2026-12-17-locadev-design.md` §6.3 step 1 (one sentence: Laravel 13 runs `@php artisan dev`, whose default processes locaDev runs itself)

**Interfaces:**
- Produces: `dev_plan` gives, for a dev script with an entry `@php artisan dev` or `php artisan dev` (with any options), `fallback: false` and these processes:
  - `queue` = `Php ["artisan", "queue:listen", "--tries=1", "--timeout=0"]` when `has_artisan`;
  - `vite` = `Npm ["run", "dev"]` when `has_npm_dev`.

  `skipped` contains `"php artisan dev: locaDev runs Laravel's default dev processes itself (queue, vite); processes a package adds to artisan dev are not run"`, with the list made of the processes actually planned. `artisan serve` and `pail` are left out, as for `concurrently`. When `has_npm_dev` is false, the existing `"npm run dev: package.json has no dev script"` note is added.

- [ ] **Step 1: Write the failing tests** in `devscript.rs`:

```rust
const LARAVEL13: &str = r#"{"scripts":{"dev":["Composer\\Config::disableProcessTimeout","@php artisan dev"]}}"#;

#[test]
fn laravel_13_artisan_dev_runs_the_framework_defaults() {
    let p = dev_plan(Some(LARAVEL13), true, true);
    assert!(!p.fallback);
    let names: Vec<_> = p.procs.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["queue", "vite"]);
    assert_eq!(p.procs[0].args, ["artisan", "queue:listen", "--tries=1", "--timeout=0"]);
    assert!(p.skipped.iter().any(|s| s.starts_with("php artisan dev: locaDev runs Laravel's default dev processes itself (queue, vite)")));
    assert!(!p.skipped.iter().any(|s| s.contains("could not be used")));
}

#[test]
fn artisan_dev_without_a_vite_script_runs_only_the_queue() {
    let p = dev_plan(Some(r#"{"scripts":{"dev":"php artisan dev --timestamps"}}"#), true, false);
    assert_eq!(p.procs.len(), 1);
    assert!(p.skipped.iter().any(|s| s == "npm run dev: package.json has no dev script"));
}
```

- [ ] **Step 2:** `cargo test -p locadev-core devscript` → both FAIL.
- [ ] **Step 3: Implement.** In `dev_plan`, before the `concurrently` path: if `dev_entries` has an entry whose `split_args` words, after removing a leading `@` from the first word, start with `php artisan dev`, build the plan above and return. Update the spec sentence.
- [ ] **Step 4:** Run the full pre-commit list → PASS.
- [ ] **Step 5:** Commit `read Laravel 13's artisan dev`.

### Task 2: Running a command to the end, with cancel; the tools' command line in one place

**Files:**
- Modify: `crates/core/src/spawn.rs`: `run_to_end`, `RunError`, and a shared `kill_tree_of`
- Modify: `crates/core/src/devscript.rs`: make the tool command public; add the Composer folder to the run PATH
- Modify: `crates/core/src/setup.rs` and `src-tauri/src/setup.rs`: write `composer.bat` after Composer is installed

**Interfaces:**
- Produces:
  - `spawn::RunError`: `#[derive(Debug, Clone, PartialEq, Eq)] enum { Failed(String), Cancelled }`. `Failed` carries a sentence such as `"stopped with exit code: 1"` or `"cannot start <exe>: <err>"`.
  - `spawn::run_to_end(s: &ProcSpec, cancel: &AtomicBool) -> Result<(), RunError>`:
    - appends stdout and stderr to `s.log`, making the log's folder;
    - stdin is null, and the command is `quiet`;
    - polls `try_wait` every 100 ms;
    - when `cancel` turns true, kills the tree and returns `Cancelled`;
    - when it fails, appends a line `locaDev: <reason>` to the log.
  - `spawn::kill_tree_of(child: &mut Child)`: `taskkill /PID <pid> /T /F` on Windows, then `kill` + `wait`. `StdSpawner::kill_tree` uses it.
  - `devscript::tool_spec(dirs: &DataDirs, php: &str, program: Program, args: &[String], cwd: &Path, log: &Path, extra_env: &[(&str, &str)], base_path: &OsStr) -> ProcSpec`. It has the same exe and args rules as today's private `command` and the same env as `run_env` plus `extra_env`; `name` is `"job"` and `graceful` is `None`. `command` and `run_env` take the PHP version (`&str`) instead of `&Site`. `dev_spec` and `install_spec` keep their signatures.
  - `devscript::run_env` is now `pub` and puts `tools\composer` on PATH too: the order is Node, the site's PHP, Composer, then the base PATH.
  - `setup::write_composer_bat(dirs: &DataDirs) -> std::io::Result<()>` writes `tools/composer/composer.bat` with exactly `@php "%~dp0composer.phar" %*\r\n`. src-tauri's setup calls it after the Composer part installs, and at start when `composer.phar` exists but the `.bat` doesn't.

- [ ] **Step 1: Write the failing tests:**

```rust
// spawn.rs (unix tests)
#[test]
fn run_to_end_reports_failure_and_logs_it() {
    // sh -c "echo hi; exit 3" → Err(Failed(s)) with s containing "3"; log has "hi" and a "locaDev:" line
}
#[test]
fn run_to_end_succeeds_and_appends() {
    // the log already holds "before\n"; sh -c "echo after" → Ok(()); log == "before\nafter\n"
}
#[test]
fn run_to_end_can_be_cancelled() {
    // sh -c "sleep 30"; another thread sets cancel after 200 ms → Err(Cancelled) within 2 s
}

// devscript.rs
#[test]
fn tool_spec_runs_composer_with_the_chosen_php_and_extra_env() {
    // tool_spec(&d, "8.3", Program::Composer, &["create-project".into()], cwd, log, &[("LARAVEL_INSTALLER_DEFER_HOOKS","1")], OsStr::new(""))
    // exe == d.php("8.3").join(exe_name("php")); args[0] ends with "composer.phar"; args[1] == "create-project"
    // env has PHPRC == d.php("8.3") and LARAVEL_INSTALLER_DEFER_HOOKS == "1"
}
#[test]
fn run_path_has_node_php_then_composer_first() { /* split_paths of PATH: [node, php(8.4), composer, …base] */ }

// setup.rs
#[test]
fn composer_bat_calls_the_phar_next_to_it() { /* file content == "@php \"%~dp0composer.phar\" %*\r\n" */ }
```

- [ ] **Step 2:** `cargo test -p locadev-core spawn devscript setup` → the new tests FAIL.
- [ ] **Step 3: Implement** as in Interfaces. All existing devscript tests must keep passing unchanged, apart from the PATH order test, which now expects Composer third.
- [ ] **Step 4:** Run the full pre-commit list → PASS.
- [ ] **Step 5:** Commit `run a command to the end with cancel; one place for the tools' command line`.

### Task 3: New site: the name check, the steps and their commands, the `.env` edits

**Files:**
- Create: `crates/core/src/newsite.rs` (options, check, steps, commands, file edits; Task 4 adds `run`)
- Create: `crates/core/src/envfile.rs`
- Modify: `crates/core/src/lib.rs`

**Interfaces:**
- Produces:
  - `envfile::set_keys(text: &str, values: &[(&str, String)]) -> String`:
    - each key's first line `KEY=…` is replaced with `KEY=value`, and so is a commented `# KEY=…` line (Laravel comments the DB lines out for SQLite);
    - other lines with the same key are left alone;
    - a missing key is appended at the end;
    - the file's line ending (CRLF if the text has any `\r\n`) and a final newline are kept.
  - `newsite::Kit`: `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] enum { None, React, Vue, Svelte, Livewire }`. `Kit::package(self) -> &'static str` gives `"laravel/laravel"` or `"laravel/<kit>-starter-kit"`.
  - `newsite::Tests`: same derives, `enum { Pest, Phpunit }`.
  - `newsite::NewSiteOptions { name: String, php: String, kit: Kit, tests: Tests, scout: bool }` (`Deserialize`, `Clone`, `Debug`).
  - `newsite::Target { name: String, url: String, folder: PathBuf, database: String }` (`Serialize`, `Clone`, `Debug`, `PartialEq`).
  - `newsite::check(cfg: &Config, wanted: &str) -> Result<Target, String>`:
    - the name comes from `names::unique_name`, with its messages;
    - `folder` = `cfg.settings.projects_dir.join(name)`;
    - `Err("<folder> already exists. Pick another name.")` if the folder exists;
    - `Err("<folder> has a $ in its path, which nginx cannot serve.")`;
    - `database` = the name with `-` → `_`.
  - `newsite::Step`: `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)] #[serde(rename_all = "kebab-case")] enum { Create, Tests, Scout, Database, NpmInstall, Build, Migrate, AddSite }`. `Step::label(self)` gives "Create project", "Tests", "Scout", "Database", "npm install", "Build", "Migrate" and "Add site". `Step::id(self)` gives the kebab name (used for log file names).
  - `newsite::steps(o: &NewSiteOptions) -> Vec<Step>`: Tests only for `Tests::Pest`, Scout only for `scout`.
  - `newsite::Cmd { program: Program, args: Vec<String>, cwd: PathBuf, env: Vec<(&'static str, &'static str)> }` (`Debug`, `Clone`, `PartialEq`).
  - `newsite::create_cmds(o: &NewSiteOptions, t: &Target, projects_dir: &Path) -> Vec<Cmd>`. These are the installer's commands from the section above, with `--no-interaction` on every Composer call and `--remove-vcs` added for kits. The kit create gets env `LARAVEL_INSTALLER_DEFER_HOOKS=1`. Then `composer run post-root-package-install --no-interaction` and `php artisan key:generate --ansi`, both with `cwd` = the folder.
  - `newsite::hook_cmds(composer_json: &str, folder: &Path) -> Result<Vec<Cmd>, String>`. `"@php x y"` becomes `Program::Php` with args `["x","y"]`, and `"@composer x"` becomes `Program::Composer`. Anything else → `Err("the starter kit asks to run \"<hook>\", which locaDev does not run")`. No hooks → `Ok(vec![])`.
  - `newsite::pest_cmds(folder: &Path) -> Vec<Cmd>`: the seven commands above, each with env `PEST_NO_SUPPORT=true`. `php ./vendor/bin/pest` is `Program::Php` with args `["vendor/bin/pest", "--init"]`.
  - `newsite::pint_cmd(folder: &Path) -> Cmd`: `php vendor/bin/pint tests`.
  - `newsite::scout_cmds(folder: &Path) -> Vec<Cmd>`: `composer require laravel/scout meilisearch/meilisearch-php http-interop/http-factory-guzzle --no-interaction`, then `php artisan vendor:publish --provider=Laravel\Scout\ScoutServiceProvider --no-interaction`.
  - `newsite::node_cmds(step: Step, folder: &Path) -> Vec<Cmd>`: `NpmInstall` gives `npm install`, `Build` gives `npm run build`, and `Migrate` gives `php artisan migrate --force --no-interaction`.
  - `newsite::env_values(t: &Target, scout: bool) -> Vec<(&'static str, String)>`: exactly the Global Constraints list, in that order.
  - `newsite::kit_test_edits(folder: &Path) -> std::io::Result<()>`: the three Pest-with-kit edits above. A missing file is skipped, not an error.
  - `newsite::workflow_php(folder: &Path, php: &str) -> std::io::Result<()>`: replaces each `php-version: 'N.N'` in `.github/workflows/tests.yml` (if it exists) with `php-version: '<php>'`.

- [ ] **Step 1: Write the failing tests:**

```rust
// envfile.rs
#[test]
fn set_keys_replaces_uncomments_and_appends() {
    let text = "APP_URL=http://localhost\r\n# DB_HOST=127.0.0.1\r\nDB_CONNECTION=sqlite\r\n";
    let out = set_keys(text, &[("APP_URL", "https://shop.bas".into()), ("DB_HOST", "127.0.0.1".into()),
                               ("DB_CONNECTION", "mysql".into()), ("MAIL_PORT", "1025".into())]);
    assert_eq!(out, "APP_URL=https://shop.bas\r\nDB_HOST=127.0.0.1\r\nDB_CONNECTION=mysql\r\nMAIL_PORT=1025\r\n");
}
#[test]
fn set_keys_keeps_lf_and_leaves_other_keys() { /* "A=1\nAB=2\n" + A=3 → "A=3\nAB=2\n" */ }

// newsite.rs
#[test]
fn check_cleans_the_name_and_builds_the_target() {
    // projects_dir = tmp; check(&cfg, "My Shop!") → name "my-shop", url "https://my-shop.bas",
    // folder tmp/my-shop, database "my_shop"
}
#[test]
fn check_refuses_an_existing_folder_a_taken_name_and_a_dollar() { /* three Errs, nothing created */ }
#[test]
fn steps_show_only_what_runs() {
    // Phpunit, no scout → [Create, Database, NpmInstall, Build, Migrate, AddSite]
    // Pest + scout → all eight in the spec's order
}
#[test]
fn create_without_a_kit_is_the_installers_skeleton_command() {
    // cmds[0]: Composer, args == ["create-project","laravel/laravel",<folder>,"--remove-vcs","--prefer-dist","--no-scripts","--no-interaction"], cwd projects_dir, env empty
    // cmds[1].args == ["run","post-root-package-install","--no-interaction"]; cmds[2] Php ["artisan","key:generate","--ansi"], cwd folder
}
#[test]
fn a_kit_is_made_from_its_dev_code_with_hooks_deferred() {
    // Kit::Svelte → args start ["create-project","laravel/svelte-starter-kit",<folder>,"--stability=dev","--remove-vcs","--no-interaction"]
    // env == [("LARAVEL_INSTALLER_DEFER_HOOKS","1")]
}
#[test]
fn kit_hooks_map_php_and_composer_and_refuse_the_rest() {
    // {"extra":{"laravel":{"installer":{"post-create-project":["@php artisan install:features --ansi"]}}}}
    //   → [Cmd{Php, ["artisan","install:features","--ansi"]}]
    // ["rm -rf x"] → Err containing "rm -rf x"; no extra → Ok(vec![])
}
#[test]
fn pest_is_set_up_like_the_installer() { /* 7 cmds; [3] == Php ["vendor/bin/pest","--init"]; all env PEST_NO_SUPPORT=true */ }
#[test]
fn env_values_are_the_spec_list() {
    // without scout: the 10 keys of Global Constraints, DB_DATABASE == "my_shop", APP_URL == "https://my-shop.bas"
    // with scout: + SCOUT_DRIVER, MEILISEARCH_HOST == "http://127.0.0.1:7700", MEILISEARCH_KEY == ""
}
#[test]
fn kit_test_edits_switch_to_pest_and_refresh_database() { /* temp folder with the three files → edited as the installer does */ }
#[test]
fn workflow_php_sets_the_chosen_version() { /* "php-version: '8.2'" → "php-version: '8.4'" */ }
```

- [ ] **Step 2:** `cargo test -p locadev-core envfile newsite` → FAIL.
- [ ] **Step 3: Implement** as in Interfaces.
- [ ] **Step 4:** Run the full pre-commit list → PASS.
- [ ] **Step 5:** Commit `new site: name check, steps, the installer's commands, .env edits`.

### Task 4: New site: the step-by-step run; holding MariaDB; adding with a chosen PHP

**Files:**
- Modify: `crates/core/src/newsite.rs`: `run`
- Modify: `crates/core/src/sites.rs`: `add_new`, `hold`, `release`, the `held` field; `prepare` takes the PHP version

**Interfaces:**
- Consumes: Task 2's `RunError`, Task 3's types.
- Produces:
  - `newsite::StepState`: `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)] #[serde(rename_all = "lowercase")] enum { Pending, Running, Done, Failed, Cancelled }`.
  - `trait NewSiteEffects`:
    - `fn step(&mut self, step: Step, state: StepState);`
    - `fn run(&mut self, step: Step, cmd: &Cmd) -> Result<(), RunError>;`
    - `fn note(&mut self, step: Step, text: &str);` writes a line to that step's log.
    - `fn hold_mariadb(&mut self) -> Result<(), String>;`
    - `fn release_mariadb(&mut self);`
    - `fn ensure_database(&mut self, db: &DbNeed) -> Result<(), String>;`
    - `fn add_site(&mut self, t: &Target, php: &str) -> Result<(), String>;`
  - `newsite::run(o: &NewSiteOptions, t: &Target, projects_dir: &Path, fx: &mut impl NewSiteEffects) -> Result<(), (Step, RunError)>`. Per step: `step(Running)`, then its work, then `step(Done)`; or `step(Failed|Cancelled)` and return. The work per step:
    - **Create:** make `projects_dir`. Refuse if the folder exists now (`Failed("<folder> already exists")`). Run `create_cmds`. For a kit, also `hook_cmds` from the new `composer.json` and `workflow_php`.
    - **Tests:** `pest_cmds`. With a kit, `kit_test_edits`. Then `pint_cmd` if `vendor/bin/pint` exists.
    - **Scout:** `scout_cmds`.
    - **Database:** `envfile::set_keys` on `<folder>/.env` with `env_values`; a missing `.env` → `Failed(".env was not made by the Create step")`. Then `hold_mariadb`, then `ensure_database(&DbNeed { database, user: "root", password: "" })`.
    - **NpmInstall**, **Build** and **Migrate:** `node_cmds`.
    - **AddSite:** `add_site(t, &o.php)`.

    `release_mariadb` is called exactly once, after a successful hold, whatever happens next. An io error in a file edit is `Failed("<what>: <err>")`, also noted in the step's log.
  - `Sites::add_new(&mut self, folder: &Path, name: &str, php: &str) -> Result<Site, SiteError>`: like `add` with `wanted = Some(name)`, but the site gets `php`. `prepare` gains a `php: &str` parameter, and `add`/`add_many` pass `default_php`.
  - `Sites::hold(&mut self, s: Service) -> Result<(), String>` starts `s` unless an on site or a hold already has it running, and records the hold. `Sites::release(&mut self, s: Service)` drops the hold and stops `s` if no on site needs it. `finish_on`/`finish_off` count held services as desired, so they never start a held service twice or stop it.

- [ ] **Step 1: Write the failing tests.** `newsite.rs` uses a `FakeNewSite` that records calls and fails or cancels at a chosen command index. `sites.rs` uses the existing fake effects.

```rust
#[test]
fn a_full_run_goes_through_every_step_in_order() {
    // Pest + scout + Kit::React; the fake creates <folder>/composer.json (with one @php hook) and .env when the
    // first create command runs → states: each step Running then Done in steps() order; add_site called with o.php;
    // calls contain hold, ensure_database{database:"shop", user:"root", password:""}, release (once)
    // .env afterwards contains "DB_CONNECTION=mysql" and "SCOUT_DRIVER=meilisearch"
}
#[test]
fn a_failed_step_stops_the_run_and_lets_mariadb_go() {
    // fail the npm install command → Err((NpmInstall, Failed(_))); Build/Migrate/AddSite never Running; release called once
}
#[test]
fn cancel_marks_the_step_and_runs_nothing_after() {
    // fake returns Cancelled on the create command → step(Create, Cancelled); no hold, no release; no further run calls
}
#[test]
fn a_declined_add_fails_only_the_last_step() {
    // add_site → Err("…not given.") → Err((AddSite, Failed(msg))); every earlier step Done; release called
}
#[test]
fn a_folder_that_appeared_meanwhile_is_not_touched() {
    // folder exists before run → Err((Create, Failed(_))); no run calls
}
// sites.rs
#[test]
fn a_held_service_survives_the_last_site_turning_off() {
    // hold(MariaDb) → started once; site "a" (mysql .env) on → not started again; a off → not stopped;
    // release(MariaDb) → stopped
}
#[test]
fn add_new_uses_the_chosen_php() { /* add_new(folder, "shop", "8.3") → cfg.site("shop").php == "8.3" */ }
```

- [ ] **Step 2:** `cargo test -p locadev-core newsite sites` → the new tests FAIL.
- [ ] **Step 3: Implement** as in Interfaces.
- [ ] **Step 4:** Run the full pre-commit list → PASS.
- [ ] **Step 5:** Commit `new site: run the steps, hold MariaDB, add with the chosen PHP`.

### Task 5: The new-site job in the app, and its commands

**Files:**
- Create: `src-tauri/src/newsite.rs`
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs` (state and command registration), `src-tauri/src/update.rs` (refuse while a job runs)
- Modify: `crates/core/src/setup.rs` or `paths.rs`: `DataDirs::new_site_logs(&self) -> PathBuf` = `logs().join("new-site")`

**Interfaces:**
- Consumes: Tasks 2–4.
- Produces:
  - `newsite::Job` (in `AppState` as `new_site: Mutex<Option<Job>>`). It holds:
    - `options: NewSiteOptions` and `target: Target`;
    - `steps: Vec<StepView>`, where `StepView { id: Step, label: &'static str, state: StepState }`;
    - `running: bool`, `error: Option<String>` (the step's message) and `cancel: Arc<AtomicBool>`;
    - `added: bool`, `deleted: bool`.

    It serializes as `NewSiteView` without `cancel`.
  - `RealNewSite` implements `NewSiteEffects`:
    - `run` → `spawn::run_to_end(&devscript::tool_spec(..., log = new_site_logs()/<step id>.log, ...), &cancel)`;
    - `step` updates the job and emits `new-site-changed`;
    - `hold_mariadb`/`release_mariadb`/`ensure_database`/`add_site` each lock the sites briefly and call `Sites::hold(MariaDb)`, `Sites::release(MariaDb)`, `sites.effects.ensure_database`, `Sites::add_new`, then `tray::refresh` and emit `sites-changed`.
  - Commands (all errors are plain sentences):
    - `new_site_options() -> NewSiteChoices { php_versions: Vec<String>, default_php: String, projects_dir: String }`: the versions are the folders in `tools/php` that hold `php.exe`, sorted newest first.
    - `new_site_check(name: String) -> Result<Target, String>`: `newsite::check` under a read lock. It also refuses a name the running job uses.
    - `create_new_site(options: NewSiteOptions) -> Result<(), String>`: it refuses if a job is running, if `options.php` is not installed, or if `check` fails. Otherwise it clears the log folder, stores the job and runs `newsite::run` on a plain thread. At the end it sets `running = false` and `error`, and emits `new-site-changed`.
    - `new_site_status() -> Option<NewSiteView>`.
    - `new_site_output(step: Step, offset: u64) -> OutputChunk`: `read_from` on that step's log, 64 KB at a time.
    - `cancel_new_site()`: sets the flag.
    - `new_site_delete_folder() -> Result<(), String>`: only when the job is not running, not added and not deleted, and only `job.target.folder`. It retries once after clearing read-only flags under the folder. Afterwards it sets `deleted`. If deleting still fails: "Some files in <folder> could not be deleted. Close programs using them, then delete the folder in Explorer."
    - `new_site_add_anyway() -> Result<(), String>`: only when the job is not running and the folder exists. It runs `Sites::add_new` (another UAC prompt) and sets `added`.
    - `new_site_dismiss()`: clears a job that has finished.
  - `update::install` returns `Err("A new site is being made. Wait until it is done, then update.")` while a job runs.

- [ ] **Step 1: Write the failing tests** in `src-tauri/src/newsite.rs` (unix, like `effects.rs`):

```rust
#[test]
fn delete_folder_only_takes_the_jobs_own_folder() {
    // a Job whose target.folder = tmp/shop (with a read-only file inside) → delete removes it and sets deleted;
    // a second call → Err; a running job → Err and the folder stays
}
#[test]
fn installed_php_versions_are_newest_first() { /* tools/php/{8.3,8.4,8.10-no-php.exe} → ["8.4","8.3"] */ }
#[test]
fn the_view_has_no_cancel_flag_and_kebab_step_ids() { /* serde_json of NewSiteView: steps[0].id == "create", no "cancel" key */ }
```

- [ ] **Step 2:** `cargo test -p locadev newsite` → FAIL.
- [ ] **Step 3: Implement** as in Interfaces. Register the commands in `lib.rs`.
- [ ] **Step 4:** Run the full pre-commit list → PASS.
- [ ] **Step 5:** Commit `new-site job: steps with live output, cancel, delete folder, add anyway`.

### Task 6: New Laravel site in the window

**Files:**
- Create: `frontend/src/lib/sites/NewSiteDialog.svelte`, `frontend/src/lib/sites/newsite.ts`, `frontend/src/routes/new/+page.svelte`, `frontend/tests/unit/newsite.test.ts`
- Modify: `frontend/src/lib/api.ts` (types and wrappers for Task 5's commands), `frontend/src/routes/+page.svelte` (enable the button; show "Making <name>…" while a job runs), `frontend/src/lib/nav.ts` if `/new` must count as Sites

**Interfaces:**
- Consumes: Task 5's commands; `api.ts` gets `Kit`, `Tests`, `NewSiteOptions`, `Target`, `StepView`, `NewSiteView`, `NewSiteChoices` mirroring the Rust names (snake_case fields, kebab step ids).
- Produces: `newsite.ts`:
  - `stepWord(state: StepState): string`: "waiting", "running", "done", "failed" or "cancelled";
  - `shownStep(view: NewSiteView, picked: Step | null): Step`: the picked step, else the running one, else the failed or cancelled one, else the last done one;
  - `outcome(view: NewSiteView): 'running' | 'done' | 'failed' | 'cancelled' | 'added' | 'deleted'`.

The dialog follows spec §6.5's sketch:
- **Name**, with a live `new_site_check` 300 ms after typing stops, showing "→ https://shop.bas in C:\…\Sites\shop" or the error;
- **PHP version** (select);
- **Starter kit**: None, React, Vue, Svelte or Livewire (radios, default None);
- **Tests**: Pest or PHPUnit (default Pest);
- **Search with Meilisearch (adds Laravel Scout)**.

**Create** is disabled until the check passes. On success it goes to `/new`.

The `/new` page shows:
- **the step list:** each step with its state word and icon; clicking a step shows its output;
- **the output** of the shown step, polled every second while the job runs, using the same output block as the details page;
- **Cancel** while running;
- **when added:** "<name>.bas is ready. It is off." with **Go to Sites** and **Details** (`/site?name=…`);
- **on failure or cancel:** an Alert with the error, and **Delete folder** (asks to confirm and names the folder) plus **Add as site anyway**;
- **after deleting:** "The folder was deleted." with **Go to Sites**.

It has an empty state ("Nothing is being made" with a **New Laravel site** button back to Sites), a loading state (Skeleton) and an error state (EmptyState, tone danger, with Try again). Leaving the page dismisses a finished job.

- [ ] **Step 1: Write the failing tests** in `frontend/tests/unit/newsite.test.ts`:

```ts
it('shows the running step, else the failed one', () => { /* shownStep with a running step, then with a failed step and no running one */ });
it('a picked step wins', () => { /* shownStep(view, 'create') === 'create' */ });
it('outcome reads added and deleted before failed', () => { /* view {running:false, added:true, error:'x'} → 'added' */ });
it('step words are plain', () => { /* stepWord('pending') === 'waiting' */ });
```

- [ ] **Step 2:** `cd frontend && npm test` → FAIL.
- [ ] **Step 3: Implement** the helpers, the dialog, the page and the Sites page changes.
- [ ] **Step 4:** Run the full pre-commit list → PASS. Then check under Xvfb with the app running: the dialog's empty name, a taken name and a good name. On Linux, Create runs with no tools and fails at Create project, which shows the failed state with Delete folder.
- [ ] **Step 5:** Commit `New Laravel site dialog and progress page`.

### Task 7: Open terminal here and Open in PhpStorm

**Files:**
- Create: `crates/core/src/shortcuts.rs`
- Modify: `crates/core/src/lib.rs`, `src-tauri/src/open.rs` (shared breakaway), `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `frontend/src/lib/api.ts`, `frontend/src/lib/sites/SiteRow.svelte`, `frontend/src/routes/site/+page.svelte`, `frontend/src/routes/+page.svelte`
- Modify: `docs/superpowers/specs/2026-12-17-locadev-design.md` §6.7: the terminal sentence (see the small calls)

**Interfaces:**
- Produces:
  - `shortcuts::terminal_env(dirs: &DataDirs, php: &str, base_path: &OsStr) -> Vec<(String, String)>` = `devscript::run_env`, so the terminal and the dev processes see the same tools.
  - `shortcuts::find_phpstorm(local_app_data: &Path, program_files: &Path) -> Option<PathBuf>` looks in these places, in this order, and takes the first place that has a hit:
    1. `<local>\Programs\PhpStorm*\bin\phpstorm64.exe` (Toolbox 2);
    2. `<local>\JetBrains\Toolbox\apps\PhpStorm\ch-*\*\bin\phpstorm64.exe` (Toolbox 1);
    3. `<program_files>\JetBrains\PhpStorm*\bin\phpstorm64.exe`.

    Within a place it takes the highest version folder (compare the folder names by their number parts, so `2025.10` > `2025.9`).
  - `open::detached(cmd: &mut Command, console: bool) -> &mut Command` adds `CREATE_BREAKAWAY_FROM_JOB` on Windows, plus `CREATE_NEW_CONSOLE` when `console` is true; it does nothing on other OSes. `open::open` uses it with `false`.
  - Commands:
    - `open_terminal(name)` writes `composer.bat` if missing, then starts `cmd.exe` with no arguments, `current_dir` = the site folder, and env = `terminal_env`, through `detached(…, true)`.
    - `open_in_phpstorm(name)` starts `<phpstorm64.exe> <site folder>` through `detached(…, false)`. When PhpStorm isn't found: `Err("PhpStorm was not found. locaDev looks in the JetBrains Toolbox folders and in Program Files\\JetBrains.")`.

    Both refuse a site whose folder no longer exists: `"<folder> is not there any more"`.
  - UI:
    - SiteRow gets two icon buttons, "Open terminal here" (`SquareTerminal`) and "Open in PhpStorm" (`Code`), with aria-labels naming the site;
    - the details page head gets the same two as ghost buttons, "Terminal" and "PhpStorm";
    - failures show a toast with the message.

- [ ] **Step 1: Write the failing tests:**

```rust
// shortcuts.rs
#[test]
fn phpstorm_from_toolbox_2_wins_and_the_newest_version_is_taken() {
    // local/Programs/PhpStorm/bin/phpstorm64.exe and program_files/JetBrains/PhpStorm 2025.9/… → the Toolbox 2 one
    // only program_files with "PhpStorm 2025.9" and "PhpStorm 2025.10" → 2025.10
}
#[test]
fn phpstorm_missing_is_none() { /* empty dirs → None */ }
#[test]
fn terminal_env_puts_the_sites_php_first_with_composer() { /* PATH parts [node, php(8.3), composer, base…]; PHPRC == php(8.3) */ }
// open.rs
#[test]
fn detached_keeps_the_program_and_arguments() { /* get_program/get_args unchanged after detached() */ }
```

- [ ] **Step 2:** `cargo test shortcuts open` → FAIL.
- [ ] **Step 3: Implement** as in Interfaces; buttons and wrappers in the frontend.
- [ ] **Step 4:** Run the full pre-commit list → PASS. Under Xvfb: both buttons show on a row and on the details page; on Linux a click shows the error toast, not a crash.
- [ ] **Step 5:** Commit `open terminal here and open in PhpStorm`.

### Task 8: Finish: review, rulings, handoff

- [ ] **Step 1:** Whole-branch review of M2b (`superpowers:requesting-code-review`, Opus). Fix what it finds; each fix gets a test that failed first.
- [ ] **Step 2:** Write `docs/superpowers/plans/2026-12-17-m2b-rulings.md`, in the M2a rulings file's format: rulings, fixes from the review, deferred minors, what was checked under Xvfb.
- [ ] **Step 3:** Update `docs/superpowers/plans/2026-12-17-handoff.md` with an "M2b done, M3 next" section and the owner's checks on the PC:
  - New Laravel site with no kit + PHPUnit: the steps run, the UAC prompt appears, the site is off; turning it on works with MariaDB, the queue and Vite; the details show no "could not be used" note.
  - The React kit + Pest + Scout: `install:features` runs, `php artisan test` passes in the terminal, and turning on starts Meilisearch.
  - Cancel during Create project leaves no php.exe or git.exe running; Delete folder removes the folder.
  - Open terminal here: `where php` shows the app's PHP for that site's version, and `composer -V` and `node -v` work; the console window survives quitting locaDev.
  - Open in PhpStorm opens the project; PhpStorm survives quitting locaDev.
- [ ] **Step 4:** `superpowers:verification-before-completion`: the full pre-commit list passes; push the branch.
