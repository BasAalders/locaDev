# M6 — Other project types: plain PHP, Node, WordPress

Design, 2026-12-19. Extends the main spec (`2026-12-17-locadev-design.md`, §10 item 6). Calls marked *(my call)* are Claude's; the owner may override them.

## Why

The owner wants to drop Herd/Laragon entirely: every local project, not only Laravel, should live in locaDev (owner, 2026-12-19). Success: an old PHP site, a WordPress site (new or copied from a server) and a Node app each run at `https://<name>.bas` from locaDev, with the same on/off switch, details page, terminal and PhpStorm shortcuts as a Laravel site.

## Goals

1. **Site types.** Each site has a type: **Laravel**, **PHP**, **WordPress** or **Node**. Add folder detects it; the details page shows it and lets the owner change it.
2. **Plain PHP** sites work as today, plus MariaDB when the site needs it.
3. **Node** sites: turning on runs the project's `npm run dev` and serves it at `https://<name>.bas`, live reload included.
4. **New Node app** (owner, 2026-12-19): Next.js, Nuxt, or Vite (React, Vue, Svelte), made with the framework's own create command.
5. **New WordPress site** (owner, 2026-12-19): downloads WordPress, makes its database and `wp-config.php`, installs it with an admin user; the owner can log in at once.
6. **Bring in a WordPress copy with its database** (owner, 2026-12-19): load a `.sql` export into the site's database and change the old address to `https://<name>.bas`.

## Non-goals

- Share to phone for Node and WordPress sites in M6 *(my call)*: WordPress builds links from the address in its database, so a shared WordPress page links back to `<name>.bas`; Node needs its own proxy rules for the tunnel. The Share button is shown disabled with that reason. Laravel sharing is unchanged.
- Other Node project kinds (Express API, Astro, Remix…) in **New Node app**. Any existing Node project with a `dev` script can still be added and runs.
- WordPress Multisite, and importing a site's `wp-content` files (the owner copies the folder; locaDev only handles the database).
- Production builds (`npm run build` + `start`) for Node sites: locaDev runs the dev server only.

## Anti-goals

- locaDev changes files in an **existing** project behind the owner's back (main spec §3). Allowed: files of projects locaDev creates, and the database import the owner starts (which may also fix the address in `wp-config.php`, after a backup copy; see Bring in a database).
- A WordPress import that silently breaks the site's settings (a plain text replace breaks WordPress's packed settings; that is why the address change goes through WP-CLI).
- Anything listening beyond `127.0.0.1`, or a command built as a shell string.

## Approaches (picked in the conversation)

**WordPress setup and import**

| | | Trade-off |
|---|---|---|
| **A (owner's pick)** | Bundle **WP-CLI** (`wp-cli.phar`) and run it with the site's PHP for download, config, install, database import and `search-replace` | WordPress's own tool; `search-replace` handles WordPress's packed (serialized) settings. One more tool in setup (~7 MB); locaDev follows WP-CLI's output. |
| B | locaDev's own code: zip from wordpress.org, write `wp-config.php`, post the install form, import with MariaDB, own serialized-data replace | More code to keep; real risk of breaking an imported site's settings. Dropped. |

**Node serving** (one sensible way): locaDev gives each Node site a free local port and runs `npm run dev` on it; nginx proxies `https://<name>.bas` to that port, WebSocket upgrades included (live reload). Giving the Node app its own HTTPS was dropped: it means changing each project's config.

**Milestone split** *(my call)*, like M2 and M5, each part ending usable through self-update:
- **M6a**: site types, plain PHP with MariaDB switch, Node sites (existing and New Node app).
- **M6b**: WP-CLI, WordPress sites (existing, New WordPress site, Bring in a database).

## Design

### Site types (M6a)

- `config.json` sites gain `kind`: `laravel | php | wordpress | node`. A site saved before M6 has none and is detected on start, then saved *(my call)*.
- **Detection** at Add folder (first match wins): `artisan` file → Laravel; `wp-config.php` or `wp-load.php` in the folder itself → WordPress; `package.json` with a `dev` script and no `composer.json` and no `index.php` → Node; otherwise → PHP.
- The details page shows the type with a **Change type** select (an odd project that was guessed wrong). Changing it on a site that is on restarts it.
- The Sites page shows the type as a small badge next to the name (List, Cards, Split).
- What each type runs when turned on:

| Type | Web server | Processes | Services |
|---|---|---|---|
| Laravel | PHP (as today) | queue, Vite, log view (as today) | from `.env` (as today) |
| PHP | PHP, web root `public/` if it exists | none *(my call: a plain PHP project's Vite serves http://localhost, which an https page blocks; Laravel's HTTPS trick needs laravel-vite-plugin. Left out of M6)* | from `.env` if present; else the **Start MariaDB with this site** switch |
| WordPress | PHP, web root = folder, WordPress rules | none | MariaDB always |
| Node | proxy to the site's port | `npm run dev` | none, unless `.env` asks (as Laravel) |

- **Start MariaDB with this site** (PHP sites without `.env`) is stored per site (`mariadb: true`). It never creates a database; the site's own config names it *(my call)*.
- The **Use locaDev's services** `.env` switch (main spec §6.12) is shown for **Laravel sites only**: its keys are Laravel's *(my call)*.

### Plain PHP (M6a)

- nginx: today's PHP vhost. `index.php` for unknown paths stays (works for most front-controller sites; plain `.php` files are served as themselves).
- The details page has no queue/Vite/log rows unless they apply.

### Node sites (M6a)

- **Port**: each Node site gets a port from 3100–3199, the first free one, stored on the site (`port`) so it stays the same between runs *(my call)*. A taken port at turn-on: the next free one is used and saved; the details page shows it.
- **Start**: the site's `npm run dev` with the app's own Node, in the site folder, in the Job Object, with the environment `PORT=<port>`, `HOST=127.0.0.1`. Frameworks that ignore `PORT` get their own flag added after `--`: Vite `--port <port> --strictPort --host 127.0.0.1`; Next `-p <port> -H 127.0.0.1`; Nuxt reads `PORT`/`HOST` *(builder to confirm each against the current versions; the framework is read from `package.json` dependencies)*. An unknown framework gets `PORT` only, and the details page says so if nothing answers on the port.
- **nginx**: the site's `https://<name>.bas` server proxies to `http://127.0.0.1:<port>`, passing `Host`, `X-Forwarded-Proto https`, `X-Forwarded-For`, and WebSocket upgrade headers; long read timeout for live reload. While the dev server is not answering yet, nginx shows a "starting" page *(my call)*, not a bare 502. Rendered config checked with `nginx -t` and rolled back on failure (as every nginx change).
- **Vite's host check**: newer Vite refuses unknown `Host` headers. locaDev sets `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS=<name>.bas` in Vite's environment *(builder to confirm this variable on the current Vite; fallback: proxy with `Host: localhost`)*. No project file is changed.
- `node_modules` missing → the Install button (as Laravel's npm install).
- Output tab: `npm run dev`'s output, as Laravel's Vite tab.

### New Node app (M6a)

```
New Node app
  Name        [ shop      ]   → https://shop.bas
  Framework   (•) Next.js  ( ) Nuxt  ( ) Vite + React  ( ) Vite + Vue  ( ) Vite + Svelte
                                   [Cancel]  [Create]
```

- A second header button next to New Laravel site becomes a **New site** menu: Laravel, WordPress (M6b), Node app *(my call: three buttons crowd the header)*.
- Create runs the framework's official command non-interactively with the app's own Node (`npx`/`npm create`), in the projects folder, with TypeScript and the framework's defaults (no questions): Next `create-next-app@latest <name> --yes`, Nuxt `nuxi@latest init <name>` with its non-interactive flags, Vite `create-vite@latest <name> --template react-ts|vue-ts|svelte-ts` *(exact flags: builder to confirm; a create command that still asks a question fails with its output rather than hanging — stdin closed)*. Then `npm install` if the create command didn't, then the site is added (one UAC prompt) and left **off**.
- Progress, Cancel, failure (Delete folder / Add as site anyway), one job at a time and the gate with Update/PHP jobs: as New Laravel site (§6.5). Steps: Create project · npm install · Add site.

### WordPress sites (M6b)

- **WP-CLI** is a new setup tool: `wp-cli.phar` from WP-CLI's official release, pinned with its published checksum like the other tools; run as `php wp-cli.phar …` with the site's PHP version, argument lists only. Setup offers it like the M2a tools ("locaDev needs a few more tools").
- **nginx**: web root = the folder; `try_files $uri $uri/ /index.php?$args;` (pretty permalinks); uploads up to the PHP upload size. Denies `wp-config.php`, `.ht*`, and PHP under `wp-content/uploads/` *(my call)*.
- **Database**: MariaDB starts with the site. Like a Laravel site's `.env` (main spec §6.4), locaDev reads `DB_NAME`, `DB_USER`, `DB_PASSWORD` and `DB_HOST` from `wp-config.php` (read only: the `define('DB_…', '…')` lines) and, when `DB_HOST` is `localhost` or `127.0.0.1` (any port 3306 form), makes sure that database and user exist on the local MariaDB with that password before the site starts *(my call)*. A copied site then works without editing `wp-config.php`. When `DB_HOST` is another server, nothing is created and the details page says the site uses that server. An existing site's `wp-config.php` is never rewritten for the database.
- The details page: **Open admin** (`https://<name>.bas/wp-admin/`), the database name, and **Bring in a database…**.

### New WordPress site (M6b)

```
New WordPress site
  Name         [ blog       ]   → https://blog.bas
  PHP version  [ 8.4 ▾ ]
  Site title   [ Blog       ]
  Admin user   [ admin      ]   Admin email [ admin@blog.bas ]
                                   [Cancel]  [Create]
```

- Steps: Download WordPress (`wp core download`) · Database (create `<name>` on the local MariaDB, root without password, as Laravel) · Config (`wp config create` with that database, `127.0.0.1`, fresh salts; plus `WP_HOME`/`WP_SITEURL` = `https://<name>.bas`, `WP_DEBUG` on) · Install (`wp core install --url=https://<name>.bas --title --admin_user --admin_email --admin_password=<generated> --skip-email`) · Add site.
- The admin password is **generated** (20 characters) and shown once on the finished progress page with **Copy**; locaDev does not keep it *(my call)*. Mail from WordPress goes to Mailpit (Mail page) via PHP's `sendmail_path`/SMTP setting as today.
- Progress, Cancel, failure, gate: as New Laravel site.

### Bring in a database (M6b)

For a WordPress site copied from a server (or any WordPress site in locaDev):

```
Bring in a database — blog.bas
  File            [ C:\Downloads\blog.sql   ] [Choose…]
  Old address     [ https://www.myblog.nl   ]   (read from the file; can be edited)
  New address     https://blog.bas
  ⚠ This replaces everything in the database "blog".
  ⚠ wp-config.php sets the address to https://www.myblog.nl
    [✓] Change it to https://blog.bas (a backup copy is kept)
                                   [Cancel]  [Bring in]
```

- The file is chosen with the folder/file picker (`.sql` or `.sql.gz` *(builder: gz only if WP-CLI handles it; else `.sql` only)*).
- **Old address**: read from the file's `siteurl`/`home` row in the `options` table *(my call; empty if not found, the owner types it)*.
- Steps: **Backup** (`wp db export` of the current database into `<data>\backups\<site>-<time>.sql` *(my call)*) · **Load** (`wp db reset --yes` then `wp db import <file>`) · **Change address** (`wp search-replace <old> https://<name>.bas --all-tables-with-prefix --skip-columns=guid`; also the `http://` form of the old address) · **Flush** (`wp cache flush`, `wp rewrite flush`).
- The table prefix comes from `wp-config.php` (`$table_prefix`); if the file uses another prefix the step stops with a plain message naming both *(my call: no prefix rewriting in M6)*.
- **Address in wp-config.php** (owner's pick: change it, with a backup): locaDev reads `wp-config.php` for `WP_HOME`, `WP_SITEURL` and `COOKIE_DOMAIN` set to anything other than `https://<name>.bas` (and notes `FORCE_SSL_ADMIN`, which is harmless here since sites are https). If found, the dialog shows them with a **Change it** box, on by default. On Bring in, before the Load step, `wp-config.php` is copied to `<data>\backups\<site>-wp-config-<time>.php`, then `wp config set WP_HOME https://<name>.bas` (and `WP_SITEURL`) are run; `COOKIE_DOMAIN` is removed with `wp config delete` *(my call)*. Nothing else in the file is touched. The details page also shows the warning with a **Fix address…** button that does the same, for a copied site whose database is already in place. **Put the old database back** also puts the old `wp-config.php` back.
- On failure after Load: the backup is offered back (**Put the old database back**) *(my call)*.
- The database loaded into is the one `wp-config.php` names (made locally as above). If `DB_HOST` is another server, Bring in is refused with that reason *(my call)*.

### What stays the same

Open terminal here, Open in PhpStorm, Open folder, remove, the Dashboard rows and the PATH shims work for every type. The `php` shim already follows the site's PHP version (WordPress and PHP sites included).

## Constraints

- All main-spec Hard rules hold (CLAUDE.md): 127.0.0.1 only; argument lists, never shell strings; `nginx -t` + rollback; every child process in the Job Object; no secrets in the repo.
- WP-CLI and create commands run with the app's own PHP and Node only.
- Self-update must keep existing sites working: a pre-M6 config loads, types are detected once.

## Left to the builder

- Exact non-interactive flags of `create-next-app`, `nuxi init` and `create-vite` at build time; how each framework takes port and host.
- Whether Vite's allowed-hosts environment variable exists in the current Vite; otherwise the `Host: localhost` proxy fallback.
- WP-CLI download URL, version pin and checksum; whether `wp db import` reads `.sql.gz`.
- How `wp` finds MariaDB's client on Windows for `db export/import/reset` (WP-CLI calls `mysql`/`mysqldump`; point it at MariaDB's `bin` via PATH in that process's environment).
- The "starting" page for Node sites (nginx `error_page 502` to a static file is enough).

## As built (M6a, 2026-12-19)

M6a is built (plan `docs/superpowers/plans/2026-12-19-m6a-site-types-php-node.md`, rulings in `2026-12-19-m6a-rulings.md`). What the builder settled:

- **Create commands** (checked with stdin closed and `CI=1`: no question, no install, no git):
  - Next.js: `npx --yes create-next-app@latest <name> --yes --ts --use-npm --skip-install --disable-git` (16.5.3).
  - Nuxt: `npx --yes nuxi@latest init <name> --packageManager npm --no-gitInit --no-install --template minimal` (nuxi 4.2.0; the template is fetched from GitHub).
  - Vite: `npm create vite@latest <name> -- --template react-ts|vue-ts|svelte-ts --no-interactive --no-immediate` (create-vite 9.4.1).
- **Port and host per framework**: every Node site gets `PORT=<port>`, `HOST=127.0.0.1`. Vite: `--port <port> --strictPort --host 127.0.0.1`. Nuxt: `--port <port> --host 127.0.0.1`. **Next.js: `-p <port> -H <name>.bas`**, not `127.0.0.1`: Next 16 refuses its dev resources and the live-reload connection from any page address other than its `-H` host or localhost. `<name>.bas` is `127.0.0.1` in the hosts block, so Next still listens on 127.0.0.1 only (checked). locaDev resolves the name first; if it is anything but 127.0.0.1 (another hosts line, a blocklist), Next gets `-H 127.0.0.1` instead: safe, but without live reload.
- **Vite's host check**: `__VITE_ADDITIONAL_SERVER_ALLOWED_HOSTS=<name>.bas` works in Vite 8.4 (without it, Vite answers 403 to `Host: <name>.bas`). Nuxt 4.7 answers `Host: <name>.bas` as is.
- **Starting page**: nginx turns 502/504 from the dev server into a 503 page that reloads every 2 s (checked with nginx 1.30).
- A pre-M6 site whose folder is missing at start keeps no type (acts as PHP) and is detected at a later start, so a drive that is not ready at sign-in doesn't turn a Laravel site into a PHP site.
- Share to phone is refused for Node and WordPress sites; the Share buttons are disabled with the reason.
- The Logs tab (laravel.log) shows for Laravel sites only. A Node site keeps a PHP version: its terminal's `php` uses it.

## As built (M6b, 2026-12-21)

M6b is built (plan `docs/superpowers/plans/2026-12-19-m6b-wordpress.md`, rulings in `2026-12-19-m6b-rulings.md`). What the builder settled:

- **WP-CLI 2.12.0** (`wp-cli-2.12.0.phar`), pinned by sha256; the file matched the release's published `.sha512`.
- **MariaDB's client for WP-CLI**: on Windows WP-CLI cannot run its `which` check, so it calls `mysql` and `mysqldump`. MariaDB's Windows build installs copies under those names beside `mariadb.exe` (MariaDB's `mysql_add_executable.cmake`), so WP-CLI runs with MariaDB's `bin` first on `PATH`. The zip itself could not be opened here; the owner's PC check covers it.
- **`.sql` only**: `wp db import` hands the file to the client, which does not unpack `.gz`; a `.gz` gets "Choose a .sql file. A .gz file must be unpacked first."
- The table prefix is read from the options table the `siteurl`/`home` rows go into (a plugin's `wp_xyz_options` table can come first in a dump). A Multisite dump is refused.
- Backups use local time (`YYYYMMDD-HHMMSS`) in `<data>\backups`.
- The generated admin password is passed to WP-CLI as one argument and masked in the step log.
