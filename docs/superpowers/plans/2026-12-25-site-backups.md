# Site Backups Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Run natively (CLAUDE.md).

**Goal:** Back up and restore a whole site (files and database) from its details page.

**Architecture:** `crates/core/src/sitebackup.rs` holds everything about files, metadata and expiry (tested on any OS). `src-tauri/src/sitebackups.rs` runs jobs: MariaDB, locks, site off/on. A `BackupsCard` shows them.

**Tech Stack:** Rust, `zip`, `crc32fast`, Svelte.

**Spec:** `docs/superpowers/specs/2026-12-25-site-backups-design.md`

## Global Constraints

- 7 days; 500 MB spare; never follow links; argument lists only; no path from the window (only a site name and a backup id that `list` gives).

## Review Focus

- A damaged zip: nothing in the project changes.
- `composer.json` deleted since the backup: `vendor` still isn't removed.
- A folder replaced by a link since the backup: nothing is written through it.
- A file that became a folder, or the reverse, goes back.
- `.env` deleted or pointing at another database since the backup: the backup's own database is put back.

## Tasks

- [x] **1. Core files:** `scan(root) -> Tree`, `create(dir, id, root, tree, meta, dump)`, `preview(dir, root)`, `restore_files(dir, root)`; the first four Review Focus lines are its tests.
- [x] **2. Core list and expiry:** `list(dir, now)`, `find`, `keep`, `delete`, `prune(dir, now)`.
- [x] **3. Site lock:** `Sites.locked`; `set_on(true)` and `remove` refuse a locked site.
- [x] **4. App jobs:** `backup_list/take/preview/restore/keep/delete`, `Work::Backup`, the cleanup thread.
- [x] **5. Window:** `BackupsCard`, `backups.ts`, a "Backups" section.
