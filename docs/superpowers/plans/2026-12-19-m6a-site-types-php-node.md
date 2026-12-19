# M6a — Site types, plain PHP, Node sites: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every site has a type (Laravel, PHP, WordPress, Node). Plain PHP sites can start MariaDB. Node sites run `npm run dev` behind nginx at `https://<name>.bas`. A **New site** chooser makes Laravel sites or new Node apps (Next.js, Nuxt, Vite + React/Vue/Svelte).

**Architecture:** `Site` gains `kind`, `mariadb` and `port`, stored in `config.json`. The kind is detected when a site is added, or once for pre-M6 sites. `project::inspect` takes the whole `Site`, so the dev processes and services follow the kind. `nginx::SiteCtx` gains a `Serve` (PHP or Node proxy) and `render_site_on` picks the template. The New site job (today Laravel-only) runs a `NewRequest` enum: Laravel as today, plus Node. The Job, gate, progress page, Cancel, Delete folder and Add anyway are reused.

**Tech Stack:** Rust (crates/core, src-tauri / Tauri 2), SvelteKit + Svelte 5 runes + TS + Tailwind 4 + family-ui, vitest.

**Spec:** `docs/superpowers/specs/2026-12-19-m6-other-project-types-design.md` (sections "Site types", "Plain PHP", "Node sites", "New Node app"). Main spec: `docs/superpowers/specs/2026-12-17-locadev-design.md`.

## Global Constraints

- Everything listens on `127.0.0.1` only. Node dev servers are given `HOST=127.0.0.1` and host flags of `127.0.0.1`.
- Never build shell command strings: `std::process::Command` with argument lists (`ProcSpec`/`Cmd`).
- Every nginx change is checked with `nginx -t` and rolled back on failure (the existing `set_on` path).
- Every child process lives in the app's Job Object (the supervisor / `run_to_end`, as today).
- Existing project files are read, never written (main spec §3). New Node app writes only inside the folder it creates.
- Create commands and `npm run dev` run with the app's own Node only (`Program::Npm`/`Program::Npx`).
- A pre-M6 `config.json` loads: missing `kind` is detected once on start, then saved.
- Kinds serialize as `"laravel" | "php" | "wordpress" | "node"`.
- Node ports: 3100–3199, the first free one, stored on the site.
- Detection order (first match wins): `artisan` → Laravel; `wp-config.php` or `wp-load.php` in the folder → WordPress; `package.json` with a `dev` script, no `composer.json` and no `index.php` → Node; else PHP.
- Share is refused for Node and WordPress sites with this text: `Share to phone is not available for Node and WordPress sites yet.`
- The `.env` switch (Use locaDev's services) is for Laravel sites only.
- In M6a a WordPress site runs as a PHP site with MariaDB always on. Its own nginx rules and `wp-config.php` database come in M6b.
- Before each commit: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo check -p locadev --target x86_64-pc-windows-msvc`, and in `frontend/`: `npm run check && npm run build && npm test`.

## Review Focus

1. **A site turned on as Node with no `node_modules`**: the owner expects the "starting" page plus a clear start error and the Install button, not a hang. Pinned by `node_site_without_node_modules_reports_and_shows_install` (Task 4).
2. **Changing the type of a site that is on, or one whose `.env` switch is on**: an on site restarts as the new type. A Laravel site whose `.env` switch is on refuses to change type until the switch is off, so its `.env` is never left pointed at locaDev. Pinned in Task 5.
3. **Two Node sites wanting the same port**, or the stored port taken by another program: the second gets the next free port, and the new port is saved and shown. Pinned by `node_port_moves_when_taken_and_skips_other_sites` (Task 3).
4. **A create command that asks a question** (stdin closed) or a folder name with spaces: the job fails with the command's output and keeps the Delete folder / Add anyway choices, never hangs. Pinned by `node_create_runs_with_closed_stdin_and_folder_as_one_arg` (Task 7).
5. **A pre-M6 config** whose site folder is missing at start: detection must not fail start. A missing folder detects as PHP, is saved, and the owner can change it. Pinned by `start_detects_kinds_once_and_saves` (Task 1).

---

### Task 1: Site kind in config and detection

**Files:**
- Modify: `crates/core/src/config.rs`, `crates/core/src/project.rs`, `crates/core/src/sites.rs` (`start`, `prepare`, `add_new`)
- Test: in-file `#[cfg(test)]` modules

**Interfaces:**
- Produces:
  - `pub enum SiteKind { Laravel, Php, WordPress, Node }` in `config.rs`: `Serialize/Deserialize`, `#[serde(rename_all = "lowercase")]`, `Copy, Eq, Hash, Debug`, and `pub fn label(self) -> &'static str` returning "Laravel", "PHP", "WordPress", "Node".
  - `Site` fields: `#[serde(default, skip_serializing_if = "Option::is_none")] pub kind: Option<SiteKind>`, `#[serde(default, skip_serializing_if = "std::ops::Not::not")] pub mariadb: bool`, `#[serde(default, skip_serializing_if = "Option::is_none")] pub port: Option<u16>`.
  - `impl Site { pub fn kind(&self) -> SiteKind }` returns `kind.unwrap_or(SiteKind::Php)`.
  - `Site::new(name, path, php)` is unchanged; it gives `kind: None, mariadb: false, port: None`.
  - `pub fn detect_kind(path: &Path) -> SiteKind` in `project.rs`.
  - `Sites::add_new(&mut self, folder: &Path, name: &str, php: &str, kind: SiteKind) -> Result<Site, SiteError>` (new parameter).

- [ ] **Step 1: Write the failing tests**
  - `config.rs`, `pre_m6_site_loads_without_kind`: JSON `{"sites":[{"name":"a","path":"C:/a","php":"8.4","token":"t"}]}` loads with `kind == None`, `mariadb == false`, `port == None`. Saving it again writes no `"kind"`, `"mariadb"` or `"port"` key.
  - `config.rs`, `kind_roundtrips_lowercase`: `serde_json::to_string(&SiteKind::WordPress) == "\"wordpress\""`.
  - `project.rs`, `detect_kind_follows_the_spec_order`, a table over temp folders:
    - `artisan` + `wp-config.php` → Laravel
    - `wp-load.php` → WordPress
    - `package.json` `{"scripts":{"dev":"vite"}}` alone → Node
    - the same plus `index.php` → Php
    - the same plus `composer.json` → Php
    - `package.json` without `dev` → Php
    - empty → Php
    - `wp-config.php` only in a subfolder `site/` → Php
  - `sites.rs`, `start_detects_kinds_once_and_saves`:
    - Config with two kind-less sites: one folder has `artisan`, the other folder does not exist.
    - After `Sites::start`, the saved `config.json` has `"kind": "laravel"` and `"kind": "php"`.
    - A second `start` makes no change, and the file's mtime/text is unchanged.
  - `sites.rs`, `add_sets_the_detected_kind`: adding a folder with `package.json` dev gives `kind == Some(Node)`.

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test -p locadev-core detect_kind pre_m6 kind_roundtrips start_detects add_sets_the`
Expected: compile errors (no `SiteKind`, no `detect_kind`).

- [ ] **Step 3: Implement**
  - `detect_kind`: `index.php` and `composer.json` are checked only in the folder itself. A `package.json` that doesn't parse counts as "no dev script".
  - `Sites::start`: after loading, set `kind = Some(detect_kind(&site.path))` for every site with `None`. If any changed, call `self.save()`. A save error is returned like a load error.
  - `prepare`: set `site.kind = Some(detect_kind(folder))`.
  - `add_new` passes its `kind` through, overriding detection.
  - Update the one caller of `add_new` in `src-tauri/src/newsite.rs` (`add_site`) to pass `SiteKind::Laravel` for now (Task 7 generalises it).

- [ ] **Step 4: Run the tests and see them pass**

Run: `cargo test -p locadev-core`
Expected: all pass.

- [ ] **Step 5: Commit** — `git commit -m "Site kinds: stored in config, detected on add and once for old sites"`

---

### Task 2: What each kind runs (inspect, desired)

**Files:**
- Modify: `crates/core/src/project.rs`, `crates/core/src/devscript.rs`, `crates/core/src/plan.rs`, `crates/core/src/sites.rs` (`finish_on`), `src-tauri/src/commands.rs` (3 callers of `inspect`)
- Test: in-file tests

**Interfaces:**
- Consumes: `SiteKind`, `Site::kind()` (Task 1).
- Produces:
  - `pub fn inspect(site: &Site) -> SiteInfo`. It replaces `inspect(path)`; callers pass the site.
  - `SiteInfo` gains `pub framework: Option<Framework>` (Node sites only).
  - `DevProc` gains `pub env: Vec<(String, String)>` (empty for every existing proc). `dev_spec` appends it after its own env.
  - `pub enum Framework { Next, Nuxt, Vite, Unknown }` in `devscript.rs`, with `pub fn framework(package_json: &str) -> Framework`.
  - `pub fn node_dev_proc(site: &Site, port: u16, fw: Framework) -> DevProc` in `devscript.rs`.

- [ ] **Step 1: Write the failing tests**
  - `project.rs`, `each_kind_runs_its_own_processes`:
    - Laravel folder (artisan + composer dev + package dev): procs as today.
    - The same folder with `kind = Php`: no procs, `dev.skipped` empty.
    - `kind = WordPress`: no procs, `needs.services == {MariaDb}`, `needs.db == None`.
    - `kind = Node` with `port = Some(3100)`: one proc named `dev`, `Program::Npm`.
  - `project.rs`, `php_site_mariadb_switch_only_without_env`:
    - Php kind, no `.env`, `mariadb: true` → services `{MariaDb}`, `db None`.
    - The same with `mariadb: false` → none.
    - A `.env` with `DB_CONNECTION=mysql` → as Laravel (db from `.env`), whatever the switch says.
  - `devscript.rs`, `framework_from_dependencies`:
    - `{"dependencies":{"next":"16"}}` → Next
    - `nuxt` in `devDependencies` → Nuxt
    - `vite` in `devDependencies` → Vite
    - `next` and `vite` → Next
    - nothing → Unknown
    - invalid JSON → Unknown
  - `devscript.rs`, `node_dev_proc_sets_port_host_and_flags`, `name == "dev"`, `program == Npm`:
    - Vite: args `["run","dev","--","--port","3100","--strictPort","--host","127.0.0.1"]`
    - Next: `["run","dev","--","-p","3100","-H","127.0.0.1"]`
    - Nuxt: `["run","dev","--","--port","3100","--host","127.0.0.1"]`
    - Unknown: `["run","dev"]`
    - `env` holds `("PORT","3100")`, `("HOST","127.0.0.1")` and `("__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS","shop.bas")` for every framework.
  - `devscript.rs`, `dev_spec_adds_the_procs_own_env`: a proc with `env [("PORT","3100")]` gives a `ProcSpec.env` containing it, after `PATH`.
  - `plan.rs`, `node_sites_need_no_php_pool`: an on Node site adds nothing to `pools`. An on Php site adds its version.

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test -p locadev-core each_kind php_site_mariadb framework_from node_dev_proc dev_spec_adds node_sites_need`
Expected: FAIL (compile).

- [ ] **Step 3: Implement**
  - `inspect(site)`: the `missing_*` flags are worked out as today for every kind.
    - Laravel: today's body.
    - Php: `needs` from `.env` when found, else `{MariaDb}` if `site.mariadb`. `dev` is empty.
    - WordPress: needs `{MariaDb}`, `db None` (M6b reads `wp-config.php`). `dev` is empty.
    - Node: needs from `.env` when found (as Laravel). `dev.procs = [node_dev_proc(site, site.port.unwrap_or(3100), fw)]` with `fw` from `package.json`. Set `framework`.
  - `plan::desired`: skip `pools.insert` when `site.kind() == Node`.
  - Each existing `DevProc { … }` literal gets `env: vec![]`.
  - Callers in `commands.rs` (`list_sites`, `site_details`, `site_output`) pass `site`.

- [ ] **Step 4: Run the tests and see them pass** — `cargo test -p locadev-core && cargo check -p locadev`

- [ ] **Step 5: Commit** — `git commit -m "Each site kind runs its own processes and services"`

---

### Task 3: Node ports

**Files:**
- Create: `crates/core/src/nodeport.rs` (register in `lib.rs`)
- Modify: `crates/core/src/sites.rs` (`set_on` for Node sites), `crates/core/src/ports.rs` (`port_list`)
- Test: in-file tests

**Interfaces:**
- Consumes: `Site.port`, `Effects::port_free(&self, u16) -> bool` (exists).
- Produces:
  - `pub const NODE_PORTS: std::ops::RangeInclusive<u16> = 3100..=3199;`
  - `pub fn pick_port(cfg: &Config, name: &str, free: impl Fn(u16) -> bool) -> Option<u16>`
  - `port_list(installed_php, control_port, sites: &[Site])`: the new third parameter adds `(port, "<name>.bas (Node)")` for each Node site with a port. Update the caller in `commands.rs::get_settings`. `owner` maps that label to `site:<name>:dev`.

- [ ] **Step 1: Write the failing tests**
  - `node_port_keeps_its_own_when_free`: a site with port 3105, everything free → `Some(3105)`.
  - `node_port_moves_when_taken_and_skips_other_sites`:
    - Site `a` has 3100 stored; `b` has none.
    - `free` = everything but 3101.
    - `pick_port(cfg, "b", free)` → `Some(3102)`: 3100 is `a`'s and 3101 is taken.
  - `node_port_none_when_all_taken` → `None`.
  - `sites.rs`, `turning_a_node_site_on_saves_its_port`: Node site, no port, the fake's `port_free` true. After `set_on(…, true)` the saved `config.json` has `port: 3100` (Task 4 adds the vhost check).
  - `sites.rs`, `node_site_with_no_free_port_does_not_turn_on`: the error text is `No free port between 3100 and 3199 for <name>.bas.` and the site stays off.
  - `ports.rs`, `list_has_node_sites`.

- [ ] **Step 2: Run and see them fail** — `cargo test -p locadev-core node_port turning_a_node node_site_with_no list_has_node`

- [ ] **Step 3: Implement**
  - `pick_port`: the site's stored port is kept if `free(p)` and no other site stores it. Otherwise it is the first `p` in `NODE_PORTS` not stored by another site and `free(p)`.
  - In `set_on(name, true)` for a Node site, before rendering: pick the port. If it differs from the stored one, set it on `self.cfg` and `save()`. Then build the ctx.

- [ ] **Step 4: Run and see them pass** — `cargo test -p locadev-core`

- [ ] **Step 5: Commit** — `git commit -m "Node sites get a stored port from 3100-3199"`

---

### Task 4: nginx for Node sites and the starting page

**Files:**
- Create: `crates/core/templates/site-node.conf`, `crates/core/templates/starting.html`
- Modify: `crates/core/src/nginx.rs`, `crates/core/src/sites.rs` (`ctx`, `write_off`/`set_on` write the starting page, `delete_files`)
- Test: in-file tests in `nginx.rs`, `sites.rs`

**Interfaces:**
- Consumes: `Site.port` (Task 3), `SiteKind`.
- Produces:
  - `pub enum Serve { Php, Node { port: u16 } }`
  - `SiteCtx` gains `pub serve: Serve` and `pub starting_page: PathBuf`.
  - `render_site_on(&SiteCtx)` picks `site-on.conf` for `Serve::Php` and `site-node.conf` for `Serve::Node`.
  - `pub fn render_starting_page(name: &str) -> String`.
  - `Sites::starting_page_file(&self, name) -> PathBuf` = `nginx_sites()/<name>.starting.html`.

- [ ] **Step 1: Write the failing tests**
  - `nginx.rs`, `site_node_proxies_with_websockets` (ctx with `Serve::Node{port:3100}`):
    - Contains `listen 127.0.0.1:443 ssl;`, `server_name shop.bas;`, `proxy_pass http://127.0.0.1:3100;`.
    - Contains `proxy_set_header Host $host;`, `proxy_set_header X-Forwarded-Proto https;`, `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;`.
    - Contains `proxy_http_version 1.1;`, `proxy_set_header Upgrade $http_upgrade;`, `proxy_set_header Connection $connection_upgrade;`.
    - Contains `proxy_read_timeout 3600;`, `error_page 502 504 =503 /__locadev/starting;`, and the quoted starting page path.
    - Has no `fastcgi_pass` and no `upstream php_`.
  - `nginx.rs`, `main_maps_connection_upgrade`: `render_main` contains `map $http_upgrade $connection_upgrade {`. The map goes in `main.conf`, once, not per site.
  - `nginx.rs`, `starting_page_refreshes_and_escapes`:
    - `render_starting_page("a<b")` contains `a&lt;b` and `http-equiv="refresh" content="2"`.
    - It has no `{{`.
    - It uses the off page's Pilot tokens (`--accent:#E7B54A`).
  - `sites.rs`, `node_vhost_uses_the_saved_port`: after turning on a Node site whose port moved to 3101, the vhost contains `proxy_pass http://127.0.0.1:3101;`.
  - `sites.rs`, `node_site_without_node_modules_reports_and_shows_install`:
    - Node site without `node_modules`, the fake `start_dev` returns `["dev: …"]`.
    - `set_on` is `Ok`, the site is on, `dev_errors[name]` is non-empty, and `inspect(site).missing_node_modules`.
  - `sites.rs`, `starting_page_written_and_removed_with_the_site`: after add, `<name>.starting.html` exists. After remove it does not.

- [ ] **Step 2: Run and see them fail** — `cargo test -p locadev-core site_node main_maps starting_page node_site_without node_vhost`

- [ ] **Step 3: Implement**
  - `site-node.conf`:
    - The same `:80` redirect server as `site-on.conf`.
    - A `:443` server with `location / { proxy_pass …; headers; proxy_buffering off; }`.
    - `location = /__locadev/starting { internal; default_type text/html; add_header Retry-After 2 always; alias {{starting_page}}; }`.
    - The `.(?!well-known)` deny block is not needed: the dev server decides.
  - `starting.html`: a copy of `off.html`'s look. "Starting {{name}}.bas…", one line "The dev server is starting. This page reloads by itself.", meta refresh 2.
  - `ctx()`: `serve` = `Node{port: site.port.unwrap_or(3100)}` for Node, else `Php`.
  - Write the starting page in `write_off` (every kind, cheap) and delete it in `delete_files`.

- [ ] **Step 4: Run and see them pass** — `cargo test -p locadev-core`

- [ ] **Step 5: Commit** — `git commit -m "nginx proxies Node sites, with a starting page"`

---

### Task 5: Change type, MariaDB switch, Share and .env switch rules

**Files:**
- Modify: `crates/core/src/sites.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs` (register commands), `src-tauri/src/share.rs` (`share_site` refusal)
- Test: in-file tests in `sites.rs`

**Interfaces:**
- Consumes: Tasks 1–4.
- Produces (core):
  - `Sites::set_kind(&mut self, name: &str, kind: SiteKind) -> Result<(), SiteError>`
  - `Sites::set_mariadb(&mut self, name: &str, on: bool) -> Result<(), SiteError>`
  - `pub fn share_allowed(kind: SiteKind) -> Result<(), String>` in `sites.rs`
- Produces (commands):
  - `set_site_kind(name: String, kind: SiteKind) -> Result<(), String>` and `set_site_mariadb(name: String, on: bool) -> Result<(), String>`, both via `with_sites`.
  - `SiteView` gains `kind: SiteKind`.
  - `SiteDetails` gains `kind: SiteKind`, `mariadb: bool`, `port: Option<u16>`, `framework: Option<String>` ("Next.js", "Nuxt", "Vite", "unknown"), `share_blocked: Option<String>`.

- [ ] **Step 1: Write the failing tests**
  - `set_kind_restarts_an_on_site_as_the_new_kind`:
    - Php site on → `set_kind(Node)`.
    - The fake saw `stop_pool` and `start_dev` with a `dev` proc.
    - The vhost proxies, and config says node.
  - `set_kind_refused_while_env_switch_on`: a Laravel site with the `.env` switch on (`envswitch::switch_on`) → `Err`. The text is `Turn off "Use locaDev's services" for <name>.bas first.` and the kind is unchanged.
  - `set_kind_rolls_back_when_save_fails`: make `config.json` a directory after start → `Err`, and the in-memory kind is unchanged.
  - `set_mariadb_restarts_an_on_php_site`: after `set_mariadb(true)`, `needs[name] == {MariaDb}` and the fake started MariaDB.
  - `env_switch_only_for_laravel`: `set_env_switch` on a Php site → `Err` `Use locaDev's services is for Laravel sites only.`
  - `share_refused_for_node_and_wordpress`: `begin_share` on a Node site → `Err` with exactly the Global Constraints text. On a Php site → `Ok`.

- [ ] **Step 2: Run and see them fail** — `cargo test -p locadev-core set_kind set_mariadb env_switch_only share_refused`

- [ ] **Step 3: Implement**
  - `set_kind` follows `set_php`'s pattern: off if on, change, save (roll back on error), on again if it was on.
  - `set_mariadb` follows the same pattern.
  - `begin_share` calls `share_allowed(site.kind())` first.
  - `set_env_switch` refuses non-Laravel sites before anything else.
  - Register the two commands in `lib.rs`.

- [ ] **Step 4: Run and see them pass** — `cargo test --workspace && cargo check -p locadev --target x86_64-pc-windows-msvc`

- [ ] **Step 5: Commit** — `git commit -m "Change type, MariaDB switch; Share and .env switch follow the kind"`

---

### Task 6: Sites and details pages show the kind

**Files:**
- Create: `frontend/src/lib/sites/KindBadge.svelte`, `frontend/src/lib/sites/kind.ts`
- Modify: `frontend/src/lib/api.ts`, `frontend/src/lib/sites/SiteRow.svelte`, `SiteCard.svelte`, `frontend/src/routes/+page.svelte` (Split list), `frontend/src/lib/sites/SiteDetails.svelte`
- Test: `frontend/tests/unit/kind.test.ts`

**Interfaces:**
- Consumes: commands `set_site_kind`, `set_site_mariadb`; the fields from Task 5.
- Produces:
  - `type SiteKind = 'laravel' | 'php' | 'wordpress' | 'node'`
  - `KIND_LABEL: Record<SiteKind, string>`
  - `kindOptions(): { value: SiteKind; label: string }[]` in spec order: Laravel, PHP, WordPress, Node.
  - `detailRows(d: Pick<SiteDetails,'kind'|'env_found'|'port'|'framework'>): { mariadbSwitch: boolean; envSwitch: boolean; portText: string | null; frameworkNote: string | null }` in `kind.ts`.
  - api: `setSiteKind(name, kind)`, `setSiteMariadb(name, on)`.

- [ ] **Step 1: Write the failing test** (`kind.test.ts`)
  - `detailRows({kind:'php', env_found:false, port:null, framework:null}).mariadbSwitch === true`
  - The same with `env_found: true` → `false`.
  - `envSwitch` is true only for `'laravel'`.
  - Node `{port:3100, framework:'Vite'}` → `portText === 'Port 3100'` and `frameworkNote === null`.
  - Node `framework:'unknown'` → `frameworkNote === 'locaDev passes PORT=3100 to npm run dev. If the page keeps saying "starting", set the port in the project\'s dev script.'`
  - `kindOptions().map(o => o.label)` equals `['Laravel','PHP','WordPress','Node']`.

- [ ] **Step 2: Run and see it fail** — `cd frontend && npx vitest run tests/unit/kind.test.ts`

- [ ] **Step 3: Implement**
  - `KindBadge`: a family-ui `Badge` with `KIND_LABEL[kind]`. It goes after the name in SiteRow, SiteCard and the Split list.
  - SiteDetails:
    - A **Type** `<select>` from `kindOptions()`. It calls `setSiteKind` and reloads, with errors in the page's existing error Alert.
    - The **Start MariaDB with this site** switch when `mariadbSwitch`.
    - `EnvSwitchCard` only when `envSwitch`.
    - The port and framework note line for Node.
    - The Share button disabled with `title={share_blocked}` and the reason shown under it when `share_blocked`.
  - Loading and error states use the page's existing ones.

- [ ] **Step 4: Run and see it pass** — `cd frontend && npm run check && npm test`

- [ ] **Step 5: Screenshot check**: render Sites (List, Cards, Split) and a Node site's details with mocked data in the existing screenshot harness. Look at them at 1×, then fix overflow.

- [ ] **Step 6: Commit** — `git commit -m "Sites show their type; details page has Type, MariaDB switch, Node port"`

---

### Task 7: New Node app job (core and app)

**Files:**
- Create: `crates/core/src/newnode.rs` (register in `lib.rs`)
- Modify: `crates/core/src/newsite.rs` (`Step` gains nothing new; `NewSiteEffects::add_site` gains `kind`; `needs_setup` takes the wanted parts), `src-tauri/src/newsite.rs` (`Job` holds a `NewRequest`, `start` generalised, new commands), `src-tauri/src/lib.rs`
- Test: in-file tests in `newnode.rs`, `src-tauri/src/newsite.rs`

**Interfaces:**
- Consumes: `newsite::{Step, StepState, Cmd, Target, NewSiteEffects, check, RunError}`, `Sites::add_new(…, kind)` (Task 1).
- Produces (core, `newnode.rs`):
  - `#[serde(rename_all="kebab-case")] pub enum NodeTemplate { Next, Nuxt, ViteReact, ViteVue, ViteSvelte }`
  - `pub struct NewNodeOptions { pub name: String, pub template: NodeTemplate }`
  - `pub fn steps() -> Vec<Step>` = `[Create, NpmInstall, AddSite]`
  - `pub fn create_cmd(o: &NewNodeOptions, t: &Target, projects_dir: &Path) -> Cmd`
  - `pub fn run(o: &NewNodeOptions, t: &Target, projects_dir: &Path, fx: &mut impl NewSiteEffects) -> Result<(), (Step, RunError)>`
- Produces (core, `newsite.rs`):
  - `NewSiteEffects::add_site(&mut self, t: &Target, php: &str, kind: SiteKind)`
  - `pub fn needs_setup(missing: &[Part], wanted: &[Part]) -> Option<String>`. Laravel passes `[Composer, Node, MariaDb]` and Node passes `[Node]`.
  - `pub enum NewRequest { Laravel(NewSiteOptions), Node(NewNodeOptions) }` with `name()`, `steps()` and `wanted_parts()`.
- Produces (app):
  - `Job.request: NewRequest` replaces `Job.options`.
  - Commands `new_node_check(name) -> Result<Target, String>` (same as `new_site_check`) and `create_new_node_app(options: NewNodeOptions) -> Result<(), String>`, both through the shared `start(app, NewRequest)`.
  - `NewSiteView` gains `kind: SiteKind`.

- [ ] **Step 1: Write the failing tests** (`newnode.rs`)
  - `create_commands_per_template`, with `cwd == projects_dir` and the last-but-flags arg `name` (the folder name, not the full path):
    - Next → `Npx ["--yes","create-next-app@latest","shop","--yes","--ts","--use-npm","--skip-install"]`
    - Nuxt → `Npx ["--yes","nuxi@latest","init","shop","--packageManager","npm","--gitInit=false","--no-install","--template","minimal"]`
    - ViteReact → `Npm ["create","vite@latest","shop","--","--template","react-ts","--no-interactive"]`
    - ViteVue → `vue-ts`, ViteSvelte → `svelte-ts`
    - `create_cmd`'s `env` holds `("CI","1")`, so create tools take defaults.
  - `node_create_runs_with_closed_stdin_and_folder_as_one_arg`:
    - The projects folder is `C:/My Sites`.
    - The cmd's `cwd` is that folder and the name is a single argument.
    - (stdin closed is `run_to_end`'s existing behaviour; the test asserts `Cmd` has no shell and the fake `run` gets exactly one Cmd for Create.)
  - `node_run_goes_create_install_add`: the fake records `Create, NpmInstall (npm install in folder), AddSite(kind Node)` in order. The Database step never runs and MariaDB is never held.
  - `node_needs_only_node`: `needs_setup(&[Composer, MariaDb], &[Node]) == None`, and with `[Node]` missing → `Some("Node is not installed yet. Run Setup from the Sites page first.")`.
  - app `newsite.rs`, `a_node_job_shows_its_three_steps`: `Job::new(NewRequest::Node(..), target).view().steps` ids are `["create","npm-install","add-site"]` and `kind == Node`.

- [ ] **Step 2: Run and see them fail** — `cargo test -p locadev-core newnode && cargo test -p locadev newsite`

- [ ] **Step 3: Implement**
  - Before writing `create_cmd`, check each create command's flags against the current package help. Run `npx --yes create-next-app@latest --help`, `npx --yes nuxi@latest init --help`, `npm create vite@latest -- --help` here (registry.npmjs.org is allowed).
    - Change the expected args in the test to what they accept, keeping the rule "no prompts, no install, no git" (install is the npm install step).
    - Record the checked versions in the rulings file.
  - `run` reuses `newsite`'s `catch_unwind`, cancel and `fail` pattern. Factor the shared loop into a `pub(crate) fn run_steps(steps, fx, |step, fx| …)` in `newsite.rs` rather than copying it.
  - Create refuses an existing folder (as Laravel) and makes `projects_dir`.
  - NpmInstall runs `npm install` in the folder.
  - AddSite calls `fx.add_site(t, default_php, SiteKind::Node)`.
  - App:
    - The gate (`Work::NewSite`), the job slot, logs, Cancel, Delete folder and Add anyway work unchanged on `NewRequest`.
    - The PHP checks in `start` (installed PHP, `ensure_php_ini`) run for Laravel only.
    - `add_site` passes the kind to `Sites::add_new`.

- [ ] **Step 4: Run and see them pass** — `cargo test --workspace && cargo clippy --all-targets -- -D warnings && cargo check -p locadev --target x86_64-pc-windows-msvc`

- [ ] **Step 5: Commit** — `git commit -m "New Node app: Next.js, Nuxt, Vite (React/Vue/Svelte)"`

---

### Task 8: New site chooser and New Node app dialog

**Files:**
- Create: `frontend/src/lib/sites/NewChooser.svelte`, `frontend/src/lib/sites/NewNodeDialog.svelte`
- Modify: `frontend/src/lib/api.ts`, `frontend/src/lib/sites/newsite.ts`, `frontend/src/routes/+page.svelte` (the three "New Laravel site" buttons become "New site"), `frontend/src/routes/new/+page.svelte` (titles, and the "New site" button on the empty page)
- Test: `frontend/tests/unit/newsite.test.ts` (extend)

**Interfaces:**
- Consumes: `new_node_check`, `create_new_node_app`, `NewSiteView.kind` (Task 7).
- Produces:
  - `NODE_TEMPLATES: { value: NodeTemplate; label: string }[]` = Next.js, Nuxt, Vite + React, Vite + Vue, Vite + Svelte, in `newsite.ts`.
  - `jobTitle(v: NewSiteView | null): string` in `newsite.ts`.

- [ ] **Step 1: Write the failing tests**
  - `NODE_TEMPLATES.map(t => t.value)` equals `['next','nuxt','vite-react','vite-vue','vite-svelte']`.
  - `jobTitle(null) === 'New site'`.
  - `jobTitle({target:{name:'shop'}, kind:'node'} as NewSiteView) === 'New Node app shop'`.
  - `jobTitle({target:{name:'shop'}, kind:'laravel'} as NewSiteView) === 'New Laravel site shop'`.

- [ ] **Step 2: Run and see them fail** — `cd frontend && npx vitest run tests/unit/newsite.test.ts`

- [ ] **Step 3: Implement**
  - `NewChooser`: a family-ui `Modal` titled "New site" with `Choice` items "Laravel site", "WordPress site" and "Node app".
    - WordPress is disabled in M6a, with the note "Coming in the next update".
    - Picking one closes it and opens `NewSiteDialog` or `NewNodeDialog`.
    - *(Call: a chooser instead of a dropdown. family-ui has no menu component, and a Modal + Choice is keyboard-ready.)*
  - `NewNodeDialog`: copy `NewSiteDialog`'s name field, live check and error handling.
    - Framework is a radio group from `NODE_TEMPLATES`, default Next.js.
    - Create calls `createNewNodeApp` and goes to `/new`.
  - Every "New Laravel site" button becomes "New site". It is disabled while a job runs, as today.

- [ ] **Step 4: Run and see them pass** — `cd frontend && npm run check && npm run build && npm test`

- [ ] **Step 5: Screenshot check** of the chooser, the Node dialog and `/new` with a Node job (mocked), at 1×.

- [ ] **Step 6: Commit** — `git commit -m "New site chooser and New Node app dialog"`

---

### Task 9: Docs, whole-branch review, handoff

**Files:**
- Modify: `docs/superpowers/specs/2026-12-17-locadev-design.md` (§10, add "As built (M6a)" notes), `docs/superpowers/specs/2026-12-19-m6-other-project-types-design.md` (mark M6a built; record the checked create flags and the Vite variable)
- Create: `docs/superpowers/plans/2026-12-19-m6a-rulings.md`
- Modify: `docs/superpowers/plans/2026-12-17-handoff.md`

- [ ] **Step 1:** Run every check in Global Constraints. All must pass; paste the counts into the rulings file.
- [ ] **Step 2:** Whole-branch review with `superpowers:requesting-code-review` (Opus), over the diff since M6a's first commit. Fix Important findings with a test each. List the minor findings as deferred in the rulings file.
- [ ] **Step 3:** Write the handoff "M6a done, M6b next". Owner's PC checks:
  - An old site list loads with types.
  - A plain PHP site turned on with the MariaDB switch.
  - An existing Vite/Next app turned on shows the starting page, then the app, and live reload works.
  - New Node app with each framework.
  - The Share button is disabled on a Node site.
- [ ] **Step 4:** Commit and push to `claude/lucid-mendel-e1ht5l`.
