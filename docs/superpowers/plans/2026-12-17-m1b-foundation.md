# M1b — locaDev foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Windows tray app (Tauri) with the vpsManager family look where you add a folder, it becomes `https://<name>.bas`, it is off by default and shows an "off" page with a Turn on button, turning it on serves it with the app's own PHP, and the app updates itself from every push to `main`.

**Architecture:** Cargo workspace with `crates/core` (all logic that can be tested on any OS: config, names, hosts block, nginx templates, PHP pools, desired-state planning, control-request checks, update metadata) and `src-tauri` (the Windows app: Tauri commands, tray, Job Object process supervisor, elevation, Credential Manager, local control server, updater). `frontend/` is SvelteKit (adapter-static) using `family-ui` (plan M1a). nginx + a pool of `php-cgi` workers serve sites; a managed block in the hosts file maps names to `127.0.0.1`.

**Tech Stack:** Rust 1.100.0 (toolchain file as vpsManager), Tauri 2 (+ plugins: `updater`, `dialog`, `opener`, `single-instance`), `windows` crate (Job Objects, ShellExecuteExW), `keyring`, `axum` + `tokio` (control server), `reqwest`, `zip`, `sha2`, `serde`/`serde_json`, `sysinfo` not needed yet. Frontend: SvelteKit 2, Svelte 5, TypeScript, Tailwind 4, `family-ui@v1.x`.

**Spec:** `docs/superpowers/specs/2026-12-17-locadev-design.md` (M1 = §10 item 1; details in §5.2, §5.3, §5.7, §6.1, §6.2, §6.6, §6.10, §6.11, §7). Depends on plan `2026-12-17-m1a-family-ui.md` being done (package tag `v1.0.0`).

## Global Constraints

- Windows 10/11 x64 only; installs **per user** (Tauri NSIS, `installMode: "currentUser"`), no admin to install.
- Data folder: `%LOCALAPPDATA%\locaDev\` with `bin\`, `tools\`, `data\`, `certs\`, `logs\`, `config.json`, `path-backups\` (§6.11). Nothing in the install folder that must survive an update.
- Domains: `<name>.bas`; hosts entries `127.0.0.1` only, inside `# locaDev start` … `# locaDev end`.
- Site names: folder name lower-cased; any char other than `a-z`, `0-9`, `-` → `-`; runs of `-` collapsed; leading/trailing `-` trimmed; empty → error; clash → ask for another name.
- **Every site starts off** when the app starts. Turning on/off never touches the hosts file.
- UAC prompt **only** when the hosts block changes (site added/removed/renamed).
- Every child process lives in one Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. Graceful stop first, tree kill after 5 s *(timeout: my call)*.
- nginx config is validated with `nginx -t` before reload; on failure the previous files are restored and the error shown.
- `php-cgi`: 4 workers per PHP version, `PHP_FCGI_MAX_REQUESTS=0`; pool runs only while a site using it is on.
- Everything listens on `127.0.0.1`. Never build shell command strings (`std::process::Command` with args).
- Laravel sites: web root = `<folder>\public` if it exists, else the folder.
- Closing the window hides it to the tray; **Quit** in the tray stops everything and exits; one-time notice on first close.
- Version `0.1.<GitHub run number>`; release tag `build-<run number>`.
- GitHub token: read-only, stored in Windows Credential Manager (service `locaDev`, user `github-token`), never logged or shown again.
- Before every commit: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cd frontend && npm run check && npm run build && npm test`.
- UI: family-ui components and tokens only; every screen has empty, loading and error states.

## Review Focus

1. **Folder names that make bad host names** ("My Shop!", "ÄPP", "---", a name that already exists, a folder on another drive with spaces in the path) → clear name or a question, never a broken vhost. Test in Task 2 (`site_name_from_folder`) and Task 5 (paths with spaces quoted in nginx).
2. **Ports 80/443 already taken** (IIS, Skype, another dev tool) → the setup and start say which port and, if known, which program; nothing half-started. Test in Task 6 (`check_ports` reports busy ports) and Task 9 (setup shows it).
3. **The owner declines the UAC prompt** → the site is not added (config unchanged), a plain message explains why. Test in Task 7 (`add_site` rolls back when the hosts sync returns `Declined`).
4. **The app crashes or is killed** → no nginx/php-cgi left running. Task 6 verifies with a manual check on Windows (kill the app in Task Manager, then `tasklist` shows no `nginx.exe`/`php-cgi.exe` from the data folder).
5. **A hosts file with CRLF line endings, other tools' entries, or no trailing newline** → only the managed block changes, everything else byte-identical. Test in Task 3.

---

### Task 1: Workspace, app shell and CI

**Files:**
- Create: `Cargo.toml` (workspace: `crates/core`, `src-tauri`), `rust-toolchain.toml` (`1.100.0`, rustfmt, clippy), `.gitignore`, `README.md`, `CLAUDE.md` (owner notes, workflow and model policy copied from vpsManager's, adapted: Windows target, locaDev paths)
- Create: `crates/core/Cargo.toml`, `crates/core/src/lib.rs`
- Create: `src-tauri/` via `npm create tauri-app` equivalent: `Cargo.toml`, `tauri.conf.json` (identifier `nl.basaalders.locadev` *(my call)*, productName `locaDev`, `frontendDist: ../frontend/build`, `bundle.windows.nsis.installMode: currentUser`), `src/main.rs`, `src/lib.rs`, `capabilities/default.json`, `icons/`
- Create: `frontend/` SvelteKit (adapter-static, `fallback: 'index.html'`, `ssr = false`), `family-ui` dependency, `src/app.css` importing `family-ui/styles.css` and IBM Plex, `src/routes/+layout.svelte` with a left sidebar (Sites, Settings) built from family-ui classes and `appearance.start()` using `createAppearance({ key: 'locadev-appearance', storage: localStorageAdapter, registry })` with the six built-in themes, the five Looks' surfaces, and locaDev's own (for now single) layouts.
- Create: `.github/workflows/ci.yml` — `windows-latest`; git `insteadOf` with `secrets.FAMILY_UI_TOKEN` (as M1a Task 5); cargo fmt/clippy/test; frontend `npm ci`, check, build, test.

- [ ] **Step 1:** Create the files. `cargo test` and `npm run check && npm run build` → PASS.
- [ ] **Step 2:** `cargo tauri build --debug` on CI compiles (run as a CI step only on Windows).
- [ ] **Step 3:** Ask the owner to add `FAMILY_UI_TOKEN` to the locaDev repo secrets. Push; CI → green.
- [ ] **Step 4:** Commit `workspace, empty app shell and CI`.

### Task 2: Config, data folders and site names

**Files:**
- Create: `crates/core/src/config.rs`, `crates/core/src/paths.rs`, `crates/core/src/names.rs`
- Test: inline `#[cfg(test)]` modules

**Interfaces:**
- Produces:
  - `pub struct Site { pub name: String, pub path: PathBuf, pub php: String, pub token: String }` (token: 32 random hex chars, for the off page, §7)
  - `pub struct Settings { pub default_php: String, pub projects_dir: PathBuf, pub control_port: u16 /* default 47801, my call */, pub tray_notice_shown: bool }`
  - `pub struct Config { pub sites: Vec<Site>, pub settings: Settings }` with `Config::load(path: &Path) -> Result<Config>` (missing file → default), `Config::save(&self, path: &Path) -> Result<()>` (write to `config.json.tmp`, then rename), `Config::site(&self, name: &str) -> Option<&Site>`
  - `pub fn site_name_from_folder(folder: &str) -> Result<String, NameError>`; `pub enum NameError { Empty, Taken(String) }` via `pub fn unique_name(cfg: &Config, wanted: &str) -> Result<String, NameError>`
  - `pub struct DataDirs { pub root: PathBuf }` with `bin() tools() data() certs() logs() config_file() path_backups() nginx_prefix() nginx_sites() php(version: &str) -> PathBuf`; `DataDirs::from_env()` uses `%LOCALAPPDATA%\locaDev`.

- [ ] **Step 1: Failing tests**
```rust
#[test] fn name_lowercases_and_replaces() { assert_eq!(site_name_from_folder("My Shop!").unwrap(), "my-shop"); }
#[test] fn name_collapses_and_trims() { assert_eq!(site_name_from_folder("--a__b--").unwrap(), "a-b"); }
#[test] fn name_non_ascii_becomes_dash() { assert_eq!(site_name_from_folder("Äpp").unwrap(), "pp"); }
#[test] fn name_empty_is_error() { assert!(matches!(site_name_from_folder("---"), Err(NameError::Empty))); }
#[test] fn taken_name_is_error() { /* cfg with site "shop" */ assert!(matches!(unique_name(&cfg, "shop"), Err(NameError::Taken(_)))); }
#[test] fn config_roundtrip_and_missing_file_is_default() { /* save then load equal; load of missing path == Config::default() */ }
```
- [ ] **Step 2:** `cargo test -p locadev-core` → FAIL. **Step 3:** Implement. **Step 4:** PASS. **Step 5:** Commit `config, data folders and site names`.

### Task 3: Hosts block

**Files:**
- Create: `crates/core/src/hosts.rs`

**Interfaces:**
- Produces: `pub fn render_block(names: &[String]) -> Vec<String>` (lines `127.0.0.1 <name>.bas`, sorted) and `pub fn update_hosts(current: &str, names: &[String]) -> String`.

- [ ] **Step 1: Failing tests**
```rust
#[test] fn adds_block_and_keeps_other_lines() // input "127.0.0.1 localhost\r\n" -> same line kept, block appended with CRLF
#[test] fn replaces_existing_block_only()     // other tool's lines before and after the block are byte-identical
#[test] fn empty_names_removes_block()        // no "# locaDev" lines remain
#[test] fn no_trailing_newline_input()        // "a b" -> "a b\r\n# locaDev start..." (uses CRLF when the file has no line ending at all, my call)
#[test] fn lf_file_stays_lf()
```
- [ ] **Step 2–4:** FAIL → implement → PASS. **Step 5:** Commit `hosts block`.

### Task 4: Tool downloads and first-run install

**Files:**
- Create: `crates/core/src/tools.rs`

**Interfaces:**
- Produces:
  - `pub struct ToolSpec { pub id: &'static str, pub version: String, pub url: String, pub sha256: Option<String>, pub kind: ToolKind }`, `pub enum ToolKind { Zip { strip_top_dir: bool }, Exe { file_name: &'static str } }`
  - `pub fn pinned_tools() -> Vec<ToolSpec>`: nginx `1.28.0` (`https://nginx.org/download/nginx-1.28.0.zip`), mkcert `v1.4.4` (`https://github.com/FiloSottile/mkcert/releases/download/v1.4.4/mkcert-v1.4.4-windows-amd64.exe`); sha256 pinned at implementation time by downloading each once.
  - `pub fn php_from_releases_json(json: &str, minor: &str) -> Result<ToolSpec>`: parses `https://windows.php.net/downloads/releases/releases.json`; picks the key under `minor` (e.g. `"8.4"`) that starts with `nts-` and ends with `-x64`; url = `https://windows.php.net/downloads/releases/` + `zip.path`; sha256 = `zip.sha256`.
  - `pub fn extract_zip(bytes: &[u8], dest: &Path, strip_top_dir: bool) -> Result<()>` — refuses entries that escape `dest` (zip-slip).
  - `pub fn verify_sha256(bytes: &[u8], expected: &str) -> Result<()>`
  - `pub fn php_ini(ext_dir: &Path, available: &[String]) -> String` — enables `curl fileinfo gd intl mbstring mysqli openssl pdo_mysql pdo_sqlite sqlite3 zip exif sodium` when `php_<ext>.dll` is in `available`; `memory_limit=512M`, `upload_max_filesize=128M`, `post_max_size=128M`, `max_execution_time=120`, `SMTP=127.0.0.1`, `smtp_port=1025` *(values: my call)*.

- [ ] **Step 1: Failing tests:** `php_pick_from_fixture` (fixture JSON with `"8.4": {"version":"8.4.15","nts-vs17-x64":{"zip":{"path":"php-8.4.15-nts-Win32-vs17-x64.zip","sha256":"ab…"}}}` → url and sha as expected), `php_unknown_minor_is_error`, `zip_strips_top_dir`, `zip_slip_refused` (entry `../evil.txt` → Err, nothing written outside), `sha_mismatch_is_error`, `php_ini_only_enables_present_dlls`.
- [ ] **Step 2–4:** FAIL → implement → PASS. **Step 5:** Commit `tool downloads`.

### Task 5: nginx configuration and PHP pools

**Files:**
- Create: `crates/core/src/nginx.rs`, `crates/core/src/php.rs`, `crates/core/templates/{main.conf,site-on.conf,site-off.conf,off.html}`

**Interfaces:**
- Produces:
  - `pub fn pool_ports(version: &str, workers: u16) -> Vec<u16>`: base `9000 + major*100 + minor*10` (8.4 → 9840..=9843).
  - `pub fn web_root(site_path: &Path) -> PathBuf` (`public` if it is a dir).
  - `pub struct SiteCtx { pub name: String, pub root: PathBuf, pub cert: PathBuf, pub key: PathBuf, pub php_ports: Vec<u16>, pub control_port: u16, pub token: String }`
  - `pub fn render_main(mime_types: &Path, sites_dir: &Path) -> String` (includes `sites/*.conf`, `server_names_hash_bucket_size 128`, `client_max_body_size 128m`, upstream definitions are per site file)
  - `pub fn render_site_on(s: &SiteCtx) -> String`: `80` redirects to `https`; `443 ssl` with `http2 on`; `try_files $uri $uri/ /index.php?$query_string`; `fastcgi_pass` to upstream `php_<name>` with all `php_ports`; `fastcgi_read_timeout 300`.
  - `pub fn render_site_off(s: &SiteCtx) -> String`: `443 ssl` serves the off page for every path except `/__locadev/turn-on`, which `proxy_pass`es to `http://127.0.0.1:<control_port>` with `X-Locadev-Site: <name>`.
  - `pub fn render_off_page(name: &str, token: &str) -> String` (app look: family-ui tokens inlined as CSS variables of the Pilot theme; button posts `fetch('/__locadev/turn-on', {method:'POST', headers:{'X-Locadev-Token': token}})`, then reloads).
  - All paths in configs use forward slashes and are double-quoted.

- [ ] **Step 1: Failing tests:** `pool_ports_84`, `web_root_prefers_public`, `site_on_has_https_and_upstream` (contains `server_name shop.bas;`, `listen 443 ssl;`, `server 127.0.0.1:9840;` … `9843`), `site_off_proxies_only_turn_on` (contains `location = /__locadev/turn-on`, no `fastcgi_pass`), `paths_with_spaces_are_quoted` (root `C:\My Projects\shop\public` → `root "C:/My Projects/shop/public";`), `off_page_escapes_name` (name `a<b` never appears unescaped).
- [ ] **Step 2–4:** FAIL → implement → PASS. **Step 5:** Commit `nginx templates and php pools`.

### Task 6: Process supervisor (Windows)

**Files:**
- Create: `crates/core/src/supervisor.rs` (OS-neutral state + `trait Spawner`), `src-tauri/src/sys/job.rs`, `src-tauri/src/sys/spawn.rs`, `crates/core/src/ports.rs`

**Interfaces:**
- Produces:
  - `pub struct ProcSpec { pub name: String, pub exe: PathBuf, pub args: Vec<String>, pub cwd: PathBuf, pub env: Vec<(String,String)>, pub log: PathBuf, pub graceful: Option<ProcSpecStop> }`, `pub struct ProcSpecStop { pub exe: PathBuf, pub args: Vec<String> }` (e.g. `nginx -s quit`)
  - `pub trait Spawner { fn spawn(&self, s: &ProcSpec) -> Result<u32>; fn alive(&self, pid: u32) -> bool; fn run(&self, exe: &Path, args: &[String]) -> Result<()>; fn kill_tree(&self, pid: u32) -> Result<()>; }`
  - `pub struct Supervisor<S: Spawner>` with `start(&mut self, s: ProcSpec) -> Result<()>` (no-op if already running), `stop(&mut self, name: &str) -> Result<()>` (graceful, wait up to 5 s polling `alive`, then `kill_tree`), `stop_all(&mut self)` (reverse start order), `status(&self) -> Vec<ProcStatus>`; `pub enum ProcState { Running { pid: u32 }, Stopped, Crashed { last_lines: Vec<String> } }`
  - Windows `JobSpawner`: one job created at app start with `KILL_ON_JOB_CLOSE`; `spawn` uses `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`, stdout/stderr to the log file, assigns the process to the job.
  - `pub fn check_ports(ports: &[u16]) -> Vec<u16>` (busy ones, by trying to bind `127.0.0.1:<port>`); Windows: `busy_port_owner(port) -> Option<String>` via `GetExtendedTcpTable` + process name *(nice-to-have; return None if not found)*.

- [ ] **Step 1: Failing tests (fake spawner):** `start_twice_spawns_once`, `stop_uses_graceful_then_kill_after_timeout` (fake whose process stays alive → `kill_tree` called), `stop_all_reverse_order`, `crashed_process_reports_last_log_lines` (fake `alive=false`, log file with 30 lines → last 20 returned), `check_ports_reports_busy` (bind a listener on a free port first).
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5 (Windows, owner check):** start nginx through the app, end `locaDev.exe` in Task Manager, `tasklist /fi "imagename eq nginx.exe"` → none.
- [ ] **Step 6:** Commit `process supervisor with job object`.

### Task 7: Sites: add, remove, on/off (desired-state planning + elevation)

**Files:**
- Create: `crates/core/src/plan.rs`, `src-tauri/src/sys/elevate.rs`, `src-tauri/src/sys/hosts.rs`, `src-tauri/src/sites.rs`, `src-tauri/src/certs.rs`

**Interfaces:**
- Consumes: Tasks 2–6.
- Produces:
  - `pub struct Desired { pub pools: BTreeSet<String> /* php versions */, pub on: BTreeSet<String> /* site names */ }`, `pub fn desired(cfg: &Config, on: &BTreeSet<String>) -> Desired`, `pub fn pool_changes(before: &Desired, after: &Desired) -> (Vec<String> /*start*/, Vec<String> /*stop*/)`
  - `elevate::run_hosts_sync() -> Result<HostsSync>`; `pub enum HostsSync { Done, Declined, Failed(String) }`. Re-runs `locaDev.exe --hosts-sync --data "<data root>"` with `ShellExecuteExW` verb `runas`, waits, reads the exit code. In that mode the exe reads `config.json` from `--data`, writes only the managed block (Task 3) and exits; no window.
  - `certs::ensure_ca(dirs)` (`mkcert -install` with `CAROOT=<data>\certs\ca`), `certs::ensure_site(dirs, name)` (`<name>.bas` + `*.<name>.bas` → `certs\<name>.pem`, `certs\<name>-key.pem`).
  - `sites::add(app, path) -> Result<Site>`: name from folder (ask on clash: returns `NameError::Taken` to the UI, which asks and calls again with `wanted`), cert, save config, render the **off** vhost, hosts sync; on `Declined`/`Failed` → remove the site from config and its files again, return the error. `sites::remove(app, name)`, `sites::set_on(app, name, on: bool)`: render on/off vhost, start/stop pools per `pool_changes`, `nginx -t` then `nginx -s reload`; on `nginx -t` failure restore the previous vhost file and return its output.

- [ ] **Step 1: Failing tests (core):** `desired_pools_only_for_on_sites`, `pool_changes_start_and_stop` (8.4 on → 8.3 on: start 8.3, stop 8.4), `two_sites_same_php_one_pool`.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5:** Test in `src-tauri` with a fake hosts sync returning `Declined`: `add_site_rolls_back_when_uac_declined` → config unchanged, no vhost file, no cert files.
- [ ] **Step 6:** Commit `sites add, remove and on/off`.

### Task 8: Control server for the off page

**Files:**
- Create: `crates/core/src/control.rs`, `src-tauri/src/control_server.rs`

**Interfaces:**
- Produces: `pub fn authorize(cfg: &Config, site_header: Option<&str>, origin: Option<&str>, token: Option<&str>) -> Option<String>` (returns the site name only if the site exists, `origin == "https://<name>.bas"`, and `token` equals the site's token, constant-time compare); the axum server on `127.0.0.1:<control_port>` has exactly one route `POST /__locadev/turn-on` → `sites::set_on(name, true)` → `204`; anything else `404`; unauthorized `403`.

- [ ] **Step 1: Failing tests:** `authorize_ok`, `wrong_origin_refused` (`https://evil.example`), `missing_token_refused`, `token_of_other_site_refused`, `unknown_site_refused`.
- [ ] **Step 2–4:** FAIL → implement → PASS. **Step 5:** Commit `control server for the off page`.

### Task 9: Window: first-run setup, Sites page, Settings, tray

**Files:**
- Create: `src-tauri/src/commands.rs`, `src-tauri/src/setup.rs`, `src-tauri/src/tray.rs`
- Create: `frontend/src/lib/api.ts` (typed wrappers of the commands), `frontend/src/routes/+page.svelte` (Sites), `frontend/src/routes/setup/+page.svelte`, `frontend/src/routes/settings/+page.svelte`, `frontend/src/lib/sites/SiteRow.svelte`
- Test: `frontend/tests/unit/sites.test.ts`

**Interfaces:**
- Consumes: Tasks 2–8.
- Produces Tauri commands (all `Result<T, String>` with plain-language errors):
  `setup_status() -> SetupStatus { needed: bool, busy_ports: Vec<PortInUse> }`, `run_setup()` (emits `setup-progress { step, done, total, bytes }`; downloads tools, PHP default `8.4`, writes nginx main conf, installs CA, starts nginx), `list_sites() -> Vec<SiteView { name, url, path, php, on, state }>`, `add_site(path: String, wanted: Option<String>)`, `remove_site(name)`, `set_site_on(name, on: bool)`, `open_site(name)` (opener plugin, `https://<name>.bas`), `open_folder(name)`, `get_settings()`, `save_github_token(token: String)`.

- [ ] **Step 1:** Sites page = mockup A (list): header **Add folder** (dialog plugin, pick directory; also drag-and-drop on the window) and New Laravel site (disabled, "coming in M2"); rows with switch, `https://<name>.bas`, folder, PHP, Open, remove (confirm). Empty state "No sites yet" with Add folder. Name clash → modal asking for another name (pre-filled `<name>-2`). Switch shows a spinner while busy; errors in a toast with the message from Rust.
- [ ] **Step 2:** Setup page shown when `setup_status().needed`: steps with progress bars; busy ports listed with their owner and "Try again".
- [ ] **Step 3:** Settings page: GitHub token field (password input, Save; shows "Saved" afterwards, never the token), default PHP (read-only in M1), data folder path, version.
- [ ] **Step 4:** Tray: close → hide window (first time: notification "locaDev is still running in the tray"); menu: Open, sites that are on (click = turn off), Turn everything off, Quit (stop_all, then exit). `single-instance` plugin focuses the running window.
- [ ] **Step 5: Tests (vitest):** `sites view shows off by default`, `name clash opens the rename prompt with suggestion "shop-2"` (mocked `invoke`), `error toast shows Rust message`.
- [ ] **Step 6:** `npm run check && npm test` → PASS. Commit `setup, sites page, settings and tray`.

### Task 10: Self-update and release pipeline

**Files:**
- Create: `.github/workflows/release.yml`, `src-tauri/src/update.rs`, `crates/core/src/update.rs`
- Modify: `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`, `bundle.createUpdaterArtifacts: true`), `frontend/src/routes/settings/+page.svelte` and the sidebar (update badge)

**Interfaces:**
- Produces:
  - `pub fn latest_json_asset_url(release_json: &str) -> Option<String>` (the `url` — API url, not `browser_download_url` — of the asset named `latest.json`)
  - `pub fn notes_from_subjects(subjects: &[String]) -> String` (one `- subject` per line, at most 20, then `- and N more`)
  - Commands: `check_update() -> Option<UpdateInfo { version, notes }>`, `install_update()` (emits `update-progress`; stops all, installs, restarts; remembers the sites that were on in `config.json` → turned back on after the restart, then forgotten).
- Algorithm (release.yml, on push to `main`):
  1. Version `0.1.${{ github.run_number }}` written into `tauri.conf.json` and `src-tauri/Cargo.toml`.
  2. Build with `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets.
  3. `gh api` create release `build-<run>` (not a pre-release), upload the NSIS installer and its `.sig`.
  4. Read the installer's asset **API** url from the upload response; notes = `git log --format=%s <previous build tag>..HEAD`.
  5. Write and upload `latest.json`: `{ "version", "notes", "pub_date", "platforms": { "windows-x86_64": { "signature": <.sig contents>, "url": <installer asset API url> } } }`.
- App check (hourly and on start, only when a token is saved): `GET https://api.github.com/repos/BasAalders/locaDev/releases/latest` with `Authorization: Bearer <token>` → `latest_json_asset_url` → Tauri updater with that endpoint and headers `Authorization: Bearer <token>`, `Accept: application/octet-stream`.

- [ ] **Step 1: Failing tests:** `picks_api_url_of_latest_json` (fixture release JSON with two assets), `no_latest_json_is_none`, `notes_cap_at_20`.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5:** Owner generates the updater key on their PC (`npx @tauri-apps/cli signer generate -w %USERPROFILE%\.tauri\locadev.key`), adds the two secrets, and sends the **public** key, which goes into `tauri.conf.json`.
- [ ] **Step 6:** Push to `main` twice (second with a visible change, e.g. version shown in Settings); owner installs build 1, presses Update, sees build 2's notes and version after the restart. (Owner check.)
- [ ] **Step 7:** Commit `self-update from GitHub releases`.

### Task 11: Milestone check

- [ ] **Step 1:** Fresh Windows user profile (or after deleting `%LOCALAPPDATA%\locaDev`): install build, setup runs, add a folder with an `index.php` → one UAC prompt → `https://<name>.bas` shows the off page with a padlock, Turn on → the PHP page; add a Laravel project → its welcome page loads from `public/`. (Owner check.)
- [ ] **Step 2:** Close window → still in tray; Quit → `tasklist` shows no `nginx.exe` / `php-cgi.exe`. (Owner check.)
- [ ] **Step 3:** `superpowers:requesting-code-review` on the whole branch, then `superpowers:verification-before-completion`.
