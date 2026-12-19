# M6b — WordPress sites: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** WordPress sites work fully in locaDev:
- Existing ones run with WordPress's nginx rules and their `wp-config.php` database.
- **New WordPress site** installs a ready-to-log-in site.
- **Bring in a database** loads a server's `.sql` export, changes its address, and can fix the address in `wp-config.php` with a backup.

**Architecture:** WP-CLI (`wp-cli.phar`) becomes a pinned setup tool, run as `Program::Wp` (the site's PHP + the phar), with MariaDB's `bin` on its `PATH`.
- A new `wpconfig.rs` reads `wp-config.php` (read-only parsing).
- `nginx::Serve` gains `WordPress`.
- New WordPress site is a third `NewRequest` on M6a's job machinery.
- Bring in a database is its own short job (`wpimport.rs` decides the steps; `src-tauri/src/wordpress.rs` runs them). It holds the gate as `Work::Import` and holds MariaDB as `Holder::Import`.

**Tech Stack:** As M6a. Rust, Tauri 2, SvelteKit + family-ui, vitest. WP-CLI.

**Spec:** `docs/superpowers/specs/2026-12-19-m6-other-project-types-design.md` (sections "WordPress sites", "New WordPress site", "Bring in a database"). It builds on M6a (`docs/superpowers/plans/2026-12-19-m6a-site-types-php-node.md`). Read its Interfaces: `SiteKind`, `inspect(site)`, `Serve`, `NewRequest`, `NewSiteEffects::add_site(t, php, kind)`, `needs_setup(missing, wanted)`.

## Global Constraints

- All of M6a's Global Constraints hold.
- WP-CLI runs only as `php wp-cli.phar …`, with the site's PHP version (New WordPress site: the chosen version) and argument lists. Every value goes in one argument of the form `--key=value`, so no value can be read as a flag.
- An existing site's `wp-config.php` is never rewritten for the database. The only edits are the owner-started address fix:
  - `wp config set WP_HOME`, `wp config set WP_SITEURL`, `wp config delete COOKIE_DOMAIN`.
  - They run only for keys that are present and differ from `https://<name>.bas`.
  - They run only after copying the file to `<data>\backups\<site>-wp-config-<time>.php`.
- Database backups go to `<data>\backups\<site>-<time>.sql`, with `<time>` = `YYYYMMDD-HHMMSS` local time.
- A local `DB_HOST` is `localhost`, `127.0.0.1`, `localhost:3306` or `127.0.0.1:3306`. Anything else is a remote host: nothing is created, Bring in is refused with `This site's database is on <host>, not on this PC. Bring in works only with a local database.`
- Files accepted by Bring in: `.sql` only *(call: `wp db import` hands the file to the MariaDB client, which does not unpack `.gz`)*.
- The generated admin password is 20 characters from `A–Z a–z 0–9`. It is never written to a log or to config. It is shown once on the finished `/new` page with Copy, and is gone when the job is dismissed.
- Search-replace: `wp search-replace <old> <new> --all-tables-with-prefix --skip-columns=guid`, run for the old address and for its other scheme form (`https`↔`http`), in that order.
- The nginx rules for WordPress are:
  - `try_files $uri $uri/ /index.php?$args;`
  - deny `wp-config.php`, `/\.ht`, and `\.php$` under `/wp-content/uploads/`.

## Review Focus

1. **A dump with another table prefix, or with no options table**: Bring in stops before touching the database. The message names both prefixes, or says the file has no WordPress options table. Pinned by `scan_refuses_other_prefix_before_any_step` (Task 5).
2. **A failure after Load**: the owner can put the old database and the old `wp-config.php` back, and the details page offers that until it is done or dismissed. Pinned by `failure_after_load_offers_restore_with_both_backups` (Task 5).
3. **`wp-config.php` with double quotes, spaces, comments, or a commented-out define**: the parser reads the live value. A `// define('DB_NAME','old');` line is ignored. Pinned by `defines_ignore_comments_and_accept_both_quotes` (Task 2).
4. **An admin title or user with spaces, quotes or a leading `-`**: it reaches WP-CLI as one `--title=…` argument, and the password is missing from the step log. Pinned by `install_args_are_single_and_password_is_masked` (Task 4).
5. **WP-CLI not able to find MariaDB's client**: `db export` would fail with "mysqldump not found". Pinned by `wp_env_puts_mariadb_bin_first` (Task 1). The owner's PC check covers the real binary names.

---

### Task 1: WP-CLI as a tool, and `Program::Wp`

**Files:**
- Modify: `crates/core/src/tools.rs` (`pinned_tools`), `crates/core/src/setup.rs` (`Part::WpCli`, `missing_parts`, the setup step list/labels), `crates/core/src/devscript.rs` (`Program::Wp`, `command`, `run_env`), `crates/core/src/paths.rs` (`backups()`), the frontend setup labels if parts are named there
- Test: in-file tests

**Interfaces:**
- Produces:
  - `ToolSpec { id: "wp-cli", kind: ToolKind::Exe { file_name: "wp-cli.phar" }, .. }`
  - `Part::WpCli`, missing when `tools/wp-cli/wp-cli.phar` is not a file
  - `Program::Wp` → `(php, [<tools/wp-cli/wp-cli.phar>, args…])`
  - `pub fn wp_env(dirs: &DataDirs, php: &str, base_path: &OsStr) -> Vec<(String,String)>` is `run_env` with `tools/mariadb/bin` first on `PATH`.
  - `DataDirs::backups(&self) -> PathBuf` = `<data>/backups`
  - `newsite::Cmd` gains `pub log_args: Option<Vec<String>>`. The app's `run` logs `log_args` when it is `Some`, else `args`.

- [ ] **Step 1: Write the failing tests**
  - `wp_cli_is_pinned_with_a_checksum`: there is a `wp-cli` spec with `sha256` `Some` of 64 hex chars and a URL under `https://github.com/wp-cli/wp-cli/releases/download/`.
  - `missing_parts_lists_wp_cli`.
  - `wp_runs_the_phar_with_the_sites_php`: `command(dirs,"8.4",Program::Wp,&["core","version"])` → exe `…/php/8.4/php(.exe)`, args `["…/tools/wp-cli/wp-cli.phar","core","version"]`.
  - `wp_env_puts_mariadb_bin_first`: the first `PATH` entry is `tools/mariadb/bin`, and `PHPRC` is set as in `run_env`.

- [ ] **Step 2: Run and see them fail** — `cargo test -p locadev-core wp_`

- [ ] **Step 3: Implement**
  - Take the newest WP-CLI release from `https://api.github.com/repos/wp-cli/wp-cli/releases/latest`.
  - Download its `.phar` and its published `.sha512`, and check that they match.
  - Pin the version and the file's **sha256** (computed here), with the comment `// Checked against the release's .sha512.`
  - Check the MariaDB 12.3.4 zip's `bin\` for `mysql.exe`/`mysqldump.exe` or `mariadb.exe`/`mariadb-dump.exe`. Download it and list it.
    - If only the `mariadb*` names exist, check that the pinned WP-CLI picks them (WP-CLI ≥ 2.11 detects MariaDB's binaries).
    - If it doesn't, stop and report to the owner. Do not copy or rename binaries.
    - Record what you found in the rulings file.
  - Setup offers WP-CLI with the other M2 tools. It is not a `first_run` part.

- [ ] **Step 4: Run and see them pass** — `cargo test -p locadev-core && cargo check -p locadev --target x86_64-pc-windows-msvc`

- [ ] **Step 5: Commit** — `git commit -m "WP-CLI as a setup tool, run with the site's PHP"`

---

### Task 2: Reading `wp-config.php`

**Files:**
- Create: `crates/core/src/wpconfig.rs` (register in `lib.rs`)
- Test: in-file tests

**Interfaces:**
- Produces:
  - `pub struct WpConfig { pub defines: BTreeMap<String, String>, pub table_prefix: Option<String> }`
  - `pub fn parse(text: &str) -> WpConfig`
  - `pub fn read(site_path: &Path) -> Option<WpConfig>`: `None` when `wp-config.php` is missing.
  - `pub enum WpDb { Local(DbNeed), Remote(String /* host */) }`
  - `pub fn db(c: &WpConfig) -> Option<WpDb>`: `None` when `DB_NAME` is missing.
  - `pub struct AddressFix { pub key: String, pub now: String }`
  - `pub fn address_fixes(c: &WpConfig, site: &str) -> Vec<AddressFix>`

- [ ] **Step 1: Write the failing tests**
  - `defines_ignore_comments_and_accept_both_quotes`:
    - `define( 'DB_NAME', 'blog' );`, `define("DB_USER","wp")`, `define('DB_PASSWORD', 'p\'w');` → `p'w`.
    - `// define('DB_NAME','old');`, `# define(...)` and a `/* … define('DB_HOST','x') … */` block are ignored.
    - `$table_prefix = 'wp_';` → `Some("wp_")`, and `$table_prefix  =  "abc_" ;` → `Some("abc_")`.
    - A define with a non-string value (`define('WP_DEBUG', true);`) is stored as `true`.
  - `local_and_remote_db_hosts`:
    - Each local form → `Local(DbNeed{database, user, password})`.
    - `db.example.com` → `Remote("db.example.com")`.
    - `127.0.0.1:3307` → `Remote`.
    - Missing `DB_HOST` → Local (WordPress's default is localhost).
  - `address_fixes_only_for_other_values`:
    - `WP_HOME='https://www.myblog.nl'`, `WP_SITEURL='https://blog.bas'`, `COOKIE_DOMAIN='myblog.nl'` → fixes for `WP_HOME` and `COOKIE_DOMAIN`, in that order (`WP_HOME`, `WP_SITEURL`, `COOKIE_DOMAIN`).
    - `COOKIE_DOMAIN` set to `false` gives no fix.

- [ ] **Step 2: Run and see them fail** — `cargo test -p locadev-core wpconfig`

- [ ] **Step 3: Implement**
  - A small hand-written scanner (no regex crate):
    1. Strip `/* */`, `//` and `#` comments, respecting quotes.
    2. Find `define(` calls whose first argument is a quoted string.
    3. Read the second argument as a quoted string (with `\'`/`\"`/`\\` escapes) or a bare token up to `)`.
  - `$table_prefix` is the same: a quoted value after `=`.

- [ ] **Step 4: Run and see them pass** — `cargo test -p locadev-core wpconfig`

- [ ] **Step 5: Commit** — `git commit -m "Read wp-config.php: database, table prefix, address"`

---

### Task 3: WordPress sites run (nginx rules, database)

**Files:**
- Create: `crates/core/templates/site-wp.conf`
- Modify: `crates/core/src/nginx.rs` (`Serve::WordPress`, `web_root` per kind), `crates/core/src/sites.rs` (`ctx`), `crates/core/src/project.rs` (`inspect` for WordPress), `src-tauri/src/commands.rs` (`SiteDetails`)
- Test: in-file tests

**Interfaces:**
- Consumes: `wpconfig::{read, db, address_fixes}` (Task 2).
- Produces:
  - `Serve::WordPress` (a unit variant; the template uses `SiteCtx.php_ports` as `site-on.conf` does). `ctx()` gives it to WordPress sites, and `web_root` is the folder itself for them.
  - `SiteDetails` gains `wordpress: Option<WpView>`.
  - `pub struct WpView { pub database: Option<String>, pub remote_host: Option<String>, pub admin_url: String, pub address_fixes: Vec<AddressFix>, pub has_config: bool, pub restore: Option<RestoreView> }`. `RestoreView` comes from Task 5; leave the field `None` until then.

- [ ] **Step 1: Write the failing tests**
  - `nginx.rs`, `site_wp_has_wordpress_rules`:
    - Contains `try_files $uri $uri/ /index.php?$args;`, `location = /wp-config.php { deny all; }`, `location ~ /\.ht { deny all; }`, `location ~* ^/wp-content/uploads/.*\.php$ { deny all; }`, `fastcgi_pass php_blog;`, and `root` = the folder itself (even if it has a `public/` subfolder).
  - `project.rs`, `wordpress_db_comes_from_wp_config`:
    - Local → `needs.db == Some(DbNeed{blog,wp,pw})` and services `{MariaDb}`.
    - Remote → `needs.db None`, services `{}` (no local MariaDB for a remote database).
    - `notes` holds `The database is on db.example.com, not on this PC.`
    - No `wp-config.php` → `{MariaDb}`, `db None`.
  - `sites.rs`, `turning_on_a_wordpress_site_makes_its_database`: the fake's `ensure_database` was called with the `wp-config.php` values.

- [ ] **Step 2: Run and see them fail** — `cargo test -p locadev-core site_wp wordpress_db turning_on_a_wordpress`

- [ ] **Step 3: Implement**
  - `site-wp.conf` = `site-on.conf` with the WordPress `location` blocks above.
  - The `.(?!well-known)` deny block stays.
  - The PHP location keeps `try_files $fastcgi_script_name =404;`.
  - Fill `WpView` in `site_details`. `admin_url = https://<name>.bas/wp-admin/`.

- [ ] **Step 4: Run and see them pass** — `cargo test --workspace`

- [ ] **Step 5: Commit** — `git commit -m "WordPress sites: nginx rules and the wp-config.php database"`

---

### Task 4: New WordPress site job

**Files:**
- Create: `crates/core/src/newwp.rs` (register in `lib.rs`)
- Modify: `crates/core/src/newsite.rs` (`Step::{Download, Config, Install}`, labels "Download WordPress", "Config", "Install", ids `download`/`config`/`install`; `NewRequest::WordPress`), `src-tauri/src/newsite.rs` (`Job.secret`, `NewSiteView.admin_password`, `new_wp_check`, `create_new_wordpress`, log masking)
- Test: in-file tests

**Interfaces:**
- Consumes: M6a's `run_steps`, `NewSiteEffects`, `check`, `Target`; `Program::Wp`, `Cmd.log_args` (Task 1).
- Produces:
  - `pub struct NewWpOptions { pub name: String, pub php: String, pub title: String, pub admin_user: String, pub admin_email: String }`
  - `pub fn validate(o: &NewWpOptions) -> Result<(), String>`. The texts are `Give the site a title.`, `Give the admin user a name.`, `"<x>" is not an email address.` (no `@` with text on both sides).
  - `pub fn generate_password() -> String`
  - `pub fn steps() -> Vec<Step>` = `[Download, Database, Config, Install, AddSite]`
  - `pub fn cmds(step: Step, o: &NewWpOptions, t: &Target, password: &str) -> Vec<Cmd>`
  - `pub fn run(o, t, password: &str, projects_dir, fx) -> Result<(), (Step, RunError)>`
  - App:
    - `Job.secret: Option<String>`.
    - `NewSiteView.admin_password: Option<String>`, filled only when `added`.
    - `NewSiteView.admin_url: Option<String>`.
    - `needs_setup` wanted list `[MariaDb, WpCli]`.
    - The dialog's defaults are built in the frontend (`wpDefaults`, Task 6). There is no command for them.

- [ ] **Step 1: Write the failing tests**
  - `wp_commands_per_step`, with folder `C:/Sites/blog` and db `blog`:
    - Download → `Wp ["core","download","--path=C:/Sites/blog"]` in `projects_dir`.
    - Config → `Wp ["config","create","--dbname=blog","--dbuser=root","--dbpass=","--dbhost=127.0.0.1","--skip-check"]`, then `["config","set","WP_HOME","https://blog.bas"]`, `["config","set","WP_SITEURL","https://blog.bas"]`, `["config","set","WP_DEBUG","true","--raw"]`, all in the folder.
    - Install → `["core","install","--url=https://blog.bas","--title=My Blog","--admin_user=admin","--admin_email=admin@blog.bas","--admin_password=<pw>","--skip-email"]`.
  - `install_args_are_single_and_password_is_masked`:
    - A title `-x "q" y` is exactly one arg `--title=-x "q" y`.
    - The Install cmd's `log_args` has `--admin_password=••••••••` and no other difference.
    - No other step's `log_args` is `Some`.
  - `generated_password_is_20_alphanumerics_and_differs`.
  - `validate_names_each_problem`.
  - `wp_run_holds_mariadb_from_database_and_adds_a_wordpress_site`: the fake records `ensure_database(blog, root, "")` and `add_site(kind WordPress, php "8.4")`, and MariaDB is released at the end and on failure.
  - app, `admin_password_only_after_added_and_cleared_on_dismiss`.

- [ ] **Step 2: Run and see them fail** — `cargo test -p locadev-core newwp && cargo test -p locadev newsite`

- [ ] **Step 3: Implement**
  - Download refuses an existing folder (as Laravel's Create) and marks the folder as made, like Create: the app's `run` treats `Step::Download` as the folder-making step, so update its `Step::Create` check to "the request's first step".
  - Database: hold MariaDB and `ensure_database` with root and no password, as `newsite`.
  - Before writing `cmds`, run `wp help config create` and `wp help core install` with the pinned phar here, and check the flag names.

- [ ] **Step 4: Run and see them pass** — `cargo test --workspace && cargo clippy --all-targets -- -D warnings`

- [ ] **Step 5: Commit** — `git commit -m "New WordPress site: download, database, config, install"`

---

### Task 5: Bring in a database and Fix address (core and app)

**Files:**
- Create: `crates/core/src/wpimport.rs`, `src-tauri/src/wordpress.rs` (register in `lib.rs`)
- Modify: `crates/core/src/gate.rs` (`Work::Import`, busy text `A database is being brought in.`), `crates/core/src/sites.rs` (`Holder::Import`)
- Test: in-file tests

**Interfaces:**
- Consumes: `wpconfig` (Task 2), `Program::Wp`, `wp_env`, `DataDirs::backups` (Task 1).
- Produces (core, `wpimport.rs`):
  - `pub struct SqlScan { pub prefix: Option<String>, pub home: Option<String>, pub siteurl: Option<String> }`
  - `pub fn scan_sql(r: impl BufRead) -> std::io::Result<SqlScan>`: it stops reading once `prefix` and both addresses are found.
  - `pub struct ImportPlan { pub old: String, pub new: String, pub fix_config: bool }`
  - `pub fn check(cfg: &WpConfig, scan: &SqlScan, site: &str) -> Result<(), String>`
  - `pub enum ImportStep { Backup, FixConfig, Load, ChangeAddress, Flush }`, serde kebab-case, labels "Back up", "Fix wp-config.php", "Load", "Change address", "Flush".
  - `pub fn steps(p: &ImportPlan) -> Vec<ImportStep>`: FixConfig only when `fix_config`.
  - `pub fn cmds(step: ImportStep, p: &ImportPlan, cfg: &WpConfig, site: &str, file: &Path, backup: &Path) -> Vec<Cmd>`
  - `pub fn other_scheme(url: &str) -> Option<String>`
  - `pub fn backup_names(site: &str, stamp: &str) -> (String, String)` = `("<site>-<stamp>.sql", "<site>-wp-config-<stamp>.php")`. `stamp` is `YYYYMMDD-HHMMSS`, made by the app from local time.
- Produces (app, `wordpress.rs`):
  - `#[tauri::command] wp_import_preview(name, file) -> Result<ImportPreview, String>`. `ImportPreview { old: Option<String>, new: String, database: String, address_fixes: Vec<AddressFix> }`.
  - `#[tauri::command] wp_bring_in(name, file, old, fix_config: bool) -> Result<(), String>`. It emits `wp-import` events `{ step, state }` and errors with the failed step's message.
  - `#[tauri::command] wp_restore(name) -> Result<(), String>`: puts back the last backups (database, and `wp-config.php` if one was made).
  - `#[tauri::command] wp_restore_dismiss(name)`.
  - `#[tauri::command] wp_fix_address(name) -> Result<(), String>`: Task 2's fixes, with the backup copy, without an import.
  - The last import's state per site lives in `AppState` (`Mutex<BTreeMap<String, RestoreView>>`), not on disk. `pub struct RestoreView { pub sql: String, pub config: Option<String>, pub failed_step: String }`.

- [ ] **Step 1: Write the failing tests** (core)
  - `scan_reads_prefix_and_addresses`:
    - From a mysqldump-style snippet: ``CREATE TABLE `wpx_options` (`` and ``INSERT INTO `wpx_options` VALUES (1,'siteurl','https://www.myblog.nl','yes'),(2,'home','https://www.myblog.nl','yes');``.
    - The result is `prefix Some("wpx_")` and both addresses.
    - Also from a `wp db export`-style multi-line insert, where each tuple is on its own line.
  - `scan_refuses_other_prefix_before_any_step`: `check` with config prefix `wp_` and scan `wpx_` → `Err` `The file's tables start with "wpx_", but wp-config.php says "wp_". Change $table_prefix in wp-config.php to "wpx_", or export the database again.`
  - `check_refuses_no_options_table`: scan prefix `None` → `This file has no WordPress options table. Choose a WordPress database export.`
  - `check_refuses_a_remote_database`: the Global Constraints text.
  - `import_commands`:
    - Backup → `["db","export","<backup>"]`.
    - FixConfig → `["config","set","WP_HOME","https://blog.bas"]` per fix, and `["config","delete","COOKIE_DOMAIN"]`. Nothing else.
    - Load → `["db","reset","--yes"]` then `["db","import","<file>"]`.
    - ChangeAddress → `["search-replace","https://www.myblog.nl","https://blog.bas","--all-tables-with-prefix","--skip-columns=guid"]` then the `http://www.myblog.nl` form.
    - Flush → `["cache","flush"]`, `["rewrite","flush"]`.
    - Every cmd runs in the site folder.
  - `other_scheme_swaps_http_and_https`: `https://a` ↔ `http://a`, and `ftp://a` → `None`.
  - `old_equal_to_new_skips_change_address`: `steps` leaves ChangeAddress out when `old == new`.
- (app, with a fake runner trait `WpRunner { fn run(&mut self, cmd: &Cmd) -> Result<(), RunError>; fn copy(&mut self, from, to) -> io::Result<()> }` so `wordpress.rs` can be tested on Linux)
  - `config_backup_copied_before_fix`: the copy happens before the first `config set`.
  - `failure_after_load_offers_restore_with_both_backups`: with a failing `search-replace`, the result is `Err`, and `RestoreView` has the sql backup, the config backup and `failed_step == "change-address"`.
  - `failure_before_load_offers_no_restore`.
  - `restore_imports_the_backup_and_copies_the_config_back`.
  - `bring_in_refused_while_another_job_runs`: the gate is held by `NewSite` → `Err` `A new site is being made.`

- [ ] **Step 2: Run and see them fail** — `cargo test -p locadev-core wpimport && cargo test -p locadev wordpress`

- [ ] **Step 3: Implement**
  - `wp_bring_in`:
    1. Take the gate (`Work::Import`).
    2. Check `.sql`, `wp-config.php`, the local DB, `scan_sql` and `check`.
    3. `hold(MariaDb, Holder::Import)` and `ensure_database`.
    4. Run each step's cmds (the site's PHP, `wp_env`, logs in `<site logs>/import.log`).
    5. Release MariaDB at the end, also on panic (as the New site job does).
  - The backup step happens even on an empty database.
  - The config backup copy is taken before FixConfig.

- [ ] **Step 4: Run and see them pass** — `cargo test --workspace && cargo clippy --all-targets -- -D warnings && cargo check -p locadev --target x86_64-pc-windows-msvc`

- [ ] **Step 5: Commit** — `git commit -m "Bring in a WordPress database, with backup, address change and restore"`

---

### Task 6: WordPress screens

**Files:**
- Create: `frontend/src/lib/sites/NewWpDialog.svelte`, `frontend/src/lib/sites/BringInDialog.svelte`, `frontend/src/lib/sites/WordPressCard.svelte`, `frontend/src/lib/sites/wordpress.ts`
- Modify: `frontend/src/lib/api.ts`, `frontend/src/lib/sites/NewChooser.svelte` (enable WordPress), `frontend/src/lib/sites/SiteDetails.svelte` (WordPressCard for WordPress sites), `frontend/src/routes/new/+page.svelte` (password panel), `frontend/src/lib/sites/newsite.ts` (`jobTitle` for WordPress)
- Test: `frontend/tests/unit/wordpress.test.ts`

**Interfaces:**
- Consumes: the commands and views of Tasks 3–5.
- Produces:
  - `wpDefaults(name: string): { title: string; admin_user: string; admin_email: string }`: the title is the name with the first letter capitalised and `-` turned into spaces, plus `admin` and `admin@<name>.bas`.
  - `bringInWarnings(p: ImportPreview): string[]`
  - `importStepLabels(fix: boolean): { id: string; label: string }[]`

- [ ] **Step 1: Write the failing test**
  - `wpDefaults('my-blog')` → `{ title: 'My blog', admin_user: 'admin', admin_email: 'admin@my-blog.bas' }`.
  - `bringInWarnings({database:'blog', address_fixes:[{key:'WP_HOME', now:'https://www.myblog.nl'}], …})` equals:
    - `This replaces everything in the database "blog".`
    - `wp-config.php sets the address to https://www.myblog.nl`
  - `importStepLabels(false).map(s=>s.id)` equals `['backup','load','change-address','flush']`. With `true`, `fix-config` comes second.
  - `jobTitle({kind:'wordpress', target:{name:'blog'}})` → `New WordPress site blog`.

- [ ] **Step 2: Run and see it fail** — `cd frontend && npx vitest run tests/unit/wordpress.test.ts`

- [ ] **Step 3: Implement** (layouts as drawn in the spec)
  - `NewWpDialog`: name with live check, PHP select (installed versions), title, admin user, admin email.
  - `/new` when added and `admin_password`: a `CopyField` with the password and the line `Copy it now: locaDev does not keep it.`, plus an **Open admin** button.
  - `BringInDialog`:
    - **Choose…** uses the existing file picker command, filtered to `.sql`.
    - Choosing a file calls `wp_import_preview`.
    - It shows the old address (editable), the new address, the warnings, and the **Change it to https://<name>.bas (a backup copy is kept)** checkbox, on by default, shown when there are fixes.
    - **Bring in** shows family-ui `Steps` driven by `wp-import` events.
    - On error it shows the message and **Put the old database back**.
  - `WordPressCard` on the details page:
    - **Open admin**, the database name (or "on <host>"), **Bring in a database…**.
    - The address warning with **Fix address…**, which asks for confirmation first, then calls `wp_fix_address`.
    - The restore Alert with **Put the old database back** / Dismiss while a `RestoreView` exists.
  - Every screen has loading, empty (no file chosen) and error states.

- [ ] **Step 4: Run and see it pass** — `cd frontend && npm run check && npm run build && npm test`

- [ ] **Step 5: Screenshot check** at 1× (mocked) of: the New WordPress dialog, `/new` finished with the password, Bring in before and during the run and on failure, and the WordPress card with an address warning.

- [ ] **Step 6: Commit** — `git commit -m "WordPress screens: New WordPress site, Bring in a database, Fix address"`

---

### Task 7: Docs, whole-branch review, handoff

- [ ] **Step 1:** Run every check (M6a Global Constraints). All must pass; record the counts.
- [ ] **Step 2:** Whole-branch review (Opus) over M6b. This plan runs commands and writes outside the data folder (`wp-config.php`), so it is security-sensitive. Fix Important findings with a test each; defer minors to `docs/superpowers/plans/2026-12-19-m6b-rulings.md`.
- [ ] **Step 3:** Spec notes "As built (M6b)" (WP-CLI version, the MariaDB client names found, the `.sql`-only call). Handoff "M6 done". Owner's PC checks:
  - New WordPress site, then log in with the shown password.
  - Copy a real site's folder and Bring in its export. Pages and images load at `https://<name>.bas`, and wp-admin works.
  - Fix address on a copied `wp-config.php`, and the backup file is there.
  - A failed import (wrong prefix) touches nothing.
  - Put the old database back works.
- [ ] **Step 4:** Commit and push to `claude/lucid-mendel-e1ht5l`.
