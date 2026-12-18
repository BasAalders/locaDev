# M3 — Share to phone: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** **Share** gives any site a random public `https://<words>.trycloudflare.com` link with a QR code. The site opens on a phone on any network, with its styles and scripts. **Stop sharing** kills the link.

**Architecture:**
- `crates/core/src/share.rs` holds what can be tested anywhere:
  - finding the link in cloudflared's log;
  - reading the site's Vite address from `public/hot`;
  - the share's nginx file, and the cloudflared command line;
  - the QR code.
- `Sites` gains shares, in three phases so the slow part runs without the sites lock:
  1. `begin_share`, under the lock: turns the site on if it is off, picks a port, starts cloudflared.
  2. The app waits up to 30 s for the link, without the lock.
  3. `finish_share`, under the lock: writes the share's nginx file, `nginx -t`, reload, and rolls back on failure.
- Turning a site off, removing it or quitting locaDev ends its share. cloudflared runs in the Job Object like every other tool.

**Tech Stack:** As M2. One new crate: `qrcode = { version = "0.15", default-features = false, features = ["std", "svg"] }` (MIT/Apache, no further dependencies).

**Spec:** `docs/superpowers/specs/2026-12-17-locadev-design.md`. M3 is §10 item 3. The details are in §2 item 7, §3 (non-goals: no live reload, random links), §5.2 (Share button, share panel), §6.7 (cloudflared is a downloaded tool), §6.8 and §7 ("nothing else is reachable through the tunnel"). The M1b, M2a and M2b rulings still hold.

**Model:** Opus for Tasks 2–4 (§7 security: the public tunnel and its nginx server), Sonnet is fine for Tasks 1 and 5.

## Facts checked on 2026-12-18

- **cloudflared 2026.12.2** is the newest release. The Windows asset is `cloudflared-windows-amd64.exe` (56,006,800 bytes). The release has no checksum file, so it was hashed here: sha256 `6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264`.
- **A quick tunnel** starts with `cloudflared tunnel --url <origin>` and needs no account. From the 2026.12.2 source (`cmd/cloudflared/tunnel/quick_tunnel.go`):
  - The link is logged to stderr inside an ASCII box, as `https://<label>.trycloudflare.com`, after "Your quick Tunnel has been created!".
  - cloudflared changes the Host header only when `--http-host-header` is given. locaDev doesn't rely on that anyway: nginx sets `HTTP_HOST` itself.
  - A `config.yml` in `~/.cloudflared` would be read. `--config <file>` replaces it. A file containing `{}` is an empty config; a file with nothing in it is logged as an error.
- **laravel-vite-plugin 3.2.1:**
  - With `VITE_DEV_SERVER_KEY/CERT` (as M2a sets them), Vite listens on the `APP_URL` host, `<name>.bas`. Vite picks the next free port when 5173 is taken.
  - `public/hot` holds `https://<name>.bas:<port>`.
  - Every asset URL Vite serves carries that same origin: in HTML from `@vite`, in JS modules and in CSS `url()`.

## How styles reach the phone *(my call; spec §6.8 leaves it to the builder)*

The share server proxies Vite. It does not build the assets.
- A build writes `public/build` and must not run while `public/hot` exists. That changes the project.
- The proxy changes nothing in the project.

How it works:
- **Rewriting the address.** nginx's `sub_filter` replaces the site's Vite origin (`https://<name>.bas:<port>`, read from `public/hot`) with nothing in HTML, JS and CSS responses. The browser then asks the share's own address for `/@vite/client`, `/resources/js/app.ts`, and so on.
- **Proxying.** Only these paths go to Vite at `https://127.0.0.1:<port>`, with `Host: <name>.bas:<port>`:
  - `/@vite/`, `/@id/` and `/@react-refresh`;
  - `/node_modules/.vite/`;
  - files under `/resources/` and `/node_modules/` with an asset extension: `js mjs ts tsx jsx vue svelte css scss sass less png jpg jpeg gif svg webp avif ico woff woff2 ttf otf eot mp4 webm`.

  Everything else goes to PHP as usual, so `/.env`, `/storage/...`, `/composer.json` and `.blade.php` files are never served by Vite.
- **Refused outright:** `/@fs/` (Vite's file access outside the project), and any request whose raw URI contains `..`, `%2e`, `%2f` or `%5c` (any case). The raw URI is what reaches Vite.
- **Websocket:** the phone's live-reload connection fails (non-goal). The page works and needs a refresh to see changes.
- **No Vite:** with no `public/hot` when sharing starts (built assets or no Vite), the share serves `public/` and PHP only.

  If Vite starts later or moves to another port, the share panel says "Styles from Vite are not shared: Stop sharing and Share again."

## Small calls in this plan *(my call, the owner may override)*

- **The share's own nginx server** listens on `127.0.0.1:<port>`, port 47900–47999, the first one free.
  - Its own upstream lists the site's PHP pool ports.
  - `fastcgi_param HTTPS on`, `SERVER_PORT 443`, and `HTTP_HOST` and `SERVER_NAME` set to the link's host. Laravel builds links for the phone, whatever Host cloudflared sends.
  - Dotfiles denied.
  - No off page and no control endpoint: the tunnel reaches this one site, nothing else (§7).
- **cloudflared's command line:** `tunnel --no-autoupdate --config <data>\cloudflared\config.yml --metrics 127.0.0.1:0 --url http://127.0.0.1:<port>`.
  - `config.yml` holds `{}`.
  - The metrics server stays on 127.0.0.1 (hard rule).
  - The process is named `share:<name>`, and its log is `logs\sites\<name>\share.log`.
- **Waiting for the link:** 30 s. On timeout, or if cloudflared exits first, the message is "Cloudflare gave no link within 30 s. Is the internet reachable?" followed by the log's last lines. The tunnel is stopped. The site stays on, if Share turned it on.
- **A tunnel that dies later** (network gone) is not restarted (spec: no auto-restart). The site shows "Sharing stopped" with the log's last lines and **Share again**.
- **"Says so once":** the first Share shows "Anyone with the link can open <name>.bas while it is shared." with **Share** and **Cancel**. `settings.share_notice_shown` records it, the same way as `tray_notice_shown`.
- **"Shared everywhere":**
  - a "Shared" badge in the Sites list;
  - the share panel on the details page (link, QR, Copy, Stop sharing);
  - the tray's site entries read "Turn off shop.bas (shared)".
- **Share is refused** while an update installs. It doesn't take the gate: sharing is short and a restart ends it anyway.
- **The QR code** is an SVG made in Rust from the link. The link is checked against `^https://[a-z0-9-]+\.trycloudflare\.com$` before it is used anywhere.

## Global Constraints

- Everything listens on `127.0.0.1`. That includes the share server and cloudflared's metrics.
- Never build shell command strings: `std::process::Command` with argument lists.
- Every nginx change is checked with `nginx -t` and rolled back on failure.
- Every child process lives in the Job Object; cloudflared too. Quitting locaDev ends every share.
- Through the tunnel: only the shared site's `public/` and PHP, plus Vite's asset paths above. Never project files outside `public/`, never `/@fs/`, never another site or the control endpoint (spec §7).
- The project is left exactly as it was: Share writes nothing in it.
- Before every commit:
  - `cargo fmt --all`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test`
  - `cargo check -p locadev --target x86_64-pc-windows-msvc`
  - `cd frontend && npm run check && npm run build && npm test`
- UI: family-ui components and tokens only. Every new screen has empty, loading and error states. Plain-language messages.

## Review Focus

1. **A phone asks the link for a project file that is not an asset:** `/.env`, `/storage/logs/laravel.log`, `/composer.json`, `/resources/views/welcome.blade.php`, `/@fs/C:/Windows/win.ini`, `/resources/js/..%2f..%2f.env`, `/node_modules/../.env`. Expected: 403 or Laravel's 404, never the file. Owned by Task 2 (`share_conf_*` tests) and Task 6 (the real-nginx check).
2. **The shared site is turned off, removed, or locaDev quits.** Expected: the link dies, cloudflared is gone, the share's nginx file is removed. Task 3 (`turning_off_ends_the_share`, `removing_ends_the_share`, `start_removes_stale_share_files`).
3. **No internet, or Cloudflare refuses.** Expected: within 30 s, a plain error with cloudflared's last lines; no tunnel left; no share file. Task 3 (`a_share_without_a_link_leaves_nothing`) and Task 4 (`waiting_gives_up_when_cloudflared_exits`).
4. **Vite on a port other than 5173, two sites with Vite, a site with built assets only, or a `public/hot` with something odd in it.** Expected: the right origin, and no proxy to anything but `https://<name>.bas:<port>` of this site. Task 2 (`vite_origin_*`).
5. **A `config.yml` of the owner's own in `~/.cloudflared`, or another cloudflared already running.** Expected: locaDev's tunnel uses its own empty config and its own process. Task 2 (`tunnel_spec_uses_its_own_config_and_local_metrics`).

---

### Task 1: cloudflared as a tool

**Files:**
- Modify: `crates/core/src/tools.rs`, `crates/core/src/setup.rs`, `crates/core/src/paths.rs`, `src-tauri/src/setup.rs`, `frontend/src/routes/setup/+page.svelte` (the part list, if it names parts)

**Interfaces:**
- Produces:
  - a `ToolSpec` with id `"cloudflared"`, `ToolKind::Exe { file_name: "cloudflared.exe" }`, version `2026.12.2`, URL `https://github.com/cloudflare/cloudflared/releases/download/2026.12.2/cloudflared-windows-amd64.exe`, and the sha256 above;
  - `Part::Cloudflared`, in `missing_parts` when `tools/cloudflared/cloudflared.exe` is missing and not in `first_run`;
  - `DataDirs::cloudflared_config() -> PathBuf` (`<root>/cloudflared/config.yml`).

- [ ] **Step 1: Failing tests.**
  - `cloudflared_is_pinned_to_its_hash` checks the version, URL and sha256 above.
  - `a_missing_cloudflared_is_a_part_but_not_a_first_run` checks that `missing_parts` lists `Part::Cloudflared` and `first_run(&[Part::Cloudflared])` is false.
- [ ] **Step 2: Run them.** Expected: FAIL (no such tool or part).
- [ ] **Step 3: Implement.** Add the `ToolSpec`, the part and the path. Setup installs the part like Mailpit, and labels it "cloudflared (Share to phone)". Setup writes `cloudflared_config()` with `{}\n` whenever the tool is installed.
- [ ] **Step 4:** The tests pass, and the full pre-commit list passes.
- [ ] **Step 5: Commit** "cloudflared as a downloaded tool".

### Task 2: The share's pieces (core, Opus)

**Files:**
- Create: `crates/core/src/share.rs`, `crates/core/templates/share.conf`
- Modify: `crates/core/src/lib.rs`, `crates/core/Cargo.toml` (`qrcode`)

**Interfaces:**
- Produces:
  - `pub fn tunnel_url(log: &str) -> Option<String>`: the first `https://[a-z0-9-]+\.trycloudflare\.com` that is a whole token.
  - `pub fn vite_origin(hot: &str, name: &str) -> Option<u16>`: the port, only when the trimmed text is exactly `https://<name>.bas:<port>`.
  - `pub struct ShareCtx { name: String, root: PathBuf, php_ports: Vec<u16>, port: u16, host: String, vite_port: Option<u16> }`.
  - `pub fn render_share(c: &ShareCtx) -> String`.
  - `pub fn tunnel_spec(dirs: &DataDirs, name: &str, port: u16) -> ProcSpec`, with name `share:<name>` and graceful None.
  - `pub fn qr_svg(url: &str) -> String`.
  - `pub const SHARE_PORTS: std::ops::RangeInclusive<u16> = 47900..=47999`.

- [ ] **Step 1: Failing tests.**
  - `tunnel_url_finds_the_link_in_the_box`: a real-looking log, with `INF |  https://brave-lion-x7.trycloudflare.com  |` among the other lines, gives that link. Also:
    - Only a line of the box counts: one that contains `|`. An error line such as `failed to request quick Tunnel: Post "https://api.trycloudflare.com/tunnel"` gives None.
    - `https://x.trycloudflare.com.evil.com` gives None: the link must end the token.
  - `vite_origin_accepts_only_this_sites_vite`:
    - `"https://shop.bas:5174\n"` gives `Some(5174)`.
    - These give `None`: `https://blog.bas:5173`, `http://shop.bas:5173`, `https://127.0.0.1:5173`, `https://shop.bas:5173/base`, `https://shop.bas`, `https://shop.bas:99999`, and the empty string.
  - `share_conf_listens_locally_and_passes_the_link_to_php`:
    - `listen 127.0.0.1:47900;` and no other `listen`;
    - `fastcgi_param HTTPS on;`, `fastcgi_param SERVER_PORT 443;`, and `fastcgi_param HTTP_HOST brave-lion-x7.trycloudflare.com;` (also `SERVER_NAME`);
    - an upstream `share_shop` with the PHP ports;
    - dotfiles denied;
    - no `47801` (control port) and no `ssl`.
  - `share_conf_without_vite_proxies_nothing`: `vite_port: None` gives no `proxy_pass` and no `sub_filter`.
  - `share_conf_with_vite_proxies_only_asset_paths`, with `vite_port: Some(5174)`:
    - `sub_filter 'https://shop.bas:5174' '';`, `sub_filter_once off;` and `sub_filter_types` with `application/javascript text/javascript text/css`;
    - `proxy_set_header Accept-Encoding "";`;
    - `proxy_pass https://127.0.0.1:5174;` and `proxy_set_header Host shop.bas:5174;`;
    - a location for `/@fs/` that returns 403;
    - the raw-URI guard `if ($request_uri ~* "(\.\.|%2e|%2f|%5c)") { return 403; }`;
    - the `/resources/` and `/node_modules/` locations carry exactly the extension list above.
  - `tunnel_spec_uses_its_own_config_and_local_metrics`: the exe is `tools/cloudflared/cloudflared.exe`, and the args are exactly `["tunnel", "--no-autoupdate", "--config", <cloudflared_config>, "--metrics", "127.0.0.1:0", "--url", "http://127.0.0.1:47900"]`. The log is `site_logs(name)/share.log`.
  - `qr_svg_is_an_svg_of_the_link`: starts with `<?xml` or `<svg` and contains `</svg>`. Two different links give different SVGs.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.** The template is written in the style of `site-on.conf`. The Vite blocks are rendered only when `vite_port` is `Some`. The name is already limited to `[a-z0-9-]` by `names.rs`. The host passes `tunnel_url`'s pattern before it reaches the template.
- [ ] **Step 4:** The tests pass, and the full pre-commit list passes.
- [ ] **Step 5: Update spec §6.8** with "How styles reach the phone" (one paragraph) and the share server's settings. **Commit** "share: link, Vite origin, nginx server, tunnel command, QR".

### Task 3: Shares in `Sites` (core, Opus)

**Files:**
- Modify: `crates/core/src/sites.rs`, `crates/core/src/config.rs` (`share_notice_shown`)

**Interfaces:**
- Consumes: Task 2's functions.
- Produces:
  - Effects: `fn start_tunnel(&mut self, name: &str, port: u16) -> Result<(), String>`, `fn stop_tunnel(&mut self, name: &str)` and `fn port_free(&self, port: u16) -> bool`.
  - `pub enum ShareState { Starting { port: u16 }, On { port: u16, url: String, vite: bool } }`, with `Sites.shares: BTreeMap<String, ShareState>`.
  - `Sites::share_file(name) -> PathBuf` (`nginx_sites/<name>.share.conf`).
  - `pub fn begin_share(&mut self, name: &str) -> Result<u16, SiteError>`: turns the site on if needed, refuses a site already sharing, picks a port, starts the tunnel, and records `Starting`.
  - `pub fn finish_share(&mut self, name: &str, url: &str) -> Result<(), SiteError>`: checks the link, reads `public/hot`, writes the file, `nginx_test`, then reload. On failure it removes the file, stops the tunnel and forgets the share.
  - `pub fn abandon_share(&mut self, name: &str)`: stops the tunnel and forgets a `Starting` share.
  - `pub fn stop_share(&mut self, name: &str) -> Result<(), SiteError>`: removes the file, reloads, stops the tunnel, forgets.
  - `set_on(name, false)` and `remove` call `stop_share` first. `start` deletes every `*.share.conf`.

- [ ] **Step 1: Failing tests**, with the existing `Fake`, which records `tunnel <name> <port>` and `untunnel <name>`.
  - `sharing_an_off_site_turns_it_on_first`: the calls go on, then `tunnel shop 47900`.
  - `a_busy_share_port_is_skipped`: 47900 is not free, so 47901 is used. A second site sharing gets the next free port.
  - `finish_writes_the_share_file_tests_and_reloads`: the file has the link's host; the order is test, then reload; the state is `On`.
  - `a_share_refused_by_nginx_leaves_nothing`: no file, the tunnel is stopped, the share is forgotten, and the error carries nginx's output.
  - `a_share_without_a_link_leaves_nothing`: after `abandon_share`, the tunnel is stopped and no file exists. A site that Share turned on stays on.
  - `a_bad_link_is_refused`: `finish_share(name, "https://evil.com")` fails and leaves nothing.
  - `turning_off_ends_the_share` and `removing_ends_the_share`: `untunnel shop`, and the file is gone, before the site's own off steps.
  - `start_removes_stale_share_files`.
  - `vite_is_proxied_only_from_this_sites_hot_file`: `public/hot` with `https://shop.bas:5174` makes the file contain `5174`. A `public/hot` with `https://blog.bas:5174` gives `vite: false` and no proxy.
  - `sharing_twice_is_refused`.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** The tests pass, and the full pre-commit list passes.
- [ ] **Step 5: Commit** "sites: share, finish, abandon, stop; off and remove end the share".

### Task 4: The app side (Opus)

**Files:**
- Create: `src-tauri/src/share.rs`
- Modify: `src-tauri/src/effects.rs`, `src-tauri/src/commands.rs` (`SiteView`, `SiteDetails`), `src-tauri/src/lib.rs`, `src-tauri/src/tray.rs`

**Interfaces:**
- Consumes: Task 3.
- Produces:
  - `RealEffects` tunnel methods on the supervisor, and `port_free` via `ports::check_ports`.
  - `wait_for_link(log: &Path, alive: impl Fn() -> bool, timeout: Duration) -> Result<String, String>`: polls the log every 200 ms and parses it with `tunnel_url`.
  - Commands:
    - `share_site(name) -> Result<(), String>`: refused during an update. It takes the lock for `begin_share`, waits without the lock, then takes the lock for `finish_share`, or `abandon_share` on failure. It emits `sites-changed`.
    - `stop_share(name)`.
    - `share_notice_needed() -> bool` and `share_notice_seen()`.
  - `SiteView.share: Option<ShareView>` and `SiteDetails.share: Option<ShareView>`, where `ShareView { state: "starting" | "on" | "stopped", url: Option<String>, qr_svg: Option<String>, vite: bool, error: Option<String> }`. "stopped" means the tunnel process is gone; the log's last 10 lines go in `error`. The QR is only in `SiteDetails`.
  - The tray label "Turn off shop.bas (shared)".

- [ ] **Step 1: Failing tests.**
  - `waiting_finds_the_link_once_cloudflared_logs_it`: a thread appends the box line after 300 ms.
  - `waiting_gives_up_when_cloudflared_exits`: `alive` turns false, and the error has the log's last lines.
  - `waiting_gives_up_after_the_timeout`.
  - `share_view_of_a_dead_tunnel_is_stopped_with_its_log`.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.** On quit, the Job Object ends cloudflared. The share files are cleaned at the next start (Task 3).
- [ ] **Step 4:** The tests pass, and the full pre-commit list passes.
- [ ] **Step 5: Commit** "share commands, share in the site views and the tray".

### Task 5: The share UI (Opus for the design; `frontend-design` skill)

**Files:**
- Create: `frontend/src/lib/sites/SharePanel.svelte`, `frontend/src/lib/sites/share.ts`, `frontend/tests/unit/share.test.ts`
- Modify: `frontend/src/lib/api.ts`, `frontend/src/lib/sites/SiteRow.svelte`, `frontend/src/routes/+page.svelte`, `frontend/src/routes/site/+page.svelte`

**Interfaces:**
- Consumes: Task 4's commands and `ShareView`.
- Produces: the Share button (`Smartphone` icon) on each row, a "Shared" badge, the share panel on the details page, and the first-share notice.

- [ ] **Step 1: Failing tests** in `share.test.ts`:
  - `shareLabel(view)` gives "Sharing…" for starting, "Shared" for on, and "Sharing stopped" for stopped.
  - `canShare(site, updating)` is false while starting, while on, and while an update runs.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.**
  - On the row, Share goes to the details page and starts there, so the panel shows the progress.
  - The panel:
    - shows the link as text with **Copy**;
    - shows the QR on a white tile, so it scans in dark mode;
    - shows "Opening on a phone may take a few seconds the first time";
    - offers **Stop sharing**;
    - with Vite off, says "Styles from Vite are not shared…";
    - when stopped, shows the error and **Share again**.
  - The first-share notice is a Modal.
  - Empty, loading and error states.
- [ ] **Step 4:** The tests pass. The full pre-commit list passes. Check under Xvfb with a fake cloudflared, a script that prints the box line and sleeps: Share, then the QR shows, Copy works, Stop works, and a killed fake shows "Sharing stopped".
- [ ] **Step 5: Commit** "Share button, share panel with QR, first-share notice".

### Task 6: Real nginx check, review, rulings, handoff

- [ ] **Step 1: Real-nginx check on Linux.**
  - Setup:
    - `apt-get install -y nginx` (it has `sub_filter`).
    - Render a share file for a fake site: `public/index.html`, `public/app.css`, a project `.env`, `storage/logs/laravel.log`, `resources/views/x.blade.php`.
    - Use a tiny Node HTTPS server as "Vite" on 5174. It answers every path with its path, and serves `/@vite/client` containing `https://shop.bas:5174/x`.
    - Run nginx on the rendered file (no PHP: `.php` gives 502, which is fine here).
  - With curl, check:
    - `/@vite/client` comes from Vite with the origin removed, and `/resources/js/app.ts` reaches Vite.
    - Each Review Focus 1 path does **not** reach Vite and does not return the file.
    - `/@fs/...` gives 403; `..%2f` gives 403.
  - Record the results in the rulings file.
- [ ] **Step 2: Whole-branch review** (`superpowers:requesting-code-review`, Opus) with the Review Focus. One fix pass, each fix with a test that failed first.
- [ ] **Step 3: Write `docs/superpowers/plans/2026-12-18-m3-rulings.md`** in the M2b format.
- [ ] **Step 4: Update the handoff** to "M3 done, M4 next", with the owner's checks on the PC:
  - Setup offers cloudflared.
  - Share a Laravel site with Vite on. Open the link on the phone **on 5G (Wi-Fi off)**: the page has its styles, links stay on the trycloudflare address, and a login form works.
  - On the phone, `<link>/.env` and `<link>/storage/logs/laravel.log` do not show the files.
  - Stop sharing: the link stops working within a few seconds.
  - Share, then turn the site off: the link dies. Share, then quit locaDev: Task Manager shows no cloudflared.exe.
  - With no internet, Share says so within 30 s.
- [ ] **Step 5: Verification** (`superpowers:verification-before-completion`): the full pre-commit list passes; push the branch.
