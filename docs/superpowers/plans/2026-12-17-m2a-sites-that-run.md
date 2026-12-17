# M2a — Sites that run: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Switching a Laravel site on gives a fully working dev site. It starts the services its `.env` asks for (MariaDB, Meilisearch), with Mailpit always running. It runs what `composer dev` runs except `artisan serve`, serves Vite over HTTPS on `https://<name>.bas`, and has a details page with live output and an Install button.

**Architecture:** OS-neutral logic goes in `crates/core` and is tested on Linux:
- reading `.env`;
- service needs and their process specs;
- the SQL that makes a site's database;
- parsing `composer.json`'s dev script into separate processes;
- what a project is missing;
- reading a growing log from an offset;
- the on/off orchestration, with new `Effects` calls and rollback.

`src-tauri` implements the new `Effects` calls on the existing `Supervisor<StdSpawner>`, so every process stays in the Job Object. It adds the downloads for the new tools and the commands the window calls. The frontend gets service chips on the Sites list, a site details page (`/site?name=…`) that polls output once a second while it is open, and a Mail page.

**Tech Stack:** As M1b. No new Rust crates. MariaDB is driven through its own `mariadb.exe` client, which reads the SQL on stdin; `sqlx` waits for M4.

**Spec:** `docs/superpowers/specs/2026-12-17-locadev-design.md`. M2a is §10 item 2, first bullet; the details are in §5.1, §5.2, §6.1, §6.3, §6.4 (including "Existing projects and the database" and "Mail"), §6.7 (downloads only), §7 and §13a. Read the M1b rulings (`2026-12-17-m1b-rulings.md`) too; they still hold.

## Global Constraints

- Everything listens on `127.0.0.1`: MariaDB `127.0.0.1:3306`, Meilisearch `127.0.0.1:7700`, Mailpit SMTP `127.0.0.1:1025` and inbox `127.0.0.1:8025`.
- Never build shell command strings: `std::process::Command` with argument lists. `npm`/`npx` run as `node.exe <node>\node_modules\npm\bin\npm-cli.js|npx-cli.js …`, not via `npm.cmd` *(my call: no cmd.exe in between, clean process tree)*.
- Every child process goes through the existing `Supervisor`/`StdSpawner`, or for one-shot runs a `Command` made with `spawn::quiet`. Both stay inside the app's Job Object. Nothing outlives the app.
- **Existing projects are read, never written.** No change to `.env`, `vite.config.*` or any project file. Vite gets `APP_URL`, `VITE_DEV_SERVER_KEY` and `VITE_DEV_SERVER_CERT` through **its own process environment only** (spec §6.3.4, confirmed against laravel-vite-plugin 3.2.1).
- The database step never drops or alters existing data or users. It only uses `CREATE … IF NOT EXISTS` and `GRANT`.
- Turning on/off never touches the hosts file and never shows a UAC prompt.
- Services: MariaDB runs while an on site has `DB_CONNECTION` = `mysql`/`mariadb` with a local `DB_HOST`. Meilisearch runs while an on site has `SCOUT_DRIVER=meilisearch`. Mailpit runs while the app runs. Each stops when no on site needs it (spec §6.4).
- `artisan serve` is never run. `artisan pail` is not run; the app's Logs tab shows `storage/logs/laravel.log` instead (spec §6.3.3).
- No auto-restart. A process that exits shows as crashed with its last lines (spec §6.1).
- Before every commit:
  - `cargo fmt --all`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test`
  - `cargo check -p locadev --target x86_64-pc-windows-msvc`
  - `cd frontend && npm run check && npm run build && npm test`

  Linux sessions first run `apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev` and use npm 11 (`npx -y npm@11 install`).
- UI: family-ui components and tokens only. Every new screen has empty, loading and error states. Plain-language messages.

## Review Focus

1. **Projects whose dev script isn't Laravel's default.** Examples: no `scripts.dev` (Laravel 10 and older), a string instead of an array, extra commands such as `php artisan horizon` or `npm run dev:ssr`, or programs locaDev doesn't have (`bun`, `yarn`). Expected: the defaults are used, or the known commands run; each command not run is named in the details with its reason. Tests in Task 3.
2. **`.env` missing or unusual.** Examples: only `.env.example` in a fresh clone, `export KEY=…`, quoted values, inline `# comments`, CRLF, a BOM, `DB_HOST=mysql` (Sail). Expected: no crash; the right services, or none; the details say ".env is missing" or that `DB_HOST` isn't this PC. Tests in Task 2.
3. **Port 3306/7700 already taken** (an installed MySQL service, another Herd/Laragon). Expected: the site does not turn on, the message names the port, and pools and vhost are rolled back. Tests in Task 4 (`busy_ports_name_the_likely_program`) and Task 5 (`a_service_that_fails_rolls_back`).
4. **A dev process dies at once** (Vite with no `node_modules`, the queue with no `vendor`). Expected: the site stays on and served; that process shows "crashed" with its last lines; Install is offered; turning off is still clean. Tests in Task 4 (`inspect` missing parts) and Task 5 (dev start errors don't fail turning on).
5. **Two sites on, one turned off.** Expected: MariaDB, Meilisearch and the shared PHP pool stay up for the other; only the turned-off site's dev processes stop. Tests in Task 5.

---

### Task 1: Downloads for Composer, Node, MariaDB, Meilisearch and Mailpit

**Files:**
- Modify: `crates/core/src/tools.rs`: five more entries in `pinned_tools()`.
- Modify: `crates/core/src/setup.rs`: `Part::{Composer, Node, MariaDb, Meilisearch, Mailpit}` and their checks in `missing_parts`.
- Modify: `crates/core/src/paths.rs`: `DataDirs::tool(&self, id: &str) -> PathBuf` (= `tools().join(id)`) and `DataDirs::site_logs(&self, site: &str) -> PathBuf` (= `logs().join("sites").join(site)`).
- Modify: `src-tauri/src/setup.rs`: downloads for the new parts, using the existing `pinned(id)` + `install_tool` path.
- Modify: `frontend/src/routes/setup/+page.svelte`: when setup is needed and nginx's own parts are already installed, the heading says "locaDev needs a few more tools" instead of the first-run text *(my call: after this update, setup shows again once for the new tools)*.

**Interfaces:**
- Produces:
  - `pinned_tools()` ids `"composer"`, `"node"`, `"mariadb"`, `"meilisearch"`, `"mailpit"`.
  - File layout inside `DataDirs::tool(id)`:
    - `composer/composer.phar` (`ToolKind::Exe { file_name: "composer.phar" }`)
    - `node/node.exe` plus `node/node_modules/npm/bin/{npm,npx}-cli.js` (zip, `strip_top_dir: true`)
    - `mariadb/bin/{mariadbd,mariadb,mariadb-admin,mariadb-install-db}.exe` (zip, `strip_top_dir: true`)
    - `meilisearch/meilisearch.exe` (`Exe`)
    - `mailpit/mailpit.exe` (zip, `strip_top_dir: false`)
  - `DataDirs::tool`, `DataDirs::site_logs`.

Versions: the newest stable release on the day of building, and Node's current LTS. Composer comes from its GitHub release asset `composer.phar`. Meilisearch is `meilisearch-windows-amd64.exe`, Mailpit is `mailpit-windows-amd64.zip`, Node is `node-v<ver>-win-x64.zip` from nodejs.org, and MariaDB is the `winx64.zip` from archive.mariadb.org. Every entry gets its `sha256`, from the publisher's checksum file where one exists, otherwise from hashing the download here. If a host is blocked in the session (as nginx.org was in M1b), leave that one `sha256: None`, write it in the rulings and ask the owner to allow the host. Same rule as the nginx ruling.

- [ ] **Step 1: Write the failing tests** in `tools.rs` and `setup.rs`:

```rust
#[test]
fn pinned_tools_cover_m2a() {
    let t = pinned_tools();
    for id in ["nginx", "mkcert", "composer", "node", "mariadb", "meilisearch", "mailpit"] {
        let s = t.iter().find(|t| t.id == id).unwrap_or_else(|| panic!("{id}"));
        assert!(s.url.starts_with("https://"), "{id}");
    }
    let node = t.iter().find(|t| t.id == "node").unwrap();
    assert!(node.url.contains("win-x64.zip"));
    assert_eq!(node.kind, ToolKind::Zip { strip_top_dir: true });
    assert_eq!(t.iter().find(|t| t.id == "composer").unwrap().kind,
               ToolKind::Exe { file_name: "composer.phar" });
}

#[test]
fn missing_parts_lists_the_m2a_tools() {
    // A data folder with only M1's tools → the five new parts, in this order.
    // assert_eq!(missing, vec![Part::Composer, Part::Node, Part::MariaDb, Part::Meilisearch, Part::Mailpit]);
}
```

The second test builds a temp `DataDirs` with nginx, mkcert, php-cgi, nginx.conf and the CA marker present, so the M1 parts are not listed.

- [ ] **Step 2:** `cargo test -p locadev-core tools setup` → both FAIL.
- [ ] **Step 3: Implement.**
  - Add the five specs.
  - Add the five `Part`s. `missing_parts` checks for `composer.phar`, `node.exe`, `bin/mariadbd.exe`, `meilisearch.exe` and `mailpit.exe`, using `exe_name`; the `.phar` is a plain file name.
  - Map each part to `pinned(id)` in `src-tauri/src/setup.rs::run`, with step names "Composer", "Node", "MariaDB", "Meilisearch" and "Mailpit".
  - Change the setup page text.
- [ ] **Step 4:** Run the full pre-commit list from Global Constraints → PASS.
- [ ] **Step 5:** Commit `downloads for composer, node, mariadb, meilisearch and mailpit`.

### Task 2: Reading `.env` and which services a site needs

**Files:**
- Create: `crates/core/src/env.rs`, `crates/core/src/services.rs` (needs part only; process specs come in Task 4).
- Modify: `crates/core/src/lib.rs`.

**Interfaces:**
- Produces:
  - `env::parse_env(text: &str) -> BTreeMap<String, String>`
  - `env::read_env(project: &Path) -> Option<BTreeMap<String, String>>`. Returns `None` when `.env` is not there.
  - `services::Service`: `#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)] #[serde(rename_all = "lowercase")] enum { MariaDb, Meilisearch, Mailpit }`. Also `Service::label(self) -> &'static str`, giving "MariaDB", "Meilisearch" and "Mailpit".
  - `services::Needs { pub services: BTreeSet<Service>, pub db: Option<DbNeed>, pub notes: Vec<String> }`
  - `services::DbNeed { pub database: String, pub user: String, pub password: String }`
  - `services::needs(env: &BTreeMap<String, String>) -> Needs`

Rules:
- **MariaDB** is needed when `DB_CONNECTION` (any case) is `mysql` or `mariadb`, `DB_HOST` is missing, `127.0.0.1` or `localhost`, and `DB_PORT` is missing or `3306`. The database defaults are `laravel`, user `root` and an empty password, which are Laravel's own.
- A non-local host gives no MariaDB and the note `DB_HOST is "<host>", not this PC: locaDev does not start MariaDB for it`. The same goes for another port.
- **Meilisearch** is needed when `SCOUT_DRIVER` is `meilisearch`.
- `Mailpit` is never in `needs`.

- [ ] **Step 1: Write the failing tests**:
  - `env.rs`:
    - `parses_laravel_env_lines`: comments, blank lines, `KEY=value`, `KEY="a b # c"` → `a b # c`, `KEY='x'` → `x`, `KEY=value # note` → `value`, `export KEY=v` → `KEY=v`, `KEY=` → empty string.
    - `crlf_and_bom_are_ignored`: `"\u{feff}APP_NAME=Shop\r\nDB_CONNECTION=mysql\r\n"` → the two keys with values `Shop` and `mysql`.
    - `missing_env_is_none`: a dir with only `.env.example` → `None`.
  - `services.rs`:
    - `mysql_and_mariadb_need_mariadb`: `DB_CONNECTION=MySQL` → `services == {MariaDb}` and `db == Some(DbNeed{database:"laravel",user:"root",password:""})`. `mariadb` with `DB_DATABASE=shop`, `DB_USERNAME=sail`, `DB_PASSWORD=password` → those three values.
    - `sqlite_needs_nothing`: `DB_CONNECTION=sqlite` → empty services, `db` None, no notes.
    - `sail_host_is_not_this_pc`: `DB_CONNECTION=mysql`, `DB_HOST=mysql` → no MariaDB; `notes[0]` contains `DB_HOST is "mysql"`.
    - `scout_meilisearch_needs_meilisearch`: `SCOUT_DRIVER=meilisearch` → `{Meilisearch}`.
- [ ] **Step 2:** `cargo test -p locadev-core env services` → FAIL.
- [ ] **Step 3: Implement** both files. `parse_env` is line-based: strip the BOM, then `export `. Split at the first `=` and trim the key. A value in quotes ends at its closing quote, and `\n` inside double quotes is kept as-is. An unquoted value ends at ` #`.
- [ ] **Step 4:** Run the tests → PASS. Then the full pre-commit list.
- [ ] **Step 5:** Commit `read .env and the services a site needs`.

### Task 3: `composer dev` → separate processes

**Files:**
- Create: `crates/core/src/devscript.rs`.

**Interfaces:**
- Produces:
  - `Program`: `#[derive(Debug, Clone, Copy, PartialEq, Eq)] enum { Php, Npm, Npx, Node, Composer }`
  - `DevProc { pub name: String, pub program: Program, pub args: Vec<String> }`
  - `DevPlan { pub procs: Vec<DevProc>, pub skipped: Vec<String>, pub fallback: bool }`
  - `split_args(s: &str) -> Vec<String>`
  - `dev_plan(composer_json: Option<&str>, has_artisan: bool, has_npm_dev: bool) -> DevPlan`

Rules:
- `scripts.dev` may be a string or an array of strings. Use the first entry whose first word is `concurrently`, or `npx` followed by `concurrently`.
- In that entry:
  - Words that don't start with `-` are the commands.
  - `-c`/`--prefix-colors` and `-n`/`--names` take the next word as their value, unless written `--names=a,b`.
  - `--names`/`-n` gives the process names in order.
  - Without names, the name comes from the command: `queue` for `artisan queue:*`, `vite` for `npm run dev`, otherwise the program's word. Duplicates get `-2`, `-3`.
- Drop any command containing `artisan serve`, with skipped text `php artisan serve: locaDev serves the site itself`.
- Drop `artisan pail`, with skipped text `php artisan pail: shown in the Logs tab instead`.
- A first word other than `php`, `npm`, `npx`, `node` or `composer` is skipped with `<command>: locaDev can't run <word> yet`.
- **Fallback.** No `composer.json`, no `scripts.dev`, no `concurrently` entry, or nothing left after dropping all give `fallback: true`, with:
  - `queue` = `php artisan queue:listen --tries=1`, if `has_artisan`;
  - `vite` = `npm run dev`, if `has_npm_dev`.
- A `vite`-named or `npm run dev` process when `has_npm_dev` is false is skipped with `npm run dev: package.json has no dev script`.

- [ ] **Step 1: Write the failing tests**. Use this fixture, copied from current Laravel:

```rust
const LARAVEL: &str = r##"{"scripts":{"dev":["Composer\\Config::disableProcessTimeout",
 "npx concurrently -c \"#93c5fd,#c4b5fd,#fb7185,#fdba74\" \"php artisan serve\" \"php artisan queue:listen --tries=1 --timeout=0\" \"php artisan pail --timeout=0\" \"npm run dev\" --names=server,queue,logs,vite --kill-others"]}}"##;
```

  - `laravel_default_runs_queue_and_vite`: the procs are exactly `queue` (`Php`, `["artisan","queue:listen","--tries=1","--timeout=0"]`) and `vite` (`Npm`, `["run","dev"]`). `skipped` has 2 entries, one containing `artisan serve` and one containing `Logs tab`. `fallback` is false.
  - `no_dev_script_uses_defaults`: `{"scripts":{}}` → `fallback`, with queue and vite. `None` → the same. With `has_npm_dev=false` → only queue.
  - `string_script_and_unknown_programs`: `"dev": "concurrently \"php artisan horizon\" \"bun run dev\""` → one proc, `php` (args `["artisan","horizon"]`); `skipped` contains `can't run bun`.
  - `names_without_names_flag`: `"npx concurrently \"php artisan queue:listen\" \"npm run dev\""` → names `queue` and `vite`.
  - `split_args_handles_quotes`: `r#"a "b c" 'd e' f\"g"#` → `["a","b c","d e","f\"g"]`.
- [ ] **Step 2:** `cargo test -p locadev-core devscript` → FAIL.
- [ ] **Step 3: Implement** `devscript.rs`.
- [ ] **Step 4:** PASS, then the full pre-commit list.
- [ ] **Step 5:** Commit `turn composer dev into separate processes`.

### Task 4: Process specs, database SQL and what a project is missing

**Files:**
- Modify: `crates/core/src/services.rs`: process specs and SQL.
- Modify: `crates/core/src/devscript.rs`: `dev_spec` and `install_spec`.
- Create: `crates/core/src/project.rs`: `inspect`.
- Create: `crates/core/src/logtail.rs`.

**Interfaces:**
- Consumes: `DataDirs::tool`, `DataDirs::site_logs` (Task 1); `Needs`, `read_env`, `needs` (Task 2); `dev_plan`, `DevProc` (Task 3); `supervisor::{ProcSpec, ProcSpecStop}`; `config::Site`.
- Produces:
  - `services::ports(s: Service) -> &'static [u16]`: `[3306]`, `[7700]`, `[1025, 8025]`.
  - `services::proc_name(s: Service) -> &'static str`: `"mariadb"`, `"meilisearch"`, `"mailpit"`.
  - `services::busy_message(s: Service, port: u16) -> String`: `port 3306 is already used by another program (an installed MySQL service?). Stop it, then try again.` For 7700 it says `(another Meilisearch?)`; for 1025/8025 `(another Mailpit or mail catcher?)`.
  - `services::spec(dirs: &DataDirs, s: Service) -> ProcSpec`
  - `services::mariadb_install(dirs: &DataDirs) -> (PathBuf, Vec<String>)`
  - `services::mariadb_data_ready(dirs: &DataDirs) -> bool`
  - `services::ensure_db_sql(n: &DbNeed) -> Result<String, String>`
  - `devscript::dev_proc_name(site: &str, proc: &str) -> String`, which gives `site:<site>:<proc>`
  - `devscript::dev_spec(dirs: &DataDirs, site: &Site, cert: &Path, key: &Path, p: &DevProc, base_path: &OsStr) -> ProcSpec`
  - `devscript::Install`: `#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)] #[serde(rename_all = "lowercase")] enum { Composer, Npm }`
  - `devscript::install_spec(dirs: &DataDirs, site: &Site, which: Install, base_path: &OsStr) -> ProcSpec`
  - `project::SiteInfo { pub env_found: bool, pub needs: Needs, pub dev: DevPlan, pub missing_vendor: bool, pub missing_node_modules: bool }`
  - `project::inspect(path: &Path) -> SiteInfo`
  - `logtail::read_from(path: &Path, offset: u64, max_bytes: u64) -> (String, u64)`

Values:
- **MariaDB spec.** `exe` = `tool("mariadb")/bin/mariadbd(.exe)`. `args`:
  - `--datadir=<data>/mariadb`
  - `--bind-address=127.0.0.1`
  - `--port=3306`
  - `--console`

  `graceful` = `mariadb-admin -u root --host=127.0.0.1 --port=3306 shutdown`. Log `logs/mariadb.log`.
- **MariaDB first run.** `mariadb_install` = `mariadb-install-db(.exe)` with `--datadir=<data>/mariadb`. That makes `root` with no password. `mariadb_data_ready` is true when `<data>/mariadb/mysql` exists.
- **Meilisearch.** `--db-path <data>/meilisearch --http-addr 127.0.0.1:7700 --env development --no-analytics`; no master key. Log `logs/meilisearch.log`.
- **Mailpit.** `--smtp 127.0.0.1:1025 --listen 127.0.0.1:8025 --database <data>/mailpit/mailpit.db`. Log `logs/mailpit.log`.
- **`ensure_db_sql`.** Identifiers are quoted with backticks, with any backtick doubled. Strings use single quotes, with `\` and `'` escaped by a backslash. An empty database name is an error. The SQL:
  - `CREATE DATABASE IF NOT EXISTS \`db\` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;`
  - If the user is not `root`, for each of `localhost` and `127.0.0.1`: `CREATE USER IF NOT EXISTS 'u'@'host' IDENTIFIED BY 'p';` and `GRANT ALL PRIVILEGES ON \`db\`.* TO 'u'@'host';`
  - It never runs `ALTER USER`, `DROP` or `SET PASSWORD`.
- **`dev_spec`:**
  - `name` = `dev_proc_name(site.name, p.name)`, `cwd` = `site.path`, `log` = `site_logs(site)/<proc>.log`, `graceful` None.
  - Program:
    - `Php`: `dirs.php(&site.php)/php(.exe)` with `p.args`.
    - `Npm`: `tool("node")/node(.exe)` with `[<node>/node_modules/npm/bin/npm-cli.js, ...p.args]`.
    - `Npx`: the same with `npx-cli.js`.
    - `Node`: `node(.exe)` with `p.args`.
    - `Composer`: `php(.exe)` with `[<composer>/composer.phar, ...p.args]`.
  - `env`:
    - `APP_URL=https://<name>.bas`
    - `VITE_DEV_SERVER_KEY=<key>`
    - `VITE_DEV_SERVER_CERT=<cert>`
    - `PATH=<node dir>;<php dir>;<base_path>`, joined with `std::env::join_paths`.
- **`install_spec`.** `Composer` = php `composer.phar install --no-interaction`. `Npm` = node `npm-cli.js install`. Name `site:<site>:install`, log `site_logs/install.log`. The PATH is the same as in `dev_spec`.
- **`inspect`:**
  - reads `.env` (`env_found`), then `needs` (empty `Needs` if there is no `.env`);
  - reads `composer.json`, plus `has_artisan` and `has_npm_dev` (`package.json` → `scripts.dev`), then `dev_plan`;
  - `missing_vendor` = `composer.json` exists and `vendor/` doesn't;
  - `missing_node_modules` = `package.json` exists and `node_modules/` doesn't.
- **`read_from`:**
  - Returns whole lines only, from `offset` up to the last `\n`, with lossy UTF-8.
  - The new offset is just after that `\n`.
  - A file shorter than `offset` (restarted) reads from 0.
  - At offset 0, a file longer than `max_bytes` starts at the first line beginning within the last `max_bytes`.
  - A missing file gives `("", 0)`.

- [ ] **Step 1: Write the failing tests:**
  - `mariadb_spec_listens_on_localhost_only`: the args contain `--bind-address=127.0.0.1` and `--port=3306`; the graceful args end with `shutdown`.
  - `busy_ports_name_the_likely_program`: `busy_message(MariaDb, 3306)` contains `3306` and `MySQL`; `busy_message(Meilisearch, 7700)` contains `Meilisearch`.
  - `every_service_binds_127`: for every `Service`, `spec(..).args.join(" ")` contains `127.0.0.1` and no `0.0.0.0`.
  - `ensure_db_sql_quotes_everything`: `DbNeed{database:"we`ird", user:"o'brien", password:"p\\'x"}` → contains `` `we``ird` ``, `'o\'brien'@'localhost'` and `'p\\\'x'`, with no `DROP` and no `ALTER`. Root → exactly one statement, `CREATE DATABASE`. An empty database → `Err`.
  - `dev_spec_runs_npm_through_node_with_vite_env`: an `Npm` proc → `exe` ends with `node/node(.exe)`, `args[0]` ends with `npm-cli.js`, and `env` contains `APP_URL=https://shop.bas` and both `VITE_DEV_SERVER_*` paths; `name == "site:shop:vite"`.
  - `install_spec_composer_uses_own_php`: `exe` is the site's PHP version's `php`, and `args == [<phar>, "install", "--no-interaction"]`.
  - `inspect_reports_missing_parts`: a temp project with `composer.json`, `package.json` (scripts.dev), `artisan` and `.env` `DB_CONNECTION=mysql`, but no `vendor` or `node_modules` → `missing_vendor && missing_node_modules`, `needs.services == {MariaDb}`, `dev.procs.len() == 2`.
  - `read_from_returns_whole_lines_and_follows`: write `"a\nb\nc"` → `("a\nb\n", 4)`; append `"\nd\n"` → `("c\nd\n", 8)`; truncate to `"x\n"` → `("x\n", 2)`.
  - `read_from_starts_near_the_end_of_big_files`.
- [ ] **Step 2:** `cargo test -p locadev-core` → the new tests FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** PASS, then the full pre-commit list.
- [ ] **Step 5:** Commit `process specs for services and dev processes, database SQL, project check, log reading`.

### Task 5: Turning a site on and off with services and dev processes

**Files:**
- Modify: `crates/core/src/sites.rs`: `Effects`, `Sites`, `set_on`, and the tests' `Fake`.
- Modify: `crates/core/src/plan.rs`: services in `Desired`.
- Modify: `src-tauri/src/effects.rs`: add `todo!()`-free stubs that return `Err("not yet")`, so the workspace builds. Task 6 fills them.

**Interfaces:**
- Consumes: `Service`, `Needs`, `DbNeed` (Task 2); `DevProc`, `SiteInfo`, `inspect` (Tasks 3–4).
- Produces:
  - New `Effects` methods:
    - `fn start_service(&mut self, s: Service) -> Result<(), String>`
    - `fn stop_service(&mut self, s: Service) -> Result<(), String>`
    - `fn ensure_database(&mut self, n: &DbNeed) -> Result<(), String>`
    - `fn start_dev(&mut self, site: &Site, cert: &Path, key: &Path, procs: &[DevProc]) -> Vec<String>` (`Sites` passes `self.cert_files(&site.name)`), which returns one message per process that could not start and never fails the turn-on
    - `fn stop_dev(&mut self, site: &str)`
  - `Sites.needs: BTreeMap<String, BTreeSet<Service>>`: what each on site uses.
  - `plan::Desired.services: BTreeSet<Service>`.
  - `plan::desired(cfg: &Config, on: &BTreeSet<String>, needs: &BTreeMap<String, BTreeSet<Service>>) -> Desired`.
  - `plan::service_changes(before: &Desired, after: &Desired) -> (Vec<Service>, Vec<Service>)`, in `Service` order: MariaDb, Meilisearch.
  - `Sites::dev_errors: BTreeMap<String, Vec<String>>`, the last start messages per site, for the details page.

**Order when turning on:**
1. Run `inspect(site.path)`.
2. Write the on vhost, then run `nginx -t`.
3. Start the new pools.
4. Start the new services.
5. If `needs.db` is set, call `ensure_database`.
6. Reload nginx.
7. Record `on` and `needs`.
8. Call `start_dev(site, cert, key, dev.procs)` and store what it returns in `dev_errors`.

Any failure in steps 2–6 stops what this call started (services, then pools) and restores the vhost. The message names the service, for example `MariaDB did not start: <e>`.

**Order when turning off:**
1. Write the off vhost, then `nginx -t`, then reload.
2. Call `stop_dev`.
3. Remove the site from `on` and `needs`.
4. Stop the pools and services no on site needs any more.

- [ ] **Step 1: Write the failing tests** in `sites.rs`. Extend `Fake` to log `start mariadb`, `ensure db shop`, `dev shop queue,vite`, `stop dev shop` and so on, and to fail a named service. Use a project fixture helper that writes `.env`, `composer.json` (the `LARAVEL` fixture) and `package.json`.
  - `turning_on_starts_services_then_reloads_then_dev`: calls after `nginx -t` are exactly `start 8.4`, `start mariadb`, `ensure db shop`, `reload`, `dev shop queue,vite`.
  - `a_service_that_fails_rolls_back`: the Fake fails `mariadb` → `Err` containing `MariaDB`; the calls include `stop 8.4`; the vhost file equals the off render; `on` is empty.
  - `dev_failures_do_not_stop_the_site`: `start_dev` returns `["vite: cannot start"]` → `Ok`, the site is on, and `dev_errors["shop"]` equals that list.
  - `a_shared_service_stays_for_the_other_site`: shop and blog both use mysql; turn both on, then shop off → `stop dev shop` and no `stop mariadb`; blog off → `stop mariadb`.
  - `a_site_without_env_starts_no_services`: no `.env` → no `start mariadb`, no `ensure db`.
  - Update the existing tests to the new `plan::desired` signature, plus `desired_services_only_for_on_sites` in `plan.rs`.
- [ ] **Step 2:** `cargo test -p locadev-core sites plan` → FAIL.
- [ ] **Step 3: Implement.** Add the stubs in `src-tauri/src/effects.rs`.
- [ ] **Step 4:** PASS, then the full pre-commit list.
- [ ] **Step 5:** Commit `turning a site on starts its services and dev processes`.

### Task 6: The real services and dev processes (Windows side)

**Files:**
- Modify: `src-tauri/src/effects.rs`: implement the five `Effects` methods; add `start_mailpit`.
- Modify: `src-tauri/src/setup.rs`: `start_services` also starts Mailpit.
- Modify: `src-tauri/src/lib.rs`: on `RunEvent::Exit`, keep calling `effects.stop_all()`. It already stops everything in reverse start order, so dev processes stop first and MariaDB stops through `mariadb-admin shutdown`.

**Interfaces:**
- Consumes: Task 4 `services::{spec, ports, mariadb_install, mariadb_data_ready, ensure_db_sql}`, `devscript::{dev_spec, dev_proc_name}`; `locadev_core::ports::check_ports`; the existing `run_capture` and `last_lines`. `start_dev` gets the cert and key paths from `Sites` (Task 5).
- Produces:
  - `RealEffects::start_mailpit(&mut self) -> Result<(), String>`
  - `effects::wait_for_port(port: u16, pid_alive: impl Fn() -> bool, timeout: Duration) -> Result<(), String>`

**Behaviour:**
- **`start_service(s)`:**
  - If its `proc_name` is already running, return `Ok`.
  - `check_ports(ports(s))`; the first busy port returns `Err(busy_message(s, port))`, before anything starts.
  - For MariaDB, when `!mariadb_data_ready`, run `mariadb_install` through `run_capture`. On failure, remove `<data>/mariadb` so the next try starts clean, and return its output.
  - Start the spec, then `wait_for_port` (20 s for MariaDB, 10 s for Meilisearch). If the process dies or the time runs out, stop it and return `"<label> stopped right after it started: <last 5 log lines>"`.
- **`ensure_database(n)`:** run `mariadb(.exe) -u root --host=127.0.0.1 --port=3306` with the SQL on stdin (`Command` with `Stdio::piped()` and `quiet`). A non-zero exit returns stderr.
- **`start_dev`:**
  - Truncate each process's log, then `sup.start(dev_spec(..))` with `base_path` = the app's own `PATH`.
  - Collect `"<proc>: <error>"` for failures.
  - Before starting, `stop_dev(site)` clears any leftovers.
- **`stop_dev(site)`:** stop every supervisor entry whose name starts with `site:<site>:`.
- **`start_mailpit`:** port check (both ports), start, then `wait_for_port(8025, …, 5 s)`. In `setup::start_services`, a Mailpit failure is **not** an error. It is added as a warning (`crate::warn`): `Mail catching is off: <e>`.

- [ ] **Step 1: Write the failing tests** in `effects.rs`, in `#[cfg(all(test, unix))]` like the existing ones, with fake `/bin/sh` tools:
  - `wait_for_port_sees_a_listener`: bind a `TcpListener` on `127.0.0.1:0` → `Ok`.
  - `wait_for_port_fails_when_the_process_dies`: `pid_alive = || false` → `Err` within 100 ms.
  - `a_failed_mariadb_init_leaves_no_data_folder`: a fake `mariadb-install-db` that creates `<data>/mariadb/x` and exits 1 → `Err`, and `<data>/mariadb` does not exist.
  - `stop_dev_stops_only_that_sites_processes`: start `site:shop:queue`, `site:shop:vite` and `site:blog:queue` as `sleep 30` → after `stop_dev("shop")` only `site:blog:queue` is running.
- [ ] **Step 2:** `cargo test -p locadev effects` → FAIL.
- [ ] **Step 3: Implement.** Then `cargo check -p locadev --target x86_64-pc-windows-msvc`.
- [ ] **Step 4:** PASS, then the full pre-commit list.
- [ ] **Step 5:** Commit `run MariaDB, Meilisearch, Mailpit and dev processes`.

### Task 7: Commands for the window

**Files:**
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs` (register the commands and `InstallState` in `AppState`).
- Create: `src-tauri/src/install.rs`, which runs `install_spec` once.

**Interfaces:**
- Consumes: `project::inspect`, `logtail::read_from`, `devscript::{install_spec, Install, dev_proc_name}`, `Sites.needs`, `Sites.dev_errors`, `Supervisor::status`.
- Produces (Tauri commands; serde field names as written):
  - `list_sites`: `SiteView` gains `services: Vec<String>`, the labels from `inspect(..).needs.services`.
  - `site_details(name: String) -> Result<SiteDetails, String>`:

```rust
#[derive(Serialize)]
pub struct SiteDetails {
    pub name: String, pub url: String, pub path: String, pub php: String, pub on: bool,
    pub env_found: bool,
    pub services: Vec<ServiceView>,          // { label, running }
    pub procs: Vec<ProcView>,                // { name, state: "running"|"crashed"|"stopped", last_lines }
    pub skipped: Vec<String>,                // DevPlan.skipped + Needs.notes
    pub start_errors: Vec<String>,           // Sites.dev_errors
    pub missing_vendor: bool, pub missing_node_modules: bool,
    pub install: Option<InstallView>,        // { which, running, ok: Option<bool> }
}
```

  - `site_output(name: String, tab: String, offset: u64) -> Result<OutputChunk, String>`, where `OutputChunk { text: String, offset: u64 }`.
    - `tab` is a process name, `"logs"` (that is `<site>/storage/logs/laravel.log`) or `"install"`.
    - It reads with `read_from(.., 64 * 1024)`.
    - A process name not in the site's plan is an `Err`. That way `tab` never becomes a free path.
  - `install_deps(name: String, which: Install) -> Result<(), String>`:
    - It runs on its own thread: `Command` from `install_spec`, through `quiet`, with stdout and stderr to the log.
    - It records `InstallView` and emits `site-install-done` with `{name, which, ok}`.
    - A second install for the same site while one runs is refused: `an install is already running for <name>`.

- [ ] **Step 1: Write the failing tests** (plain functions, no Tauri runtime):
  - `output_tab_must_be_a_known_process`: `tab_path(&dirs, &site, &plan, "../../etc")` → `Err`; `"vite"` → `site_logs/vite.log`; `"logs"` → `<site>/storage/logs/laravel.log`.
  - `proc_view_states_map_to_words`.

  Put `tab_path` and `proc_views` in `commands.rs` as plain functions, so they can be tested.
- [ ] **Step 2:** `cargo test -p locadev commands` → FAIL.
- [ ] **Step 3: Implement.** `site_details` and `list_sites` go through the existing `read_sites`, so the lock is held off the main thread.
- [ ] **Step 4:** PASS, then the full pre-commit list.
- [ ] **Step 5:** Commit `commands for site details, live output and installs`.

### Task 8: Sites list chips, the site details page and Mail

**Files:**
- Modify: `frontend/src/lib/api.ts`: types and calls for Task 7.
- Modify: `frontend/src/lib/sites/SiteRow.svelte`: a chip per service; the name links to `/site?name=<name>`.
- Create: `frontend/src/lib/sites/details.ts` (+ `details.test.ts`): the page logic.
- Create: `frontend/src/routes/site/+page.svelte`: the details page.
- Create: `frontend/src/routes/mail/+page.svelte`.
- Modify: `frontend/src/lib/nav.ts`: Mail (`@lucide/svelte/icons/mail`) between Sites and Settings.
- Modify: `src-tauri/tauri.conf.json`: CSP adds `frame-src http://127.0.0.1:8025`.

**Interfaces:**
- Consumes: Task 7 commands.
- Produces, in `details.ts`:
  - `tabs(d: SiteDetails): string[]`: `["All", ...procs, "Logs"]`, plus `"Install"` while or after an install.
  - `appendCapped(lines: string[], text: string, cap = 5000): string[]`
  - `mergeAll(chunks: {name: string; text: string}[]): string[]`: each line prefixed with `[name] `.
  - `stateWord(p: ProcView): string`: "Running", "Crashed" or "Stopped".

**The details page:**

```
← Sites    shop                                   [on ●]  Open  Folder
https://shop.bas · C:\Users\…\Sites\shop · PHP 8.4
Services  MariaDB ● running   Meilisearch ○ not needed
⚠ vendor is missing   [Install with Composer]      (and the same for node_modules / npm)
Processes  queue ● Running   vite ✕ Crashed (last lines…)
Not run    php artisan serve: locaDev serves the site itself …
[All] [queue] [vite] [Logs]
┌ live output (mono, follows the bottom unless scrolled up) ┐
```

- Polling: while the page is open and the site is on (or an install runs), call `site_details` every 2 s and `site_output` every 1 s for the open tab. "All" polls every process tab. Stop both on leaving the page *(my call: no cost when the page is closed)*.
- States:
  - Loading: a skeleton.
  - Error: a message with Try again.
  - Site off: "shop is off. Turn it on to see its output", with the switch.
  - No `.env`: the note ".env is missing: no services are started".
- The Mail page:
  - It is an `iframe` of `http://127.0.0.1:8025`, filling the content area.
  - If it fails to load within 3 s, show "The inbox could not be shown here" with **Open in browser**. That uses the existing open path, so add `http://127.0.0.1:8025` to `open.rs`'s allowed targets as one exact URL.
  - Loading and error states as above.

- [ ] **Step 1: Write the failing tests** in `details.test.ts`:
  - `tabs` for two procs and no install → `["All","queue","vite","Logs"]`;
  - `appendCapped` keeps the last 5000 lines;
  - `mergeAll` prefixes `[vite] `;
  - `stateWord`.
- [ ] **Step 2:** `npm test` → FAIL.
- [ ] **Step 3: Implement** the logic, the pages, the nav item, the CSP and `open.rs`.
- [ ] **Step 4:** Run the full pre-commit list → PASS. Then run the app under Xvfb, as M1b's Task 9 did. Check the Sites list with chips, the details page with fake processes (`sleep` scripts as tools), and the Mail page's "could not be shown" state.
- [ ] **Step 5:** Commit `site details with live output, service chips and the Mail page`.

### Task 9: Whole-branch review and the owner's checks

- [ ] **Step 1:** Run `superpowers:requesting-code-review` on the whole M2a range (Opus). Fix what it finds, using TDD, and write the rulings into `docs/superpowers/plans/2026-12-17-m2a-rulings.md`.
- [ ] **Step 2:** Run `superpowers:verification-before-completion`, with the full pre-commit list fresh.
- [ ] **Step 3:** Update `2026-12-17-handoff.md` with what's done and what's next (M2b). Push.
- [ ] **Step 4 (owner, on the PC after the update):**
  1. Setup offers the five new tools and installs them.
  2. Mail shows the inbox.
  3. Make a project with `composer create-project laravel/laravel test` in Sites and set `DB_CONNECTION=mysql`. Add it and turn it on. MariaDB starts, the `laravel` database exists, `https://test.bas` loads with styles from Vite, and editing `resources/css/app.css` updates the page.
  4. The details page shows queue and vite running. The Logs tab shows new lines from `laravel.log`.
  5. `php artisan tinker` → `Mail::raw('hi', fn($m) => $m->to('a@b.c'));` arrives in Mail.
  6. Turn the site off: Vite, the queue and MariaDB stop (Task Manager).
  7. Turn it on again, then end `locadev.exe` in Task Manager: no `mariadbd`, `node` or `php` is left.
