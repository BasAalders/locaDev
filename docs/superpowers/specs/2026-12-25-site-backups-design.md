# Site backups — design

Status: **approved by the owner 2026-12-25** ("sounds right, build the backups"). Lines marked *(my call)* were settled while building.

## Why

Before something risky (an update, an experiment) the owner wants to save a whole site and go back with one click. Database snapshots cover only the database, and Git only what was committed.

## What it does

- **Back up now** on the site's details page: the project's files and its local database together, with an optional label.
- **Temporary:** a backup deletes itself after 7 days; the card shows the days left. **Keep** stops that.
- **Restore** turns the site off, backs up how it is now ("before restore"), then puts files and database back. Files added since are removed; the confirmation lists them first. A site that was on is turned on again when it worked *(my call)*.
- Stored in the data folder: `site-backups\<site>\<stamp>\` with `files.zip`, `db.sql`, `backup.json`. The card shows sizes. A backup is refused when the disk is too full (the files' size plus 500 MB must be free).

## Not saved, and never touched by a restore

- `vendor` in the project's root when it has a `composer.json`, and `node_modules` beside a `package.json`: they can be installed again. A plugin's own `vendor` **is** saved *(my call)*.
- `.git`: putting it back would throw away commits made since *(my call)*.
- Links and junctions (Laravel's `public/storage`): never followed *(my call)*.

## Rules

- The database put back is the one the backup was made of. The "before restore" backup saves that same database first.
- A backup of another folder than the site's now is refused.
- Everything is checked and unpacked (in `.locadev-restore` in the project) before anything changes. Nothing is written through a link.
- A file is only replaced or removed when the "before restore" backup has exactly that content; otherwise nothing changes and the owner tries again.
- A folder the backup did save (a `vendor` from before there was a `composer.json`) goes back whole.
- What the `.env` switch keeps goes with the `.env`.
- A restore that stops halfway, also by a crash, leaves the site off and says on the card which backup has the site as it was. Quit waits for a running backup or restore.
- Sites inside this site's folder must be off, and are locked too. An install or a Git pull must be done first.
- While a restore runs the site can't be turned on, removed, or run a command. One backup, restore or snapshot at a time; not during an update, a new site or a database import.
- Proxy sites have no project, so no backups.

## Known limit

"Back up now" doesn't turn the site off, so a SQLite database in the project that is being written to at that moment can be saved half-written. Turn the site off first to be sure.

## Non-goals

Cloud backups, automatic daily backups, backing up `vendor`/`node_modules`.

## Approaches

- **A zip per backup (chosen, my call):** one file, checksums built in, the `zip` crate is already used. A backup reads every file each time.
- Copying the folder: simple, but uses the full size and is slow with many small files on Windows.
- A hidden Git repository: only stores changes, but needs Git, struggles with big uploads, and is easy to mix up with the project's own.
