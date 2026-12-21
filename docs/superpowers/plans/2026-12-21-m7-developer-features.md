# M7 — Developer features: Implementation Plan

> **For agentic workers:** each part below is one worktree branch built by one agent with superpowers:executing-plans and superpowers:test-driven-development. Every feature: failing tests first (Rust in-file tests in `crates/core`, app tests in `src-tauri`, vitest in `frontend/tests/unit`), then the code, then the CLAUDE.md "Before committing" checks, then one commit per feature.

**Spec:** `docs/superpowers/specs/2026-12-21-m7-developer-features-design.md`. The feature numbers below are the spec's.

**Plan form (ruling):** the owner asked for eleven features and the full look in one session. So this plan gives each part its files, interfaces and required tests, not bite-sized steps. Each agent writes its tests before the code and records every call it makes in `docs/superpowers/plans/2026-12-21-m7-rulings.md` under its part's heading. Cost if wrong: less uniform code across parts. The final whole-branch review catches it.

## Global Constraints

- All CLAUDE.md Hard rules. Commands run only through `std::process::Command` with argument lists, in the Job Object (the existing `spawn`/`supervisor` helpers), and listen on 127.0.0.1 only.
- New pure logic lives in `crates/core` with tests. Windows-only code lives in `src-tauri/src/sys`. Tauri commands are registered in `src-tauri/src/lib.rs`. The frontend API goes in `frontend/src/lib/api.ts`.
- Every new screen has empty, loading and error states. Use family-ui components (`frontend/node_modules/family-ui/dist`) and the existing page patterns.
- Texts: short, plain English, as in the existing screens.
- Before each commit: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `cargo check -p locadev --target x86_64-pc-windows-msvc`, and in `frontend/`: `npm run check && npm run build && npm test`.
- Do not change the design. A gap goes in the rulings file.

## M7a — Services: Xdebug, Redis, Dumps (features 1, 3, 4)

- **Xdebug:**
  - `phpini.rs` gets `set_xdebug(ini, on) -> String`. The tests cover on → the five lines, off → commented out, idempotent, and other lines untouched.
  - The Xdebug download spec per PHP minor in `tools.rs`, with a test for the URL per minor.
  - A command `php_set_xdebug(version, on)`: it downloads if missing, writes the ini, and restarts that version's pool.
  - UI on the PHP page and in the site details.
- **Redis:**
  - `Service::Redis` (label, port 6379), with detection from `.env` in `project.rs`/`env.rs`. The tests cover each trigger key, a non-local host, and nothing set.
  - `Part::Redis`, the pinned tool, and the start args. A test checks the bind is 127.0.0.1.
  - The `.env` switch maps `REDIS_HOST`. Rows on the Dashboard and in Ports.
- **Dumps:**
  - The PHP dump server script, shipped in the repo, e.g. `crates/core/templates/dump-server.php` and written into `tools/dumps` at use. It is set up via Composer (`composer require symfony/var-dumper` in `tools/dumps`).
  - The JSON-lines reader in core, with tests on parsing, keeping the last 500, and a bad line skipped.
  - The per-site `dumps: bool` in config, and the nginx fastcgi params. The test checks the render with and without them.
  - A Dumps page in the nav (Tools).

## M7b — Sites: Proxy, Logs, Doctor (features 6, 8, 11)

- **Proxy:**
  - `SiteKind::Proxy` with a `port`, and `Serve::Proxy` using the Node template without the starting page. A missing upstream gives nginx's 502 page with a plain "Nothing answers on port N" page.
  - Port validation is a core fn, with tests: 0, 65536, locaDev's own ports and a good port. Proxy kind is never detected, only chosen.
  - The New site chooser gets a Proxy option and dialog. The details page has a port editor.
- **Logs:**
  - Per-site `access_log`/`error_log` in every site template, with a render test.
  - `error_log` in php.ini per version. Log sources are listed per kind (a core fn with tests).
  - Commands for tail, clear and open. The UI has source tabs, search and Clear.
- **Doctor:**
  - A core `doctor` module that takes plain facts (a struct of observations) and returns checks `{id, title, state: ok|warn|problem, detail, fix: Option<FixId>}`. Tests cover each check's states. The app gathers the facts.
  - The page and nav item. A Dashboard warning line.

## M7c — Project tools: Scheduler and commands, Git, Snapshots, .env editor (features 7, 10, 2, 9)

- **Scheduler:**
  - `scheduler: bool` per site. The dev plan adds `php artisan schedule:work` for Laravel sites when it is on, with tests.
  - **Commands tab:**
    - A core fn lists the runnable scripts from `package.json` and `composer.json`, with tests.
    - `artisan_args(input) -> Result<Vec<String>, String>` uses `split_args`. It refuses empty input. Tests cover quotes and the leading `php artisan` being stripped.
    - App commands for run, stop and a live output event.
- **Git:**
  - A core parser for `git status --porcelain=v1 --branch` output, giving branch, ahead/behind, changed count and files. Tests cover detached HEAD, no upstream, a new repo with no commits, and renames.
  - App commands for status, pull (`--ff-only`) and fetch. The UI goes on rows, cards, Split and details.
- **Snapshots:**
  - A core module for the snapshot file names (label sanitising, stamp), listing and sorting, and the restore order (auto-snapshot first). Tests for each.
  - App commands for take, list, restore and delete, using mariadb-dump/mariadb with arguments and stdin. MariaDB is held for the job.
- **.env editor:**
  - A core fn for an atomic write with backup and a change check (hash at open vs. now). Tests cover a conflict refused, the backup written, and creating from `.env.example`.
  - The UI is a modal editor.

## M7d — Look: Command palette and the full vpsManager look (features 5, 12)

- **Palette:**
  - `frontend/src/lib/palette.ts` builds the entries from sites, pages and appearance, with fuzzy match. Vitest covers ranking, the per-site entries and the appearance entries.
  - A `CommandPalette.svelte` on Ctrl+K and a top-bar button.
- **Look:**
  - Port from vpsManager (read-only copy at `/tmp/claude-0/s/216479886210/scratchpad/vpsm/frontend/src`):
    - Its looks (`lib/appearance/builtin/looks/*`), adapted to locaDev's slots.
    - Its theme cards and navigation Miniature cards (from `routes/(app)/account/appearance/+page.svelte`).
    - ThemeToggle in the top bar.
    - A collapsible sidebar.
    - Slots and layouts for the dashboard (PageLayout blocks), the site details page (menu side/top, header simple/hero) and databases, with LayoutMenu on those pages.
    - The motion demo, and countUp/reveal on the Dashboard and Sites.
    - The sticky contents list.
  - Vitest covers the slot/look registry: every look references existing layouts and themes, and every slot has a default.
  - Screenshot check at 1× of the Appearance page, the Dashboard in each layout, and the palette.

## Merge and finish

1. Each part is merged into `claude/lucid-mendel-e1ht5l`. Conflicts are resolved by keeping both sides' additions.
2. The full checks run after each merge.
3. One whole-branch review (Opus) over M6b + M7. Important findings are fixed with a test each. Minors are deferred into the rulings file.
4. The spec gets "As built" notes and the handoff is updated. Then push.
