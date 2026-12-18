# M5a — PHP and tools: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A **PHP** page where the owner installs, updates and removes PHP versions, picks the default, turns extensions on and off, sets the common `php.ini` values and opens `php.ini`; a PHP picker per site; a list of the PHP, Composer and Node already on the PC's PATH; and the **PATH switch** with **Restore**, backed by small `php`/`node` shims in `bin\`.

**Architecture:**
- **Pure core, tested anywhere** (`crates/core`): `phpini.rs` edits `php.ini` text in place; `phpmgr.rs` decides what Install/Update/Remove may do; `shims.rs` writes `bin\`'s scripts and `shims.json`; `pathswitch.rs` computes PATH values, conflicts and snapshots from plain strings.
- **The shim** is its own tiny console program (`crates/shim`, std + serde only), so `php -v` in a terminal behaves like a real `php.exe`: it waits, passes stdio, returns the exit code.
- **Windows-only parts** (`src-tauri`): the registry (`winreg`), the `WM_SETTINGCHANGE` broadcast, and two new modes of the elevated helper for the system PATH. The helper takes **no paths or text**: it computes the change itself and keeps the system PATH's backup in `HKLM`, which only admins can write.
- Commands follow the existing pattern: blocking work in `spawn_blocking`, the sites lock held briefly, long jobs behind the `Gate`.

**Tech Stack:** As M4. New crates:
- `winreg = "0.56"` (`[target.'cfg(windows)'.dependencies]` of `src-tauri`; already in `Cargo.lock` through Tauri).
- `crates/shim`: `serde`, `serde_json`, and on Windows `windows-sys = { version = "0.61", features = ["Win32_Foundation", "Win32_System_Console"] }` (already in `Cargo.lock`).

**Spec:** `docs/superpowers/specs/2026-12-17-locadev-design.md`. M5a is §10 item 5 (first half). The details are in §2 items 11–13, §2 anti-goals (breaking the existing setup), §3 (admin only for hosts and system PATH), §5.6, §6.7, §6.11, §7, §9 and **§6.14** (added with this plan; it records every call below). The M1b–M4 rulings still hold.

**Model:** Opus for Tasks 3–7 (process restarts, the shim, the registry and the elevated helper, UI design with the `frontend-design` skill). Sonnet is fine for Tasks 1–2. Task 8's review is Opus.

## Facts checked on 2026-12-18

- `https://windows.php.net/downloads/releases/releases.json` now answers **302** to `https://downloads.php.net/~windows/releases/releases.json`. `reqwest` follows redirects by default, so `setup.rs` keeps working; zip URLs built from it redirect the same way. (The container can't reach `downloads.php.net`, so the list's current versions weren't read here.)
- `winreg` 0.56.0 and `windows-sys` 0.61.2 are in `Cargo.lock` already.
- family-ui (pinned `de44a23`) has `Choice`, `Card`, `Badge`, `Modal`, `Input`, `Alert`, `EmptyState`, `Skeleton`, `ProgressBar`, `CopyField`. No select or switch component: the pages use a native `<select>` and the checkbox switch the Sites page already uses.
- The self-update runs the build steps of the version that is **running**. So the first update to M5a does not build the shim yet; the PHP page's **Build PATH tools** covers that once.
- `setup::install_tool` replaces the whole tool folder, so `php.ini` (which lives in `tools\php\<minor>\`) would be lost on an update unless it is carried over.

## Global Constraints

- Everything listens on `127.0.0.1` only. Never build shell command strings: `std::process::Command` with argument lists.
- The elevated helper takes no paths or text from outside (§7). New modes take **no arguments at all**.
- Every child process lives in the app's Job Object, except programs started for the owner (Notepad, terminals), which use `crate::open::detached` like Open terminal here.
- No `unsafe` without a `// SAFETY:` comment.
- Every screen has empty, loading and error states.
- Before committing: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo check -p locadev --target x86_64-pc-windows-msvc`, **`cargo check -p locadev-shim --target x86_64-pc-windows-msvc`**, and in `frontend/`: `npm run check && npm run build && npm test`.

## Review Focus

1. **A site folder written differently from the terminal's folder** (`C:\Sites\Shop\` vs `c:\sites\shop\app`, or `C:\Sites\shop2` next to `C:\Sites\shop`): the shim must pick shop's PHP in the first case and not in the second. Test in Task 4.
2. **A `php.ini` with CRLF line endings, the owner's own lines, and `;extension=gd` commented next to an active one**: only the managed line changes, line endings stay, the last active line counts. Test in Task 1.
3. **A user PATH that is missing entirely, or is `REG_SZ` instead of `REG_EXPAND_SZ`**: switching on creates it; Restore deletes it again or writes it back with its old type. Test in Task 5 (snapshot round trip) and Task 6 (registry kind mapping).
4. **Update or Remove of a PHP version while a site that uses it is on, or while `bin\php.exe` is running** (file locked on Windows): refused with the sites named, and the shim copy renames the busy file aside instead of failing. Tests in Tasks 2 and 4.
5. **Switch on twice, or Restore when the snapshot file is gone**: the first snapshot is never overwritten; Restore without its snapshot says so and changes nothing. Test in Task 5.

---

### Task 1: Editing `php.ini` in place (core)

**Files:**
- Create: `crates/core/src/phpini.rs`
- Modify: `crates/core/src/lib.rs`

**Interfaces:**
- Produces:
  - `#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)] pub struct IniSettings { pub memory_limit: String, pub upload_size: String, pub max_execution_time: String }`.
  - `pub fn read_settings(ini: &str) -> IniSettings`: the last active (not `;`-commented) value of `memory_limit`, `upload_max_filesize`, `max_execution_time`; `""` when absent.
  - `pub fn validate(s: &IniSettings) -> Result<(), String>`: memory `-1` or `^\d+[KMG]?$`; upload `^\d+[KMG]?$`; time `^\d+$`. The message names the field ("Memory limit must be a number with K, M or G, or -1").
  - `pub fn set_settings(ini: &str, s: &IniSettings) -> String`: writes `memory_limit`, `upload_max_filesize` **and** `post_max_size` (both the upload value), `max_execution_time`.
  - `pub fn set_value(ini: &str, key: &str, value: &str) -> String`: replaces the last active `key = …` line with `key = value`, or appends it. Keeps the file's line ending (`\r\n` if the file has one) and its final newline.
  - `pub fn extension_name(raw: &str) -> String`: `gd`, `php_gd.dll`, `"gd"`, `C:\php\ext\php_gd.dll` → `gd` (lower-case).
  - `pub const ZEND: [&str; 2] = ["opcache", "xdebug"];`
  - `#[derive(Serialize, Clone, PartialEq, Debug)] pub struct Extension { pub name: String, pub on: bool }`.
  - `pub fn extensions(ini: &str, dlls: &[String]) -> Vec<Extension>`: one row per `php_<name>.dll` in `dlls`, sorted by name; `on` when an active `extension=`/`zend_extension=` line names it.
  - `pub fn set_extension(ini: &str, name: &str, on: bool) -> String`: on → uncomment the last commented line for it if there is one, else append `extension=<name>` (`zend_extension=<name>` for `ZEND`); off → put `;` before every active line for it.
  - `pub fn startup_errors(stdout: &str, stderr: &str) -> Option<String>`: the first line containing `Unable to load` or `PHP Startup:`.

- [ ] **Step 1: Write the failing tests** in `phpini.rs`:
  - `read_takes_last_active_line`: `"memory_limit = 128M\n;memory_limit = 1G\nmemory_limit=512M\n"` → `512M`.
  - `set_value_keeps_crlf_and_other_lines`: a CRLF file with `; my note\r\n` and `memory_limit = 128M\r\n` → only that line becomes `memory_limit = 1G\r\n`; `; my note` stays; the result has no bare `\n`.
  - `set_value_appends_missing_key` and keeps a missing final newline missing → appended line is preceded by one newline.
  - `upload_size_sets_post_max_size_too`.
  - `validate_rejects_bad_values`: `"512"` ok, `"2G"` ok, `"-1"` ok for memory only, `"lots"`, `"1T"`, `"-5"` refused.
  - `extension_names_normalise` (the four forms above).
  - `extensions_list_follows_dlls`: dlls `["php_gd.dll", "php_intl.dll", "php_opcache.dll"]`, ini `extension=gd\n;extension=intl\n` → gd on, intl off, opcache off, sorted.
  - `turn_on_uncomments_then_appends`: `;extension=intl` → `extension=intl`; with no line → `extension=intl` appended; `opcache` → `zend_extension=opcache`.
  - `turn_off_comments_every_active_line`: two active `extension=gd` lines → both `;extension=gd`.
  - `startup_errors_found`: `"PHP Warning:  PHP Startup: Unable to load dynamic library 'foo'"` on stderr → `Some(..)`; clean output → `None`.
- [ ] **Step 2:** `cargo test -p locadev-core phpini` fails (module missing).
- [ ] **Step 3: Implement** the functions above. Parse line by line; a line is active when its first non-space character is not `;`; match keys case-insensitively and trimmed.
- [ ] **Step 4:** The tests pass.
- [ ] **Step 5: Commit** "php.ini: read and change the managed lines in place".

### Task 2: PHP versions: what may be installed, updated and removed (core)

**Files:**
- Create: `crates/core/src/phpmgr.rs`
- Modify: `crates/core/src/lib.rs`, `crates/core/src/gate.rs` (`Work::Php`), `crates/core/src/setup.rs` (`install_tool_keep`), `crates/core/src/tools.rs` (`php_minors`), `crates/core/src/sites.rs` (`set_php`, `set_default_php`, `on_sites_using`)

**Interfaces:**
- Consumes: `tools::php_from_releases_json`, `setup::install_tool`, `Sites::set_on`.
- Produces:
  - `Work::Php` in `gate.rs`; its message in the app: "PHP is being installed or changed".
  - `pub fn php_minors(json: &str) -> Result<Vec<String>>` in `tools.rs`: the keys of `releases.json` that have an NTS x64 build, newest first (compare as numbers: `8.10` > `8.9`).
  - `pub fn install_tool_keep(dirs, spec, php_minor, bytes, keep: &[&str]) -> Result<()>` in `setup.rs`: like `install_tool`, but copies each `keep` file from the old folder into the fresh one before the swap. `install_tool` becomes `install_tool_keep(.., &[])`.
  - `#[derive(Serialize, Clone, Debug, PartialEq)] pub struct PhpVersion { pub minor: String, pub version: Option<String>, pub default: bool, pub sites: Vec<String>, pub on_sites: Vec<String>, pub update: Option<String> }`.
  - `pub fn newer_patch(installed: &str, latest: &str) -> bool`: `8.4.15` < `8.4.16`; equal or unparsable → false.
  - `pub fn can_remove(v: &PhpVersion) -> Result<(), String>`: refused when `default` ("PHP 8.4 is the default; make another version the default first") or `sites` is not empty ("shop and blog use PHP 8.3; give them another version first").
  - `pub fn can_update(v: &PhpVersion) -> Result<(), String>`: refused when `on_sites` is not empty ("Turn off shop first: it is running on PHP 8.3").
  - `Sites::on_sites_using(&self, minor: &str) -> Vec<String>`, sorted.
  - `Sites::set_php(&mut self, name: &str, minor: &str, installed: &[String]) -> Result<(), SiteError>`: refuses a version not in `installed`; saves config; an on site goes off and on again (as `set_env_switch` does). Same version → no-op.
  - `Sites::set_default_php(&mut self, minor: &str, installed: &[String]) -> Result<(), SiteError>`: refuses a version not installed; saves config.

- [ ] **Step 1: Write the failing tests:**
  - `tools::tests::minors_newest_first` with the existing `FIXTURE` plus an `"8.10"` entry → `["8.10", "8.4", "8.3"]`; a minor with only TS builds is left out.
  - `setup::tests::update_keeps_php_ini`: install a PHP zip, write `php.ini` = `"mine"`, install a newer zip with `keep = ["php.ini"]` → `php.ini` is `"mine"` and the new `php-cgi.exe` is there; with a bad checksum both old files stay.
  - `phpmgr::tests::newer_patch_compares_numbers` (`8.4.9` < `8.4.10`).
  - `phpmgr::tests::remove_refused_for_default_and_used`, `update_refused_while_on` (messages name the sites).
  - `sites::tests::set_php_restarts_an_on_site`: with the fake effects, `calls` show stop of the old pool and start of the new one; config has the new version.
  - `sites::tests::set_php_refuses_uninstalled` and `set_default_php_saves`.
- [ ] **Step 2:** They fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** `cargo test -p locadev-core` passes.
- [ ] **Step 5: Commit** "PHP versions: rules for install, update, remove and per-site choice".

### Task 3: PHP commands (app, Opus)

**Files:**
- Create: `src-tauri/src/php.rs`
- Modify: `src-tauri/src/lib.rs` (manage `PhpState`, register commands), `src-tauri/src/setup.rs` (make `download` reusable: `pub(crate) fn download(app, url, progress, event: &str)`), `src-tauri/src/effects.rs` (`restart_pool`), `crates/core/src/sites.rs` (`Effects::restart_pool` in the trait and the fake)

**Interfaces:**
- Consumes: Tasks 1–2; `newsite::installed_php` (move it to `php.rs` and re-export, or call it there).
- Produces (all `#[tauri::command]`, `Result<_, String>`):
  - `php_overview() -> PhpOverview { installed: Vec<PhpVersion>, available: Vec<String>, list_error: Option<String> }`. `available` = `php_minors` minus installed. `releases.json` is fetched at most once an hour (`PhpState { list: Mutex<Option<(Instant, String)>> }`); a fetch failure fills `list_error` and leaves `available` empty, the installed list still shows. `version` comes from `<dir>\php.exe -n -r "echo PHP_VERSION;"` with a 5 s limit (reuse `update::output_within`).
  - `php_install(minor)`, `php_update(minor)`: take `Gate` `Work::Php`; download with progress events `php-progress` (setup's `Progress`); install (`install_tool_keep(.., &["php.ini"])`); `ensure_php_ini`. Update first checks `can_update` under the sites lock.
  - `php_remove(minor)`: `can_remove`, then deletes `tools\php\<minor>`.
  - `php_set_default(minor)`, `set_site_php(name, minor)`: call the Task 2 methods with `installed_php(&dirs)`.
  - `php_ini(minor) -> IniView { path: String, settings: IniSettings, extensions: Vec<Extension>, running: bool }`.
  - `php_ini_set(minor, settings)` and `php_extension_set(minor, name, on)`: read `php.ini`, change it (Task 1), write it, run `<dir>\php.exe -c <php.ini> -m` (5 s limit); if it fails or `startup_errors` finds a line, write the old text back and return that line as the error. Then, if the version's pool runs, `restart_pool`.
  - `php_ini_edit(minor)`: starts `%SystemRoot%\System32\notepad.exe <php.ini>` with `open::detached` (full path, like `terminal_program`).
  - `php_restart(minor)`: `restart_pool` when it runs; otherwise `Ok(())`.
  - `RealEffects::restart_pool(&mut self, minor) -> Result<(), String>`: `stop_pool` then `start_pool`.

- [ ] **Step 1: Write the failing tests** (in `php.rs`, no Tauri runtime needed): `ini_change_is_undone_when_php_complains` drives a `fn apply_ini_change(path, new_text, check: impl Fn() -> Result<(String, String, bool), String>) -> Result<(), String>` helper with a check that returns a startup error → file holds the old text and the error names the line; with a clean check → new text stays.
- [ ] **Step 2:** It fails.
- [ ] **Step 3: Implement** the commands and the helper.
- [ ] **Step 4:** Tests pass; full pre-commit list passes.
- [ ] **Step 5: Commit** "PHP commands: install, update, remove, default, per-site, php.ini".

### Task 4: Shims (core + `crates/shim`, Opus)

**Files:**
- Create: `crates/shim/Cargo.toml`, `crates/shim/src/main.rs`, `crates/shim/src/pick.rs`, `crates/shim/fixtures/shims.json`, `crates/core/src/shims.rs`
- Modify: `Cargo.toml` (workspace member `crates/shim`), `crates/core/src/lib.rs`, `crates/core/src/sites.rs` (write `shims.json` wherever config is saved), `crates/core/src/update.rs` (`shim_build_cmd`, appended to `build_cmds`), `crates/core/src/shortcuts.rs` (`terminal_env`), `scripts/install.ps1`, `src-tauri/src/lib.rs` (at start: `shims::install` when `built_shim` exists and differs, then `write_config`), `src-tauri/src/php.rs` (`build_shims` command)

**Interfaces:**
- Produces:
  - `#[derive(Serialize, Deserialize, PartialEq, Debug)] pub struct ShimConfig { pub php_root: PathBuf, pub node: PathBuf, pub default_php: String, pub sites: Vec<ShimSite> }`, `pub struct ShimSite { pub name: String, pub path: PathBuf, pub php: String }` — the **same** field names in `crates/shim/src/pick.rs` (the shim does not depend on core). `fixtures/shims.json` is the shared example both crates test against.
  - `shims::config_for(dirs: &DataDirs, cfg: &Config) -> ShimConfig`.
  - `shims::write_config(dirs, cfg) -> std::io::Result<()>`: `bin\shims.json`, written to a temp file then renamed. Called from `Sites`' config-save path and at app start.
  - `shims::scripts(dirs) -> Result<Vec<(&'static str, String)>, String>`: `composer.bat` = `@"%~dp0php.exe" "<tools>\composer\composer.phar" %*`, `npm.cmd` = `@"<tools>\node\npm.cmd" %*`, `npx.cmd` likewise, CRLF endings. Refuses a data folder path containing `%` or `"` (message says why).
  - `shims::built_shim(dirs) -> PathBuf`: `<source>\target\release\locadev-shim.exe`.
  - `shims::install(dirs, shim: &Path) -> Result<(), String>`: copies the shim to `bin\php.exe` and `bin\node.exe` when the bytes differ; if the copy fails (the file is running), renames the old one to `php.old-<n>.exe` and copies again; removes `*.old-*.exe` it can; writes the scripts.
  - `shims::ready(dirs) -> bool`: `bin\php.exe`, `bin\node.exe` and `bin\shims.json` exist.
  - `update::shim_build_cmd(source) -> Cmd`: `cargo build --release -p locadev-shim`, cwd `source`. `build_cmds` ends with it.
  - Shim (`pick.rs`): `pub fn site_for<'a>(cfg: &'a ShimConfig, cwd: &Path) -> Option<&'a ShimSite>` (deepest site whose folder holds `cwd`; component-wise, case-insensitive, trailing separators ignored); `pub fn launch(tool: &str, cfg: &ShimConfig, cwd: &Path) -> Result<Launch, String>`, `pub struct Launch { pub exe: PathBuf, pub env: Vec<(String, String)> }`. `php` → `<php_root>\<minor>\php.exe`, env `PHPRC=<that folder>`, `PHP_INI_SCAN_DIR=` (as `run_env`); `node` → `cfg.node`. A missing exe → `Err("locaDev: PHP 8.3 (used by shop) is not installed. Install it on locaDev's PHP page.")`.
  - Shim (`main.rs`): tool = its own file stem, lower-cased; reads `shims.json` next to itself; ignores Ctrl+C itself (`SetConsoleCtrlHandler(None, TRUE)`, `// SAFETY:`) so the child gets it; runs the target with all arguments, inherited stdio, waits, exits with the child's code (1 if none). Errors go to stderr, exit code 1.
  - `terminal_env`: when `shims::ready(dirs)`, `bin\` comes first, before what `run_env` gives.
  - `build_shims()` command: refuses without `<source>\Cargo.toml` ("run install.ps1 once"); takes `Work::Php`; runs `shim_build_cmd` at below-normal priority with its log on `php-log`; then `shims::install`.

- [ ] **Step 1: Write the failing tests:**
  - shim `pick::tests`: `deepest_site_wins` (`C:\Sites` and `C:\Sites\shop`), `case_and_trailing_slash_ignored`, `sibling_prefix_is_not_inside` (`shop2`), `outside_any_site_uses_default`, `missing_php_names_site_and_version`, `fixture_parses`.
  - core `shims::tests`: `config_matches_fixture_shape` (serialising a config like the fixture gives equal JSON values), `scripts_are_crlf_and_quoted`, `percent_in_data_path_refused`, `install_copies_only_when_changed` (mtime/bytes unchanged on second run), `busy_file_renamed_aside` (simulate with a read-only file or a directory in the way, as `update.rs`'s tests do).
  - `update::tests::build_ends_with_shim_build`.
  - `shortcuts::tests::terminal_puts_bin_first_when_shims_ready`.
- [ ] **Step 2:** They fail.
- [ ] **Step 3: Implement.** In `install.ps1`, after the Tauri build: `Run cargo @('build', '--release', '-p', 'locadev-shim')`.
- [ ] **Step 4:** Tests pass. On Linux, build the shim, put it as `bin/php` with a `shims.json` pointing at the system `php` (as `php_root/<minor>/php`), and check by hand from two folders: `php -r 'echo PHP_VERSION;'` runs, `echo $?` follows `php -r 'exit(3);'`, Ctrl+C reaches a `php -r 'sleep(30);'`.
- [ ] **Step 5: Commit** "shims: php and node in bin follow the site's PHP".

### Task 5: PATH switch and detection (core)

**Files:**
- Create: `crates/core/src/pathswitch.rs`
- Modify: `crates/core/src/lib.rs`, `crates/core/src/config.rs` (`Settings::path_switch`)

**Interfaces:**
- Produces:
  - `pub fn split(path: &str) -> Vec<String>` (empty entries dropped); `pub fn same_dir(a: &str, b: &str) -> bool` (case-insensitive, trailing `\`/`/` ignored).
  - `pub fn expand(entry: &str, var: &dyn Fn(&str) -> Option<String>) -> String`: `%NAME%` → value; unknown names stay as written.
  - `#[derive(Serialize, Clone, Copy, PartialEq, Debug)] pub enum Tool { Php, Composer, Node }`; `pub fn tools_in(dir: &Path) -> Vec<Tool>` (`php.exe`; `composer.bat`, `composer.phar` or `composer`; `node.exe`); `pub fn others_in(dir: &Path) -> usize` (other `.exe`, `.bat`, `.cmd` files).
  - `#[derive(Serialize, Clone, Debug, PartialEq)] pub struct Found { pub entry: String, pub dir: PathBuf, pub tools: Vec<Tool>, pub system: bool, pub others: usize }`.
  - `pub fn scan(user: &[String], system: &[String], var: &dyn Fn(&str) -> Option<String>, own_root: &Path) -> Vec<Found>`: system entries first (they win), folders under `own_root` skipped.
  - `pub fn user_path_on(old: Option<&str>, bin: &str) -> String`: `bin` first, any other spelling of `bin` removed, every other entry kept as written.
  - `pub fn system_path_without(old: &str, remove: &[String]) -> String`: drops entries `same_dir` to one in `remove`, keeps the rest exactly.
  - `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] pub struct RegValue { pub value: Option<String>, pub expand: bool }`.
  - `#[derive(Serialize, Deserialize, …)] pub struct Snapshot { pub taken: u64, pub user: RegValue, pub system: RegValue, pub user_written: String }`.
  - `pub fn save_snapshot(dirs: &DataDirs, s: &Snapshot) -> Result<String>`: `path-backups\<taken>.json`, never overwriting (adds `-<n>`); returns the file name. `pub fn load_snapshot(dirs, name) -> Result<Snapshot>` (missing → error "the saved PATH (path-backups\<name>) is gone; nothing was changed").
  - `pub fn lost_on_restore(s: &Snapshot, current_user: &str, bin: &str) -> Vec<String>`: entries in `current_user` that are in neither `s.user` nor `bin`.
  - `Settings::path_switch: Option<PathSwitch>` with `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)] pub struct PathSwitch { pub snapshot: String, pub system_changed: bool }` (`#[serde(default)]` keeps old configs loading).

- [ ] **Step 1: Write the failing tests:** `expand_known_and_unknown`, `user_on_puts_bin_first_once` (bin already third, written `…\BIN\`), `user_on_from_missing_value`, `system_without_keeps_others_exactly` (including an empty entry and `%SystemRoot%\system32`), `scan_marks_tools_and_skips_own_folder` (temp dirs with `php.exe`, `node.exe`, `composer.bat`, plus `git.exe` counted in `others`), `snapshot_never_overwritten`, `missing_snapshot_is_a_clear_error`, `lost_on_restore_lists_new_entries`, `old_config_without_path_switch_loads`.
- [ ] **Step 2:** They fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Tests pass.
- [ ] **Step 5: Commit** "PATH switch: values, conflicts and snapshots (core)".

### Task 6: PATH switch on Windows, and the elevated helper's PATH modes (app, Opus)

**Files:**
- Create: `src-tauri/src/sys/env_path.rs`, `src-tauri/src/path_helper.rs`, `src-tauri/src/pathcmd.rs`
- Modify: `src-tauri/Cargo.toml` (`winreg`), `src-tauri/src/sys/mod.rs`, `src-tauri/src/sys/elevate.rs` (one `run_helper(params, explain)`; `run_hosts_sync` uses it), `src-tauri/src/main.rs` (route `--path-system-on`, `--path-system-restore`), `src-tauri/src/lib.rs` (commands)

**Interfaces:**
- Consumes: Tasks 4–5.
- Produces:
  - `sys::env_path` (Windows; on other systems every function returns `Err("only on Windows")`):
    - `read_user() / read_system() -> io::Result<RegValue>` (`HKCU\Environment\Path`, `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment\Path`; `REG_EXPAND_SZ` → `expand: true`; missing → `value: None`).
    - `write_user(&RegValue)`, `write_system(&RegValue)` (`None` deletes the value; type from `expand`).
    - `fn kind(expand: bool) -> RegType` — unit-tested mapping.
    - `backup_exists()`, `save_system_backup(&RegValue)`, `take_system_backup() -> io::Result<Option<RegValue>>` under `HKLM\SOFTWARE\locaDev`, values `SystemPath` and `SystemPathExpand` (DWORD). `take` reads then deletes.
    - `broadcast()`: `SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, "Environment", SMTO_ABORTIFHUNG, 5000)` with `// SAFETY:`.
  - `path_helper::main(mode: &str) -> i32`, exit codes `0`, `2` bad mode, `3` registry, `4` no backup to restore; `explain(code)`.
    - `--path-system-on`: if no backup exists, save the current system PATH; compute removals with `pathswitch::scan(&[], &system, <its own environment>, Path::new(""))` (locaDev never puts its own folders on the system PATH, so nothing needs skipping) and write `system_path_without`; broadcast. It reads no file and no argument.
    - `--path-system-restore`: `take_system_backup`, write it back, broadcast; `4` when there is none.
  - `elevate::run_helper(params: &'static str, explain: fn(i32) -> &'static str) -> HostsSync` (fixed parameter strings only).
  - Commands in `pathcmd.rs`:
    - `path_status() -> PathStatus { on: bool, system_changed: bool, shims_ready: bool, can_build_shims: bool, found: Vec<FoundView>, shadowed: Vec<String>, system_conflicts: Vec<Found>, lost_on_restore: Vec<String>, error: Option<String> }`, `FoundView { found: Found, version: Option<String> }` (`php.exe -n -v` first line, `node.exe -v`, 5 s limit each; Composer shows no version).
    - `path_switch_on()`: refuses unless `shims::ready`; when already on, does nothing; else snapshot (user + system), `write_user(user_path_on(..))`, save `path_switch`, broadcast.
    - `path_fix_system()`: `run_helper("--path-system-on", ..)`; on `Done` sets `system_changed`.
    - `path_restore()`: loads the snapshot (missing → error, nothing changed); writes the user value back exactly; if `system_changed`, `run_helper("--path-system-restore", ..)` — declined → the user PATH is restored, the message says the system PATH is still changed and the switch stays "system changed"; clears `path_switch` only when both are back; broadcast.

- [ ] **Step 1: Write the failing tests:** `path_helper::tests::bad_mode_is_exit_2`, `explain_names_each_code`; `env_path::tests::kind_follows_expand` (Windows-only `#[cfg(windows)]`); `pathcmd::tests::restore_without_snapshot_changes_nothing` and `switch_on_twice_keeps_first_snapshot` against a fake `trait PathStore { fn read_user(..); fn write_user(..); fn read_system(..) }` that `pathcmd` uses (the real one is `env_path`).
- [ ] **Step 2:** They fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Tests pass; `cargo check -p locadev --target x86_64-pc-windows-msvc` passes.
- [ ] **Step 5: Commit** "PATH switch and Restore: user PATH, and the system PATH through the helper".

### Task 7: The PHP page and the site's PHP picker (UI, Opus, `frontend-design`)

**Files:**
- Create: `frontend/src/routes/php/+page.svelte`, `frontend/src/lib/php.ts`, `frontend/src/lib/php/VersionRow.svelte`, `frontend/src/lib/php/IniCard.svelte`, `frontend/src/lib/php/PathCard.svelte`, `frontend/tests/unit/php.test.ts`
- Modify: `frontend/src/lib/api.ts`, `frontend/src/lib/nav.ts` (PHP under Tools, after Mail; icon `@lucide/svelte/icons/code-xml`), `frontend/tests/unit/nav.test.ts`, `frontend/src/routes/site/+page.svelte` (PHP picker), `frontend/src/routes/settings/+page.svelte` (drop "(more versions come later)", link "Change on the PHP page")

**Interfaces:**
- Consumes: Tasks 3, 4 and 6 commands.
- Produces (`php.ts`, pure): `sizeOk(v: string, allowMinusOne: boolean): boolean` (same rules as `validate`), `removeBlock(v: PhpVersion): string | null`, `updateBlock(v: PhpVersion): string | null` (same texts as core, so the button's tooltip explains), `toolLabel(f: FoundView): string` ("PHP 8.2.12 in C:\php · system PATH").

- [ ] **Step 1: Write the failing tests** in `php.test.ts` for the four helpers, and in `nav.test.ts` that PHP is in Tools after Mail.
- [ ] **Step 2:** They fail.
- [ ] **Step 3: Implement the page:**
  - **Versions card:** a row per installed version: version, "Default" badge or **Make default**, "Used by shop, blog", **Update to 8.4.16** when offered, **Remove** (disabled with the reason). Below: a select of available versions and **Install**, with a `ProgressBar` from `php-progress`. `list_error` shows as a warning line under the card ("Can't reach PHP's list: …"), not an error state.
  - **Settings card** for a chosen version (select at the top, default first): Memory limit, Upload size, Max execution time with **Save** (inline validation from `sizeOk`); the extensions as a two-column list of switches; **Edit php.ini**; **Restart PHP 8.4** when running. A refused change shows PHP's line in an `Alert`.
  - **Tools on PATH card:** what was found (`toolLabel`), then the switch: off → **Put locaDev's tools first**; on → "locaDev's PHP, Composer and Node come first" with **Restore**. System conflicts → an `Alert` listing each folder ("also holds 34 other programs") and **Also fix the system PATH** (says Windows will ask). Restore's confirm `Modal` lists `lost_on_restore` when not empty. After a change: "Restart open terminals and PhpStorm to see it." Without shims: "Build PATH tools" (log in a `pre` like Settings' update log) or "run install.ps1 once" when it can't build.
  - States: skeletons while loading; `EmptyState` with **Try again** on error; "No PHP installed yet" linking to Sites' Set up.
  - **Site page:** a PHP `<select>` (installed versions) in the details; changing it calls `set_site_php`; a site that is on shows "Restarting…" until done; errors in an `Alert`.
- [ ] **Step 4:** Tests and the full pre-commit list pass. Under Xvfb, with a fake data folder (two PHP versions as folders with `php.ini` and `ext\php_*.dll` stub files), screenshot the PHP page in light and dark, and the site page's picker.
- [ ] **Step 5: Commit** "PHP page: versions, php.ini, extensions, tools on PATH; per-site PHP".

### Task 8: Spec, review, rulings, handoff

- [ ] **Step 1: Spec.** Check §6.14 and §12 match what was built; correct them where a ruling changed a call.
- [ ] **Step 2: Whole-branch review** (`superpowers:requesting-code-review`, Opus) with the Review Focus, and a security look at Tasks 4 and 6 (the shim runs programs; the helper writes `HKLM`). One fix pass, each fix with a test that failed first.
- [ ] **Step 3: Write `docs/superpowers/plans/2026-12-18-m5a-rulings.md`** in the M4 format.
- [ ] **Step 4: Update the handoff** to "M5a done, M5b next", with the owner's checks on the PC:
  - After the update, the PHP page shows 8.4 as default and offers **Build PATH tools** once: this first update ran the old version's build steps, which don't build the shim. Press it (1–2 minutes). Later updates build it themselves.
  - Install PHP 8.3; give a site 8.3 on its details page; `php -v` in its Open terminal here says 8.3, in another folder 8.4.
  - Turn `intl` off and on; set Memory limit to 1G; `php -i | findstr memory_limit` in the site's terminal shows 1G. Add a broken `extension=nope` with Edit php.ini, then toggle any extension: locaDev refuses and shows PHP's line.
  - Update/Remove of 8.3 while the site is on: refused, naming the site.
  - PATH: with an existing PHP (XAMPP or `C:\php`) on PATH, the page lists it. Put locaDev's tools first; a **new** terminal's `where php` shows `…\locaDev\bin\php.exe` first. If the other PHP is on the system PATH: Also fix the system PATH (one UAC prompt). Restore: both PATHs are back exactly (compare with `path-backups\…json`).
- [ ] **Step 5: Verification** (`superpowers:verification-before-completion`): the full pre-commit list passes. Push the branch.
