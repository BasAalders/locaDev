# M7 — Developer features and the full vpsManager look

Design, 2026-12-21. Extends the main spec (`2026-12-17-locadev-design.md`). The owner picked the features (2026-12-21) and asked for the app to be finished in one long session, without questions in between. Calls marked *(my call)* are Claude's; the owner may override them.

## Why

locaDev already runs every project type. What is left is the daily convenience a developer gets from Herd Pro or Laragon: debugging, database safety nets, Redis, dumps, quick keyboard access, logs, and checks that say what is wrong. And the owner wants locaDev to look and feel like vpsManager in every respect it can be styled.

## Features

Each feature keeps the Hard rules (CLAUDE.md): 127.0.0.1 only, argument lists only, `nginx -t` with rollback, every child in the Job Object, empty/loading/error states on every screen.

### 1. Xdebug switch

- Xdebug is a per-**PHP-version** switch, because sites on one version share one php-cgi pool *(my call: a per-site pool per site is too costly)*.
- The PHP page gets an **Xdebug** switch per installed version. The site's details page shows "Xdebug: on for PHP 8.4" with the same switch, saying it applies to every site on that version.
- First use downloads Xdebug's Windows DLL for that PHP version (from xdebug.org, the official Windows builds, nts x64, matching the PHP build's compiler), into `tools/php/<v>/ext/php_xdebug.dll`. A pinned version; checksum pinned when the builder can fetch the file, else checked against a hash published by the project, else recorded as unpinned with a ruling.
- On: `zend_extension=xdebug`, `xdebug.mode=debug,develop`, `xdebug.start_with_request=trigger`, `xdebug.client_host=127.0.0.1`, `xdebug.client_port=9003`. Off: the line is commented out. Then that version's pool restarts. The terminal's `php` uses the same `php.ini`, so `php -dxdebug.start_with_request=yes artisan …` debugs too.
- A line under the switch: "Start debugging with the Xdebug helper extension or `?XDEBUG_TRIGGER=1`. PhpStorm listens on port 9003."

### 2. Database snapshots

- A **Snapshots** card on the details page of every site with a local database (Laravel/PHP `.env` with mysql/mariadb, WordPress `wp-config.php`).
- **Take snapshot**: `mariadb-dump --single-transaction --routines --triggers <db>` into `<data>\snapshots\<site>\<db>-<YYYYMMDD-HHMMSS>.sql`, with an optional label (stored in the file name, safe characters only).
- The list shows time, label, size. **Restore** asks first, takes an automatic "before restore" snapshot, then drops and re-creates the database and loads the file through the `mariadb` client's stdin. **Delete** removes the file.
- MariaDB is started for the job if it is off (held as its own holder, released at the end).

### 3. Redis

- A new service like Meilisearch: Redis for Windows from a maintained build (the builder picks the official-looking source with releases on GitHub; pinned version and sha256).
- Runs when a site that is on has `.env` `REDIS_HOST` local (`127.0.0.1`/`localhost`) **and** one of `CACHE_STORE`, `CACHE_DRIVER`, `SESSION_DRIVER`, `QUEUE_CONNECTION`, `BROADCAST_CONNECTION` set to `redis` *(my call)*.
- `--bind 127.0.0.1 --port 6379 --protected-mode yes --dir <data>\data\redis`, in the Job Object. Dashboard row, ports list, setup offers it with the other tools.
- The `.env` switch (§6.12) also maps Sail's `REDIS_HOST=redis` to `127.0.0.1`.

### 4. Dumps

- A **Dumps** page in the nav (Tools): `dump()` and `dd()` output from any site appears there, newest first, with the site, file and line, and the time. **Clear**.
- How: locaDev runs one small dump server on `127.0.0.1:9912` (Symfony VarDumper's server protocol) with its own PHP and its own copy of `symfony/var-dumper` (installed by Composer into `tools/dumps` on first use). Each site's nginx PHP block sets `fastcgi_param VAR_DUMPER_FORMAT server;` and `VAR_DUMPER_SERVER 127.0.0.1:9912` while **Send dumps to locaDev** is on (per site, details page; default off *(my call)*). When the server is not running, VarDumper falls back to the normal in-page dump, so nothing breaks.
- The server writes each dump as a JSON line (`site`, `file`, `line`, `time`, `html`) to `logs\dumps.jsonl` (kept to the last 500). The page tails it and shows the HTML in a sandboxed frame.

### 5. Command palette

- **Ctrl+K** (and a search button in the top bar) opens a palette: every site (open, turn on/off, terminal, PhpStorm, folder, details), every page, New site, Add folder, and the appearance actions vpsManager's palette has (theme, Look, page layouts, motion, collapse sidebar). Fuzzy search, arrow keys, Enter.
- Frontend only; uses the existing commands.

### 6. Proxy any port

- A fifth site type **Proxy**: `https://<name>.bas` → `http://127.0.0.1:<port>`, for a Docker app, a Go server, anything already running. No processes, no services. WebSockets pass through (the Node template).
- **New site → Proxy**: name and port (1–65535, not one of locaDev's own ports). The details page shows and edits the port. The site is added **on** *(my call: there is nothing to start)*. Share is disabled with the Node reason.

### 7. Scheduler and commands

- Laravel sites: **Run the scheduler** switch on the details page; while the site is on it runs `php artisan schedule:work` as a dev process with its own tab.
- A **Commands** tab on the details page: the project's `package.json` scripts and Composer scripts as buttons, plus a box for an Artisan command (`migrate`, `make:model Post -m`). The box is split into words (quotes group) and run as `php artisan <words>` with the site's PHP, argument list only. Output streams into the tab; **Stop** kills it. One command per site at a time.

### 8. Logs

- The details page's **Logs** tab gains sources: laravel.log (as today, Laravel only), **nginx errors** and **nginx access** for this site (each site's server block writes `logs\sites\<site>\nginx-error.log` / `nginx-access.log`), and **PHP errors** (the version's `php-errors.log`, `error_log` in php.ini).
- Live tail, a search box that filters lines, **Clear** (empties the file), **Open file**.

### 9. .env editor

- Details page, Laravel/PHP/Node sites with a `.env`: **Edit .env** opens an editor (monospace text area with line numbers). **Save** writes the file atomically after copying the old one to `<data>\env-backups\<site>-<time>.env`; refused if the file changed on disk since it was opened (shows "changed outside locaDev, reload?"). After saving a site that is on: **Restart site** is offered.
- No `.env` but a `.env.example`: **Create .env from .env.example**.

### 10. Git on sites

- Each site row/card shows the branch and a dot with the number of changed files when the folder is a git repo and `git` is on the PATH. Read with `git -C <folder> status --porcelain=v1 --branch` (one call), every 30 s while the Sites page is open and on focus.
- Details page: branch, ahead/behind, changed files list (first 50), **Pull** (`git pull --ff-only`, output shown), **Fetch**.
- No git found: nothing is shown.

### 11. Doctor

- A **Doctor** page (bottom of the nav, above Settings): checks with ok / warning / problem and a fix button when locaDev has one.
  - Web server: nginx running, `nginx -t` passes. Fix: Restart web server.
  - Ports 80, 443, 3306, 6379, 7700, 1025, 8025, 9912: free or locaDev's.
  - Hosts file: every site's name resolves to 127.0.0.1. Fix: Write hosts file (the elevated helper).
  - Certificates: the CA is trusted; each site's certificate exists and is valid for more than 30 days. Fix: Renew certificates.
  - Tools: every setup part present. Fix: Set up.
  - PHP: each site's PHP version installed.
  - PATH switch: locaDev's `bin` first, if the switch is on.
  - Disk space of the data folder's drive (> 2 GB free).
- **Check again**. The Dashboard shows a one-line warning with a link when a check is a problem.

### 12. The full vpsManager look

Everything vpsManager's Appearance has that locaDev lacks (owner's pick: everything):
- Its four other Looks (Aurora, Harbor, Office, Operator), adapted to locaDev's slots.
- Theme cards with colour chips, description and "New" badge; navigation as Miniature cards.
- The quick theme switch (ThemeToggle) in the top bar, and a collapsible sidebar (remembered).
- Page layouts for the Dashboard (block layout via `PageLayout`, with a LayoutMenu), the site details page (menu side/top, header simple/hero), Databases; LayoutMenu on those pages.
- The motion demo with explanation and Play again; count-up numbers and row reveal on the Dashboard and Sites page (respecting Motion and reduced motion).
- The sticky section contents list on wide screens.
- Appearance actions in the command palette (feature 5).

## Non-goals

- A custom theme editor or theme import/export (vpsManager has none either).
- Xdebug per site, Redis clusters, Redis for non-Laravel sites' own config.
- Git commit/push from locaDev (PhpStorm does that).

## Milestone split *(my call)*

M7 is built in parallel parts, each on its own worktree branch, merged into `claude/lucid-mendel-e1ht5l`:
- **M7a Services**: Xdebug, Redis, Dumps.
- **M7b Sites**: Proxy, Logs, Doctor.
- **M7c Project tools**: Scheduler and commands, Git, Database snapshots, .env editor.
- **M7d Look**: Command palette, the full vpsManager look.

Plan: `docs/superpowers/plans/2026-12-21-m7-developer-features.md`.
