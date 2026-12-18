# .env switch (design §6.12) — plan

Goal: a per-site switch that points an existing project's `.env` at locaDev's
services and puts back only what it changed. Built before M4.

Opus does all of it (it writes outside the data folder: the project's `.env`).
TDD for every Rust task. Pre-commit list from CLAUDE.md before each commit.

## Task 1 — `crates/core/src/envswitch.rs`: the text work (pure)

- `plan(text, name) -> Vec<Change{key, from: Option<String>, to}>`: the rules
  table in §6.12; only keys whose value differs; `from` is the parsed current
  value (`None` = missing).
- `apply(text, &changes) -> (String, Vec<Kept>)`: per key, the first real line
  (`KEY=` or `export KEY=`, BOM stripped, comments skipped) becomes `KEY=to`,
  else appended. Line endings kept (`split_inclusive`). `Kept{key, line:
  Option<String>, value}` records the original line text without its ending.
- `restore(text, &Backup) -> (String, Vec<String> left)`: fast path
  `text == backup.written` → `backup.original`. Else per key as §6.12.
- `Backup{env_path, changes: Vec<Kept>, original, written}` (serde JSON).
- Tests: Sail file, CRLF, BOM, export line, commented line skipped, append to
  a file without final newline, nothing to change, restore exact, restore with
  an owner edit to another key, restore with an owner edit to a changed key
  (left + reported), restore of an appended key, mail rules, sqlite untouched.

## Task 2 — files: `DataDirs::env_backups()`, `switch_on`, `switch_off`, `status`

- `env_backups()` = `<root>/env-backups`; file `<site>.json`.
- `status(dirs, site) -> SwitchView{on, changes, config_cached, env_found}`:
  on = backup exists and its `env_path` is this site's `.env`.
  Off → `changes` = `plan`; on → changes from the backup (from = original
  line's value, to = value written).
- `switch_on`: refuse with no `.env`, or when already on; write the backup
  first, then the `.env` (temp file + rename); delete the backup if the
  `.env` write fails.
- `switch_off -> Vec<String> left`: missing `.env` → write `original`; else
  `restore`; then delete the backup.
- Tests with tempdirs: round trip byte-exact (CRLF), backup deleted, failure
  leaves no backup, stale backup for another folder reads as off.

## Task 3 — `Sites`: restart and remove

- `Sites::set_env_switch(name, on) -> Result<Vec<String>, SiteError>`: does
  Task 2, then if the site is on: `set_on(false)` then `set_on(true)`.
- `remove` calls `switch_off` (best effort) before forgetting the site.
- Tests with the Fake: restart order when on; nothing restarted when off;
  remove restores the `.env`.

## Task 4 — Tauri commands

- `SiteDetails.env_switch: SwitchView` (serde).
- `set_env_switch(name, on) -> Result<Vec<String>, String>` via `with_sites`,
  registered in `lib.rs`.

## Task 5 — frontend

- `api.ts`: `EnvChange`, `EnvSwitch` types, `setEnvSwitch`.
- `lib/sites/envswitch.ts`: `envSwitchNote(view)` text and `leftMessage(keys)`;
  unit tests.
- `EnvSwitchCard.svelte` on the site page above the share panel: switch,
  change list (`KEY  from → to`), disabled states, config-cache warning,
  toasts (ok / warning with the left keys / error).
- Fixtures in existing tests gain `env_switch`.

## Task 6 — check and finish

- Full pre-commit list. Real-app check on Linux (Xvfb) with a Sail-style
  project: on, see `.env`, edit another key, off, see the edit kept.
- Whole-branch review (Opus subagent), fix, rulings note, handoff update, push.
