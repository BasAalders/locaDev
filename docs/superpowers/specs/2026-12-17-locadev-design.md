# locaDev — design

Status: **approved by the owner 2026-12-17.** Worked out with the owner in a brainstorm on 2026-12-15/17.
Changed 2026-12-17 (owner's choices): M2 split into M2a/M2b and the New Laravel site dialog offers starter kit, tests and Meilisearch (§6.5, §10, §13a); self-update **builds on the owner's PC**, like vpsManager builds on its server, instead of GitHub Actions releases, so it costs no Actions minutes (§6.10).
Mockups of the main window: https://claude.ai/artifact/SVyAcGhmJ8hMTNE9pdqbH8 (three options; the owner liked all three).
Everything marked *(my call)* is Claude's and the owner can override it. Everything else is the owner's.

---

## 1. Intent

A personal **local development environment for Windows**, in the spirit of Laravel Herd but with nothing behind a paywall.
The owner works mostly on **Laravel** projects, edits code in **PhpStorm**, and wants:

- a new or existing project to be a working site at `https://<name>.bas` without setup;
- sites **off by default**, so nothing eats CPU/RAM until it is switched on;
- the services a project needs (MySQL, Meilisearch, Mailpit) there when needed;
- the site on their **phone, from guest Wi-Fi or 5G**;
- one window to control it all, that **looks and feels like vpsManager** (the owner's own web hosting panel, `BasAalders/vpsManager`).

The owner will test a lot, so **self-update from GitHub is part of the first milestone**.

Working name: **locaDev**, after the repository *(my call)*.

## 2. Goals, non-goals, anti-goals

### Goals (all milestones)

1. **Window app** (clicking, not typing) with the vpsManager family look and its appearance system.
2. **Sites**: "Add folder" always easy to reach; one folder = one site at `https://<folder>.bas`; on/off switch per site, **off by default**.
3. **New Laravel site** from the app.
4. **Turning a site on** starts what `composer dev` would start (Vite, queue worker, log viewer) **except Laravel's own `localhost:8000` server**; the app's web server serves the site instead.
5. **Services from `.env`**: MySQL and Meilisearch start when a site that is on needs them, stop when no site that is on needs them. Mailpit always runs.
6. **"This site is off" page** with a **Turn on** button when you open an off site in the browser *(my call, owner did not object)*.
7. **Share to phone**: a random public link (`*.trycloudflare.com`) plus a QR code; works from any network; styles and scripts load on the phone.
8. **Dashboard**: CPU and RAM **used by the app and what it started** (not the whole computer), per service and per site that is on, with a short history graph.
9. **Database viewer/editor**: pick a database and table, see rows (paging, sort, search), edit cells, add and delete rows.
10. **Per site**: "Open terminal here" and "Open in PhpStorm" buttons.
11. **PHP manager**: install PHP versions, choose one per site, manage extensions and `php.ini`.
12. **Brings its own tools** (PHP versions, Composer, Node) and **detects** ones already on the PATH.
13. **PATH switch**: one button puts the app's tools first on PATH; the old PATH is saved and a **Restore** button puts it back exactly.
14. **Settings page** and the full **Appearance page**.
15. **Self-update**: the app sees new pushes to `main`, builds the new version on the PC (like vpsManager does on its server); the app shows "New version available" with what changed; one click updates and restarts, keeping sites and settings.
16. Later: **plain PHP, WordPress, Node** projects (own milestone, last).

### Non-goals

- SQL console, table structure editing, import/export in the database viewer (PhpStorm covers them; may come later).
- Live reload (HMR) on the phone. The shared page loads with styles; changes need a refresh *(my call)*.
- Redis, PostgreSQL, Docker, or any service the owner did not ask for. Ask first.
- A stable or custom phone link (owner chose random links).
- macOS/Linux builds.
- Code-signing the Windows installer (SmartScreen may warn on first install; updates are fine). *(my call)*
- Theme upload / theme editor (vpsManager has not built that either).

### Anti-goals (would be a failure even if it works)

- **Orphan processes**: anything the app started still running after the app has stopped it or exited.
- **Breaking the owner's existing setup** without a way back (PATH, hosts file, an existing PHP install).
- **Changing an existing project's files** behind the owner's back. Existing projects are read, not rewritten. (New Laravel sites get their `.env` filled in; that is the point of creating them.)
- **A heavy app**: an idle app that costs noticeable CPU/RAM defeats "off by default to save resources".
- A UAC prompt for routine actions (switching a site on/off, sharing, starting services).
- A local control API that **any website** in the browser could call (see §7).

## 3. Constraints

- **Windows 10/11 x64.** WebView2 (built into Windows 11, standard on 10).
- **Stack = vpsManager's** (owner's decision): Rust + Tauri 2, SvelteKit (adapter-static) + TypeScript + Tailwind 4 + Svelte 5, IBM Plex Sans/Mono, Lucide icons.
- **Private GitHub repo** `BasAalders/locaDev`.
- Owner directs and tests; does not review every line. Plain language, short and concrete.
- Admin rights are needed for: the hosts file, and the system PATH. Nothing else. Ports 80/443 do **not** need admin on Windows.

## 4. Approaches considered

| | What | Trade-off |
|---|---|---|
| **A (chosen)** | **Tauri 2: Rust + Svelte**, the same stack as vpsManager | Same look *and* same code habits; vpsManager's UI library and appearance system carry over directly; small (~10 MB), light on RAM; self-update is a fetch-build-swap on the PC, like vpsManager's `update.sh`. Rust builds are slow: the first build takes ~5–15 min, later ones a few minutes. |
| B | Wails: Go + Svelte (the owner's first idea) | Same look via the same Svelte frontend; Go builds in 1–2 min. Nothing of vpsManager's Rust can be reused, the projects drift apart; self-update written by hand. |
| C | Electron + Svelte | Dropped: ships a whole browser, heavy on RAM, against "save resources". |

Owner picked **A** on 2026-12-17.

## 5. What the owner sees

### 5.1 Navigation (same shell as vpsManager)

Dashboard · Sites · Databases · Mail (Mailpit inbox) · PHP · Settings · Appearance.
Nav position, theme, surfaces, density and motion follow the vpsManager appearance system (§6.6).

### 5.2 Sites page

A list of sites (mockup A is the default layout; cards B and sidebar-with-details C are alternative **page layouts** in the appearance system, like vpsManager's per-page layouts *(my call)*).

Per site: on/off switch, `https://<name>.bas` link, folder, PHP version, services it uses (from `.env`), buttons **Open**, **Share**, **Open terminal here**, **Open in PhpStorm**, and a details view with:
- the processes running for it (Vite, queue, logs) and the services it uses;
- live output per process (tabs: All, Vite, Queue, Logs);
- PHP version picker;
- the share panel (link, QR code, copy, stop).

Header buttons: **Add folder** (primary, always visible; dropping a folder on the window also works) and **New Laravel site**.

Adding a folder that is not a project but holds projects asks whether to add those projects (one prompt) or the folder itself (see `2026-12-18-add-projects-inside-design.md`).

Empty state: "No sites yet" with the same two buttons.

### 5.3 "This site is off" page

Opening `https://<name>.bas` for an off site shows a small page in the app's look: "*name* is off" and a **Turn on** button. Once on, the page reloads into the site.

### 5.4 Dashboard

- Totals: CPU % and RAM used by **all processes the app started** (web server, PHP workers, MariaDB, Meilisearch, Mailpit, each site's Node/PHP processes, tunnels) plus the app itself.
- Breakdown: per service and per site that is on, each with its switch.
- A graph of the last 15 minutes *(my call)*.
- Uses vpsManager's dashboard blocks and stat tiles (gradient/tinted/rings etc. per appearance settings).

### 5.5 Databases

Database list → table list → rows grid. Paging (50 rows), sort by column, search. Click a cell to edit; add row; delete row (asks to confirm). Tables **without a primary key are read-only** (no safe way to target one row) and say so *(my call)*.

### 5.6 PHP page

Installed versions (app's own) and versions **found on PATH** (e.g. "PHP 8.2 in C:\php", shown but not managed). Install/remove versions, default version, extensions on/off per version, a few common `php.ini` settings (memory limit, upload size, max execution time) plus "Edit php.ini". The **PATH switch** and **Restore** live here too (they cover PHP, Composer and Node).

### 5.7 System tray (owner, 2026-12-17)

Closing the window **keeps the app running in the system tray**; sites that are on stay on. The tray icon shows whether anything is on and has a menu: open the window, the sites that are on (click to turn off), turn everything off, **Quit**. Quit stops everything cleanly (§6.1) and exits. A one-time notice the first time the window is closed says the app is still running in the tray *(my call)*.

### 5.8 Settings

Default PHP version, projects folder for new sites (default `%USERPROFILE%\Sites` *(my call)*), updates (source folder, last check, Check now, missing build tools), start with Windows (off by default *(my call)*), ports, data folder location (read-only), open logs folder.

## 6. How it works

### 6.1 Processes and "no orphans"

- Every process the app starts goes into one **Windows Job Object** with "kill on job close". If the app exits or crashes, Windows kills all of them.
- The app tracks each process (service or site process), its PID, start time, log file, and restarts nothing on its own unless told *(my call: crashed processes show as "stopped, crashed" with the last log lines; no auto-restart loop)*.
- Graceful stop first (nginx `-s quit`, MariaDB shutdown command, Ctrl-Break / close for others), forced kill of the process tree after a timeout.
- CPU/RAM per process via the `sysinfo` crate, summed per process tree.

### 6.2 Web server, domains and HTTPS

- **nginx** for Windows, same as vpsManager uses on Linux *(my call)*. One vhost per site, generated from templates; config validated (`nginx -t`) before reload and rolled back on failure (same rule as vpsManager).
- Laravel sites use the `public/` folder as web root when it exists.
- **PHP on Windows**: `php-cgi` handles **one request at a time**. Each PHP version runs a **small pool** of `php-cgi` workers (default 4 *(my call)*) behind an nginx upstream, with `PHP_FCGI_MAX_REQUESTS=0`. The pool starts when the first site using that version turns on, stops when the last turns off.
- **HTTPS**: a local certificate authority created on first run and added to the Windows **user** trust store (no admin; Windows shows one confirmation). One certificate per site covering `<name>.bas` and `*.<name>.bas`. Bundled **mkcert** or Rust `rcgen` — builder's choice; it must also cover Firefox if installed.
- **Domains**: entries in the Windows **hosts file** inside a managed block (`# locaDev start` … `# locaDev end`), rewritten as a whole from the site list. Only `127.0.0.1` (no `::1`, nginx listens on IPv4).
  - Writing the hosts file needs admin. The app runs a tiny elevated helper (the same exe with a hidden argument) through **one UAC prompt** only when the site list changes (add/remove/rename). Turning sites on/off never touches the hosts file: off sites stay in it and get the "off" page.
- **Ports in use** (80, 443, 3306, 7700, 1025/8025): checked before start; a clear message names the port and, where possible, the program holding it (IIS, Skype, another Herd/Laragon, an existing MySQL service).
- The off-site page and the app's control endpoint are served by the web server/app itself (§7).

### 6.3 Turning a Laravel site on (`composer dev` without `artisan serve`)

1. Read `composer.json` → `scripts.dev`. Laravel's default runs `npx concurrently` with `php artisan serve`, `php artisan queue:listen`, `php artisan pail`, `npm run dev`. Laravel 13 projects run `@php artisan dev` instead, whose default processes are the same four; locaDev runs those defaults itself (queue and Vite) and says that processes a package adds to `artisan dev` are not run.
2. Parse the commands from it; **drop the one that runs `artisan serve`**; run each remaining one as its **own tracked process** (so the dashboard can show each one, and the details view has a tab per process). If the script can't be understood, fall back to the defaults: queue listener, log viewer, `npm run dev` *(my call)*.
3. **Log viewer on Windows**: `artisan pail` needs the `pcntl` extension, which does not exist on Windows. The app shows `storage/logs/laravel.log` live itself instead of running pail *(my call)*.
4. **Vite and HTTPS**: the site is `https://<name>.bas`, but Vite's dev server is `http://localhost:5173`, which the browser blocks on an HTTPS page (mixed content). The app starts Vite with the site's certificate so it serves HTTPS on the site's name. **Confirmed against laravel-vite-plugin 3.2.1:** it reads `VITE_DEV_SERVER_KEY` / `VITE_DEV_SERVER_CERT` through Vite's `loadEnv`, which also takes the process environment, and takes the host from `APP_URL`. So the app sets these three in the **environment of the Vite process only** (`APP_URL=https://<name>.bas` too, so an existing project whose `.env` says `http://localhost` still gets the right host). No change to the project's files. A project with `detectTls`/`valetTls` set and a Herd/Valet folder on the PC gets Herd's settings instead; the details view shows Vite's own error in that case.
5. Several sites can be on at once; Vite picks the next free port itself.
8. When the app starts, **every site starts off** (off by default), except right after a self-update, which brings back the sites that were on *(my call)*.
6. Start the services the site's `.env` asks for (§6.4), then the PHP pool for its version, then reload nginx so it serves the site instead of the "off" page.
7. If `node_modules` or `vendor` is missing, the site's details say so and offer **Install** (`npm install` / `composer install`) instead of failing quietly *(my call)*.

Turning off reverses it. Services stop when no site that is on uses them.

### 6.4 Services

| Service | When it runs | Notes |
|---|---|---|
| nginx | while the app runs | serves on/off pages; tiny |
| Mailpit | while the app runs | SMTP 1025, inbox 8025; inbox linked in the nav |
| MariaDB (for "MySQL") | when a site that is on has `DB_CONNECTION=mysql` or `mariadb` | **MariaDB** like vpsManager *(my call; the owner said "MySQL", Laravel treats them the same)*; port 3306; `root` without password, local only |
| Meilisearch | when a site that is on has `SCOUT_DRIVER=meilisearch` | port 7700, no master key locally |

All bound to `127.0.0.1`. Data under the app's data folder.

**Existing projects and the database** *(my call, M2)*: when a site that uses MariaDB turns on, the app makes sure the database named in its `.env` (`DB_DATABASE`) exists, and, if `DB_USERNAME` is not `root`, that this user exists with the `.env` password and rights on that database only. It never drops or changes existing data, and never writes the project's `.env` (only the owner's own switch in §6.12 does). So a project copied from elsewhere (e.g. `sail` / `password`) works without editing.

**Mail** *(my call, M2)*: the Mail item in the nav shows Mailpit's own inbox (`http://127.0.0.1:8025`) inside the app's window; if the window can't embed it, the page offers to open it in the browser.

### 6.5 New Laravel site

Changed 2026-12-17 (owner's choice): the dialog offers choices.

```
New Laravel site
  Name          [ shop        ]   → https://shop.bas
  PHP version   [ 8.4 ▾ ]
  Starter kit   (•) None  ( ) React  ( ) Vue  ( ) Svelte  ( ) Livewire
  Tests         (•) Pest  ( ) PHPUnit
  [ ] Search with Meilisearch (adds Laravel Scout)
                                   [Cancel]  [Create]
```

- **Name** becomes the folder in the projects folder and the `.bas` name (same name rules and clash check as Add folder). **PHP version**: the app's installed versions, default the default version.
- **Starter kit**: *None* = `laravel/laravel`. The others = Laravel's official starter kits (`laravel/react-starter-kit`, `laravel/vue-starter-kit`, `laravel/svelte-starter-kit`, `laravel/livewire-starter-kit`, all on Packagist on 2026-12-17) with **Laravel's built-in login**. The WorkOS login variant is left out (needs an outside account) *(my call)*. The project is made with `composer create-project` and the same package and options Laravel's own installer uses at build time (the kits' Packagist tags are old, the installer takes their current code) — builder to confirm against the current `laravel/installer`.
- **Tests**: Pest or PHPUnit, done the way Laravel's installer does it (today the skeleton and kits ship PHPUnit; choosing Pest swaps it in like the installer's Pest step).
- **Search with Meilisearch**: `composer require laravel/scout meilisearch/meilisearch-php` (plus the HTTP client package Scout's docs name), publish Scout's config, and `SCOUT_DRIVER=meilisearch`, `MEILISEARCH_HOST=http://127.0.0.1:7700` in `.env`. The site then starts Meilisearch when it is on (§6.4).
- **Always**: `.env` gets `APP_URL=https://<name>.bas`, `DB_CONNECTION=mysql` with a new database `<name>` on the local MariaDB (new projects default to SQLite; the owner wants MySQL; `root`, no password, `127.0.0.1:3306`), `MAIL_MAILER=smtp`, `MAIL_HOST=127.0.0.1`, `MAIL_PORT=1025`. MariaDB is started for this. Then `npm install`, `npm run build` (so the site works before Vite runs), `php artisan migrate`, then the site is added like Add folder (one UAC prompt) and left **off**.
- **Progress**: a step list (Create project · Tests · Scout · Database · npm install · Build · Migrate · Add site) with the live output of the running step. Cancel stops the running step.
- **Failure**: the step that failed is marked with its output. The folder is kept (it may hold useful work) and the app offers **Delete folder** or **Add as site anyway** *(my call)*. A folder that already exists is refused before anything runs.
- Not offered *(owner agreed)*: SQLite instead of MySQL, starting the site as on.
- Uses only the app's own PHP, Composer and Node, with the site's PHP version.

### 6.6 The family look (shared with vpsManager)

The app uses vpsManager's UI library (`frontend/src/lib/ui`) and appearance system (`frontend/src/lib/appearance`: themes as data, Looks, nav positions, per-page layouts, surfaces, motion levels, `prefers-reduced-motion` → Off). Built-in themes are the same six (Pilot, Midnight, Paper, Aurora, Ocean, Duo). Settings stored locally by the app.

Site names come from the folder name, lower-cased, with anything other than letters, digits and `-` turned into `-`; a clash asks for another name *(my call)*.

**Shared package (owner, 2026-12-17).** The look lives in **one package both apps use**, so a new theme or a component fix reaches both:

- vpsManager's `frontend/src/lib/ui` and `frontend/src/lib/appearance` (plus the theme generator and fonts) move into a **new private repo**, an npm package (working name `family-ui` *(my call)*).
- Both apps depend on it by **git tag** (`github:BasAalders/family-ui#v1.2.0`), so a change reaches an app only when that app moves to the new tag; neither app breaks by surprise *(my call)*.
- Only the look goes in the package: tokens, themes, Looks, appearance settings and page, layout engine, motion, and the generic components (buttons, cards, stat tiles, tables, nav, modals, toasts…). App-specific screens stay in each app.
- What reads and stores settings is injected by each app (vpsManager: browser storage; locaDev: the app's config), so the package has no app-specific code.
- vpsManager's CI and server, and the owner's PC when it builds locaDev, need read access to the package repo (vpsManager CI: the `FAMILY_UI_TOKEN` secret; server and PC: their own git access).
- This **changes vpsManager**: its frontend switches to the package. That is done first, as step 0 of M1, with vpsManager's own checks (`npm run check`, `npm run build`, its tests) passing before locaDev uses the package.

### 6.7 Own tools, detection, PATH switch

- **Downloaded on first run** into the app's data folder (keeps the app small and updates fast) *(my call)*: PHP (NTS x64 builds from windows.php.net, default the newest stable), Composer (`composer.phar` + a `.bat`), Node LTS (zip from nodejs.org), nginx, MariaDB, Meilisearch, Mailpit, cloudflared.
- **Shims folder** `bin\` with `php`, `composer`, `node`, `npm`, `npx`. The `php` shim picks the **site's PHP version** when the current folder is inside a site, else the default *(my call, like Herd)*.
- **Detection**: scan PATH for `php`, `composer`, `node`; show what was found and its version.
- **"Open terminal here"** always gets the site's PHP, Composer and Node first on its PATH, whether or not the PATH switch is on. Until the shims exist (M5, with the PATH switch) it puts the tool folders themselves first. It starts `cmd.exe` in a new console, outside the app's Job Object; on Windows 11 that console opens in Windows Terminal when Windows Terminal is the default terminal app *(M2b call: no `wt.exe` arguments to build)*. **"Open in PhpStorm"** starts `phpstorm64.exe <folder>`, found in the JetBrains Toolbox folders or `Program Files\JetBrains`.
- **PATH switch**:
  - Saves a snapshot of the user PATH **and** system PATH (JSON with timestamp) before any change.
  - Puts `bin\` first on the **user** PATH. *(Changed in M5, §6.14: other folders stay on the user PATH, since `bin\` first already wins there.)*
  - If a conflicting tool is on the **system** PATH (which always wins over the user PATH), it explains this and offers to change the system PATH too, which needs one UAC prompt.
  - **Restore** writes the saved snapshot back exactly. Both broadcast the change to Windows.
  - Tells the owner that open terminals and PhpStorm need a restart to see it.

### 6.8 Share to phone

- **cloudflared quick tunnel** (free, no account) → a random `https://<words>.trycloudflare.com` link. A QR code in the app.
- The tunnel points at a **per-share local nginx server** (own port on 127.0.0.1) serving that site under **any host name**, so Laravel builds links for the trycloudflare address (not `<name>.bas`). It passes `HTTPS=on` to PHP so links are `https://`.
- **Styles/scripts on the phone**: the phone can't reach the Vite dev server. The shared page must load with its CSS/JS (non-goal: live reload on the phone). Builder picks the way (e.g. build assets for the share, or proxy Vite through the share server); it must not leave the project changed after sharing stops.
- **How styles reach the phone** *(my call, 2026-12-18)*: the share server proxies the site's running Vite; nothing is built and the project is not touched. nginx removes the site's Vite origin (`https://<name>.bas:<port>`, read from `public/hot`) from HTML, JS and CSS, so the phone asks the share's own address for Vite's files. Only Vite's own paths (`/@vite/`, `/@id/__x00__` virtual modules, `/@react-refresh`, `/node_modules/.vite/`), asset files under `/resources/` and `/node_modules/`, translations under `/lang/` (`.json` only), and package scripts under `/vendor/` (`.js`, `.mjs`, `.css`; files published to `public/vendor` win) go to Vite. Never `/@id/<path>`: Vite reads any project file through it (found in the M3 review). `/@fs/` and any raw path with `..`, `%2e`, `%2f`, `%5c`, `\`, `/./` or `//` are refused; the query is not checked. Without `public/hot` (built assets, or no Vite) the share serves `public/` and PHP only.
- **The share server**: listens on `127.0.0.1:<port>` (47900–47999, the first free), its own upstream of the site's PHP pool, `HTTPS=on`, `SERVER_PORT=443`, `HTTP_HOST`/`SERVER_NAME` set to the link's host, dotfiles denied, no off page and no control endpoint. cloudflared runs as `tunnel --no-autoupdate --config <data>\cloudflared\config.yml --metrics 127.0.0.1:0 --url http://127.0.0.1:<port>` with an empty `{}` config of its own, in the Job Object. The link is used only if it matches `https://[a-z0-9-]+.trycloudflare.com`.
- Shows "Shared" on the site everywhere; **Stop sharing** ends the tunnel and the link dies. Sharing a site that is off turns it on first.
- Anyone with the link can open the site while it is shared; the app says so once.

### 6.9 Database viewer

Rust side talks to the local MariaDB (e.g. `sqlx`), parameterised queries only, identifiers quoted. Edits update by primary key. Only the app's own local MariaDB, no remote connections *(my call)*.

### 6.10 Self-update (built on the PC)

Like vpsManager's server update: fetch the new commits, build them, swap the program, restart. No GitHub Actions, no releases, no signing key, no token in the app.

- **Source folder:** the app keeps its own clone of `BasAalders/locaDev` (branch `main`) in `%LOCALAPPDATA%\locaDev\source\` *(my call)*, never the owner's own working copy. git uses the PC's own GitHub access (Git Credential Manager or SSH key), for the private `locaDev` and `family-ui` repos alike.
- **First install:** `scripts/install.ps1` *(my call)* checks the build tools, clones into the source folder, builds and runs the installer. The same script is the way back if a build ever leaves the app unable to start.
- **Build tools needed on the PC:** Git, Node LTS (npm 11), Rust via rustup (the repo's `rust-toolchain.toml` picks the version), and the Visual Studio C++ Build Tools. Settings lists what is missing, with the `winget` command to install it; the app does not install them itself *(my call)*. One-time ~5–7 GB, plus a few GB for the build folder.
- **Check:** on start and hourly *(my call)*, `git fetch`. New commits on `main` → "New version available" with their subjects (at most 20, then "and N more").
- **Update:** the build runs in the source folder while the old version keeps running, at below-normal priority so sites stay responsive *(my call)*, with the log shown live. `git reset --hard origin/main` (the source folder is the app's own), `npm ci` in `frontend`, `tauri build --no-bundle`. A failed build changes nothing: the old version keeps running and the error is shown.
- **Swap:** after a good build, stop everything cleanly, remember the sites that were on, rename the running `locadev.exe` to `locadev.previous.exe`, copy the new one in, start it, exit. The new one waits for the old one to exit, then turns those sites back on.
- **Going back:** `locadev.previous.exe` stays in the install folder; starting it runs the previous version *(my call)*.
- Version number: `0.1.<number of commits on main>`, plus the short commit hash in Settings *(my call)*.
- Data and settings live outside the install folder and survive updates.
- No CI for locaDev on GitHub *(my call)*: tests run in each work session and the build on the PC is the real build check.

### 6.11 Files and data

- App installed per user (Tauri NSIS installer, no admin).
- Data in `%LOCALAPPDATA%\locaDev\`: `bin\` (shims), `tools\` (PHP versions, Node, nginx, …), `data\` (MariaDB, Meilisearch, Mailpit), `certs\`, `logs\`, `config.json` (sites, settings), `path-backups\`, `source\` (the app's own clone for self-update, §6.10).
- Settings and sites in one JSON file *(my call: no database needed for a single-user desktop app)*.

### 6.12 Use locaDev's services in an existing project's `.env` (owner request, 2026-12-18; designed 2026-12-18, built before M4)

The owner wants a **per-site switch** that points an existing project's `.env` at locaDev's own services, plus a way back. Every other value in the file stays as it was. It is for projects cloned from elsewhere (Sail, another PC): they run here without hand-editing `.env`, and can go back later. A site whose `.env` says `DB_HOST=mysql` today gets "locaDev does not start MariaDB for it"; with the switch on it uses locaDev's MariaDB.

This is a change the owner asks for with a switch, so it doesn't break the anti-goal "changing an existing project's files behind the owner's back" (§2).

**Approaches.** A: Restore puts the whole kept file back (simple, but anything added to `.env` while the switch was on is lost). **B (owner's pick):** Restore puts back only the values locaDev changed; other edits survive.

**What the owner sees.** On the site's details page, a card **"Use locaDev's services"** with a switch. Off: it lists what it would change (`DB_HOST  mysql → 127.0.0.1`, …). On: it lists what it changed. With no `.env` the switch is disabled ("This project has no .env"). With nothing to change it says "This .env already uses locaDev's services" and the switch is disabled while off.

**Switch on** changes only these keys, and only when their value differs:

| When | Keys |
|---|---|
| always | `APP_URL=https://<name>.bas` |
| `DB_CONNECTION` is `mysql` or `mariadb` | `DB_HOST=127.0.0.1`, `DB_PORT=3306`; `DB_SOCKET=` if it has a value (a socket wins over the host) |
| `SCOUT_DRIVER=meilisearch` | `MEILISEARCH_HOST=http://127.0.0.1:7700` (the key stays: Meilisearch without a master key ignores it) |
| `MAIL_MAILER=smtp` | `MAIL_HOST=127.0.0.1`, `MAIL_PORT=1025`; `MAIL_USERNAME`, `MAIL_PASSWORD`, `MAIL_ENCRYPTION`, `MAIL_SCHEME` become `null` if they have a value (Mailpit has no login or TLS) |

- `DB_USERNAME`/`DB_PASSWORD` stay: locaDev already makes that user on its MariaDB (§6.4). `DB_CONNECTION=sqlite` stays sqlite. Redis, and anything else, is left alone (locaDev runs no Redis).
- The key's line that counts (the last `KEY=…` or `export KEY=…`, as Laravel reads the file; comments are skipped) is replaced by `KEY=value`; a missing key is added at the end. Line endings are kept.
- **The kept values live in the data folder**, `env-backups\<site>.json`, never in the project, so they can't end up in git *(my call)*. It holds, per changed key, the original line (or "was missing") and the value written, plus the whole original file and the file as locaDev wrote it. The switch reads as on while that file exists for the site's folder.
- The kept file is written first; if `.env` can't be written, it is deleted again.
- The new `.env` is written to a temp file in `storage\logs` (Laravel's `.gitignore` ignores it; next to `.env` if there is no such folder), then renamed over `.env`, so a crash never leaves half a file *(my call)*.
- Refused, changing nothing: a `.env` that isn't UTF-8 text, a `.env` that is a link to another file, and a `.env` with nothing to change.
- A kept file left under the site's name for another folder is moved aside (`<site>.old-<n>.json`), never overwritten *(my call)*.
- If the site is on, it is turned off and on again so its processes and services pick up the change (a share ends) *(my call)*.
- If Laravel's config is cached (`bootstrap\cache\config.php` exists), the card says so: `.env` changes don't apply until `php artisan config:clear` *(my call: locaDev doesn't run it)*.

**Switch off (Restore):**
- If `.env` is exactly as locaDev wrote it, the original file is put back byte for byte.
- Otherwise each changed key goes back on its own: if its line still has the value locaDev wrote, the original line comes back (or the line is removed if locaDev added it). If the owner changed or removed it, it is left as it is and Restore says which keys it left.
- If `.env` is gone, the original file is written back.
- Then the kept file is deleted, and the site restarts if it is on.
- **Removing a site** restores its `.env` *(my call)*, so a forgotten project isn't left pointed at locaDev. If its `.env` can't be put back, the site isn't removed and the owner is told why.

Not in scope: Redis, switching sqlite to MySQL, `VITE_*`/`SESSION_DOMAIN` keys, running `config:clear`.

### 6.13 Dashboard and Databases details (M4, 2026-12-18)

Plan: `docs/superpowers/plans/2026-12-18-m4-dashboard-databases.md`. All *(my call)*.

**Dashboard**
- Sampled every 5 s, always; the last 180 samples (15 min) are kept. One process-list refresh costs a few ms, so the idle budget (§8) holds.
- CPU % is a share of the **whole PC** (one-core percent ÷ logical CPUs), like Task Manager. RAM is the working set. Processes are read without their threads (on Linux, `sysinfo` otherwise lists each thread with the whole process's memory).
- Rows: **locaDev** (the app, its window and its untracked runs such as Install), **Web server**, one row per **PHP pool** (shared by sites, so not split), **MariaDB / Meilisearch / Mailpit**, and **one row per site that is on** (its Vite, queue, tunnel). Each process counts once, in its nearest tracked ancestor; a reused PID (started before its "parent") is never counted.
- Site rows have their on/off switch. Service rows have **no switch** and say which sites use them: services follow the sites (§6.4). *Owner to confirm: §5.4 says "each with its switch".*
- Two graphs: total CPU % and total RAM (MB), drawn with family-ui's `LineChart`. *To check on the PC: with Motion on Full its newest-point pulse and slide cost CPU while the page is open (2 cores under Xvfb without a GPU); if WebView2 shows the same, stop those animations in family-ui.* Sidebar (owner's ask, 2026-12-18): Dashboard and Sites on top, Databases and Mail under a small "Tools" heading, Settings pinned to the foot of the sidebar; the app still opens on Sites.

**Databases**
- Only while **locaDev's own** MariaDB process runs; never whatever else listens on 3306. Every connection checks the server's `@@datadir` is locaDev's own data folder and refuses any other server. Off: "MariaDB is off" with **Start MariaDB**, which keeps it running while the page is open and lets go when the owner leaves the page. Holds name their holder (New site, Databases), so one letting go never stops MariaDB under the other.
- `information_schema`, `mysql`, `performance_schema` and `sys` are hidden.
- 50 rows a page; click a header to sort (ascending, descending, none); search finds rows where any non-binary column contains the text. Cells are read as MariaDB's text for them.
- Binary columns show "(binary, N bytes)" and can't be edited or searched. Read-only, with the reason shown: views, tables without a primary key, tables with a binary key.
- Edit a cell **in place** (owner's ask, 2026-12-18): clicking it turns it into a text box; Enter saves, Shift+Enter is a new line, Escape or clicking away cancels without saving; nullable columns get a NULL button beside the box; nothing is written if the value didn't change; MariaDB's error shows under the box, which stays open. The row a write or delete targets is fixed when the owner clicks it, and the key goes to the app as named columns, which must match the table's key. Add row (each field Default / Value / NULL; a field starts at Default only when the column fills itself, auto-increment or a default, otherwise at Value), delete row (a button at the start of the row; the confirm names the row by its key). Every write targets one row by its full primary key with `LIMIT 1`; if the row is gone, the page says so and changes nothing. MariaDB's own error messages are shown as they are.

### 6.14 Tools, Settings and Appearance details (M5, 2026-12-18)

Plans: `docs/superpowers/plans/2026-12-18-m5a-php-and-tools.md` and `2026-12-18-m5b-settings-and-appearance.md`. All *(my call)* unless marked.

**PHP versions (M5a)**
- Offered: the versions in PHP's own Windows list (`releases.json`, PHP's supported releases). Older versions are not offered.
- **Install** uses setup's download, checksum and unpack. One PHP job at a time; it waits for (is refused during) an update or a New site run, and the other way round.
- **Update** appears when the list has a newer patch (8.4.15 → 8.4.16). It keeps the version's `php.ini`. **Update and Remove are refused while sites that are on use that version** (the message names them). **Remove** is also refused for the default version and for a version any site uses.
- **Per-site PHP**: a picker on the site's details page, installed versions only; a site that is on restarts. **Default PHP**: "Make default" on the PHP page (and in Settings); existing sites keep their own version.

**`php.ini` (M5a)**
- Edited **in place**: locaDev changes only the lines it manages (`memory_limit`, `upload_max_filesize` with `post_max_size` as one "Upload size", `max_execution_time`, and `extension=` lines). Every other line, including the owner's own, stays.
- The extensions list is the DLLs in the version's `ext\` folder. `opcache` and `xdebug` are `zend_extension=`.
- After a change, `php -c <php.ini> -m` must run without "Unable to load"; otherwise the old file is put back and the error is shown (the `nginx -t` rule, for PHP). A running pool restarts.
- **Edit php.ini** opens it in Notepad. For a version that is running, **Restart PHP 8.4** picks up hand edits.

**Shims (M5a)**
- A small console program, `locadev-shim.exe` (crate `crates/shim`), is built from the app's source folder by the update and `install.ps1`. If it is missing, the PHP page offers **Build PATH tools** (one `cargo build`).
- It is copied into `bin\` as `php.exe` and `node.exe`. `composer.bat`, `npm.cmd` and `npx.cmd` in `bin\` call those.
- The app writes `bin\shims.json`: the default PHP, and each site's folder and PHP version. `php` runs the version of the site whose folder holds the current folder (the deepest one), else the default. A version that isn't installed gets a one-line message naming it.
- **Open terminal here** puts `bin\` first once the shims exist (§6.7).

**Detection and the PATH switch (M5a)**
- Detection reads the user and system PATH from the registry (not the app's own, possibly old, environment), expands `%VARS%`, and lists folders with `php.exe`, `node.exe` or `composer` (`.bat`/`.phar`), with the version (`-v`, 5 s limit). locaDev's own folders are skipped.
- **Switch on:** saves the snapshot (user and system PATH, with their registry type) in `path-backups\<time>.json`, then puts `bin\` first on the user PATH. **Other folders are not removed from the user PATH** (changes §6.7): `bin\` first already wins there, and removing a folder such as `scoop\shims` would hide every other program in it too. Folders it shadows are listed.
- **System PATH:** folders on it with `php`, `node` or `composer` still win. The PHP page lists them, with how many other programs each holds. **Also fix the system PATH** (one UAC prompt) runs the elevated helper, `locadev --path-system-on`. It takes no paths or text: it saves the current system PATH under `HKLM\SOFTWARE\locaDev` (writable only by admins), then removes the system PATH folders that hold those tools.
- **Restore:** the user PATH goes back exactly as saved. If it changed since the switch, the confirm lists the folders that will be lost. The system PATH, if it was changed, comes back from the `HKLM` copy (`locadev --path-system-restore`, one UAC prompt), never from the data folder. Both broadcast the change to Windows. The page says open terminals and PhpStorm need a restart.

**Settings (M5b)**
- Default PHP (select), projects folder (folder picker; must be an absolute path), **start with Windows** (`HKCU\...\Run` value `locaDev` = `"<locadev.exe>" --autostart`; it then starts in the tray without opening the window), ports (read-only: each port, what it is for, and whether it is free, locaDev's own or taken), data folder (read-only) with **Open**, **Open logs folder**, and updates as now.

**Appearance (M5b)**
- A page `/appearance`, in the sidebar's foot above Settings: Look, Theme (with "Match my computer" and its light and dark themes), Navigation, Surfaces (cards, tiles, tables, corners), Density, Text size, Motion, Page layouts, and **Reset to Classic** with Undo. It is built from family-ui's appearance parts. Choices are kept in the window's storage, as now.
- **Sites page layouts:** List (mockup A, default), **Cards** (B) and **Split** (C: sites on the left, the chosen site's details on the right). They can be chosen on the Sites page (family-ui's layout menu) or on Appearance.
- *As built (M5b):* **Navigation Top** puts the same items in one row above the page (main items, then Tools, Appearance and Settings on the right; icons only, with names as tooltips, under 900 px); **Rail** shows icons with names as tooltips. **Split** keeps the chosen site in the URL (`/?site=shop`), falls back to the first site when that one is gone, and shows the List under 900 px window width; its right pane is the details page without the back link. **Cards** show on/off and PHP, not the processes (the list has no process data). Settings' ports: "locaDev" when locaDev's own process holds the port, "free", or "used by another program"; the Turn on button's port reads "locaDev" unless its server failed to start.

## 7. Security

- Everything listens on `127.0.0.1` only.
- The **"Turn on" button** on the off page calls the app. Any website the owner visits could also try to call a local address, so the control endpoint: accepts only requests whose `Origin` is `https://<site>.bas` of a known site, only does "turn this site on", and needs a token embedded in the off page. All other control goes through Tauri's own app channel, never over HTTP.
- The elevated hosts helper accepts no paths or text from outside: it reads the site list from the app's own config and writes only the managed block.
- Never build shell command strings: `std::process::Command` with argument lists (vpsManager rule).
- Self-update runs only the app's own fixed commands on its own source folder (no shell strings); it builds code from the owner's own repo, the same trust as vpsManager's server update.
- Shared sites are public while shared; nothing else is reachable through the tunnel.

## 8. Performance budgets *(my call)*

- App idle (window closed or minimised, no sites on): < 60 MB RAM, ~0% CPU. nginx + Mailpit idle: < 30 MB together.
- UI feels instant; turning a site on shows progress within 100 ms.

## 9. Testing

- Rust unit tests for: hosts block rewrite, nginx template rendering, `composer.json` dev-script parsing, `.env` reading, PATH snapshot/restore, version comparison.
- Frontend: same checks as vpsManager (`npm run check`, `npm run build`, vitest).
- No GitHub Actions for locaDev (owner chose no paid minutes): the checks above run in each work session; the build on the PC is the full Windows build.
- The owner tests by updating through the app's own update button.

## 10. Milestones (owner agreed order)

1. **M1 Foundation**: step 0, the shared look package extracted from vpsManager (§6.6); then the Tauri app with the family look (default theme), Sites page (Add folder, on/off, off by default), `.bas` + HTTPS + hosts file, nginx + the app's own PHP (one version), off page, process tracking with Job Object, **self-update that builds on the PC**, first-run download of tools.
2. **M2 Laravel workflow**, in two parts *(my call, owner agreed 2026-12-17)*, each ending usable through self-update:
   - **M2a Sites that run**: tool downloads for Composer, Node, MariaDB, Meilisearch and Mailpit; services from `.env` (MariaDB, Meilisearch; Mailpit always, Mail in the nav); turning on runs `composer dev` parts minus `artisan serve`, Vite over HTTPS, the app's own log view; Install button for missing `vendor`/`node_modules`; site details with its processes and live output.
   - **M2b New site and shortcuts**: New Laravel site with its choices (§6.5), Open terminal here, Open in PhpStorm.
3. **M3 Share to phone**: cloudflared tunnel, QR code, working styles on the phone.
4. **M4 Dashboard + Databases**: CPU/RAM per service and site, history graph; table viewer and row editor.
5. **M5 Tools + Settings**: PHP manager (versions, extensions, `php.ini`, per-site PHP), detecting existing tools, PATH switch + Restore, Settings page, full Appearance page and alternative page layouts.
   - **M5a PHP and tools** *(my call, 2026-12-18)*: PHP manager, per-site PHP, detection, shims, PATH switch + Restore.
   - **M5b Settings and Appearance**: Settings page, Appearance page, Sites page layouts.
6. **M6 Other project types**: plain PHP, WordPress, Node.
   - **M6a Site types, plain PHP, Node** *(built 2026-12-19)*: every site has a type (detected, changeable on the details page, a badge on the Sites page); PHP sites get a **Start MariaDB with this site** switch; Node sites run `npm run dev` on a stored port 3100–3199 behind nginx (WebSockets, a "starting" page); **New site** chooser with **New Node app** (Next.js, Nuxt, Vite + React/Vue/Svelte). Details: `2026-12-19-m6-other-project-types-design.md` ("As built (M6a)").
   - **M6b WordPress**: WP-CLI, WordPress sites, New WordPress site, Bring in a database.

7. **M7 Developer features and the full vpsManager look** *(owner picked, 2026-12-21; built 2026-12-22)*: Xdebug switch, Database snapshots, Redis, Dumps, Command palette, Proxy any port, Scheduler and commands, Logs, .env editor, Git on sites, Doctor, and every Appearance option vpsManager has. Details: `2026-12-21-m7-developer-features-design.md`.
8. **Site backups** *(owner approved, 2026-12-25)*: files and database together, for a week or kept. Details: `2026-12-25-site-backups-design.md`.

Each milestone gets its own plan before work starts and ends usable and testable through self-update.

## 11. Open questions (owner to answer)

- None open.

Answered on 2026-12-18: the `.env` switch (§6.12) restores only what it changed, and is built before M4. Answered on 2026-12-17: closing keeps the app in the tray (§5.7); the look is one shared package (§6.6).

## 12. Decisions made by Claude (owner may override)

Every *(my call)* above, in short: working name locaDev; off page; mockup layouts as page layouts; no auto-restart of crashed processes; nginx; 4 php-cgi workers per version; pail replaced by the app's own log view; fallback dev processes; Install button for missing dependencies; MariaDB for "MySQL"; first-run download of tools; `php` shim follows the site's PHP version; no live reload on the phone; read-only tables without primary key; local MariaDB only; 15-minute graph; package name `family-ui`, pinned by git tag; hourly update check; version `0.1.<commits>`; app's own source folder; `install.ps1`; build tools listed not installed; below-normal build priority; `locadev.previous.exe` to go back; no locaDev CI; JSON config; per-user install; no code signing; budgets in §8; start with Windows off by default; sites off when the app starts; default projects folder; site name rules; M4: 5 s samples, CPU as a share of the whole PC, service rows without a switch, Databases page holds MariaDB while open, system databases hidden, binary columns read-only (§6.13). M5: M5a/M5b split; PHP versions from PHP's own list; Update/Remove refused while in use; `php.ini` edited in place and checked with `php -m`; shims as one small console program; user PATH keeps its other folders; system PATH backup in `HKLM`; ports read-only in Settings; `--autostart` to the tray; Sites layouts List/Cards/Split; Top navigation as one row without a "More" menu; Split falls back to List under 900 px (§6.14).

## 13a. M2 approaches

| | New Laravel site | Trade-off |
|---|---|---|
| **A (chosen, my call)** | `composer create-project` with the package the installer would pick, then the app's own steps | Only the app's own PHP and Composer; no extra global tool; each step is the app's, so progress and failures are exact. Has to follow the installer when Laravel changes it. |
| B | Install `laravel/installer` and run `laravel new` | Always current; but its questions are interactive, it is one more tool on PATH, and progress is one long output. |
| C | The app's own project template | Drifts from Laravel at once. Dropped. |

| | Vite over HTTPS | Trade-off |
|---|---|---|
| **A (chosen, design)** | Site certificate given to Vite through environment variables | No project change; Vite serves `https://<name>.bas:5173`. |
| B | nginx proxies Vite under the site's own address | Works with any Vite setup, but needs WebSocket proxying and a path per site; only worth it if A fails. |

## 13. Left to the builder

- mkcert vs `rcgen` for the local CA (must work in Chrome, Edge and Firefox).
- The exact way the shared page gets its assets (§6.8), within the stated rules.
- Confirming the Vite HTTPS env vars against the current laravel-vite-plugin.
- Download URLs, pinned versions and checksums of the bundled tools.
- Crate choices (process/Job Object handling, `sysinfo`, the `mysql` crate (not `sqlx`), Tauri plugins), within vpsManager's conventions.
