# Add folder: add the projects inside — short design

Date: 2026-12-18. Size: small change. Extends design §5.2 (Add folder).

## Why

The owner keeps several projects in one parent folder (e.g. 8 projects). Add
folder treats the parent folder itself as one site, so each project has to be
added one at a time. The owner wants to pick the parent folder once and get all
its projects as sites.

## Goals

- Adding a folder that is **not** a project but **holds** projects offers to add
  those projects, in one go, with **one** Windows prompt (uses the existing
  `add_many`, same as dropping several folders).
- The owner can still add the parent folder itself as one site.

## Non-goals

- No remembered or watched parent folder ("parked" folder, like Herd). New
  projects created later are added by hand. Possible later idea (M5).
- No looking deeper than one level.
- Dropping several folders at once stays as today: each dropped folder is a site.

## Anti-goals

- A folder that is a project must never trigger the question: Add folder on a
  project behaves exactly as today.
- No surprise adds: nothing is added before the owner clicks.

## Approaches

1. **One-time "add the projects inside" (picked by the owner).** Small; reuses
   the batch add.
2. Watched parent folder: new subfolders appear by themselves. Needs a folder
   watcher and a prompt per new site; a separate feature. Not now.

## How it works

- **What counts as a project** *(my call)*: a folder with any of `composer.json`,
  `artisan`, `package.json`, `index.php`, or a `public` folder.
- **When the question shows**: the chosen folder (button, or a single dropped
  folder) is not a project, and at least one of its direct subfolders is.
  Subfolders whose name starts with `.`, and `node_modules` / `vendor`, are skipped.
- **The dialog**:

  ```
  This folder holds 8 projects
  ☑ blog        ☑ shop        ☐ crm  (already a site)
  ☑ api         ☑ docs  ...
  [Add 7 sites]   [Add the folder itself as one site]   [Cancel]
  ```

  All projects are ticked, except ones already added as a site (shown, greyed,
  not tickable) *(my call)*. The main button counts the ticked ones.
- **Adding** goes through `add_sites` (one Windows prompt); the result toast and
  per-folder problems (name taken, unusable name) are the same as for dropped
  folders.
- **Core**: a function in `crates/core` lists the project subfolders of a folder
  (tested on any OS); a Tauri command `look_inside(path)` returns
  `{ isProject, projects: [{ path, name, added }] }`. It only reads folder names
  and checks for those files; it writes nothing.

## Left to the builder

Dialog layout within the family-ui look; sorting (by name); empty, loading and
error states of the dialog. If the folder can't be looked into, it is added as
one site straight away, as before this change (the owner already clicked Add
folder; adding reports its own problem if there is one) *(builder's call)*.
