# Add the projects inside — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add folder on a folder that is not a project but holds projects offers to add those projects (one Windows prompt), or the folder itself.

**Architecture:** A read-only core function lists a folder's project subfolders. A Tauri command `look_inside` exposes it with "already a site" marks. The Sites page calls it before adding a single folder and opens a dialog when there are projects inside; adding uses the existing `add_sites` (one hosts change = one prompt).

**Tech Stack:** Rust (`crates/core`, `src-tauri`), SvelteKit + TypeScript + family-ui, vitest.

**Spec:** `docs/superpowers/specs/2026-12-18-add-projects-inside-design.md`

## Global Constraints

- A project = a folder with any of `composer.json`, `artisan`, `package.json`, `index.php` (files) or `public` (folder).
- Only direct subfolders; skip names starting with `.`, and `node_modules`, `vendor`.
- Looking inside reads only; it writes nothing.
- A folder that is itself a project never triggers the question.
- Dropping several folders at once: unchanged.
- Every screen/dialog has empty, loading and error states.
- Before committing: the checks listed in CLAUDE.md (fmt, clippy `-D warnings`, `cargo test`, Windows `cargo check`, frontend `npm run check && npm run build && npm test`).

## Review Focus

1. **Folder can't be read** (no permission, removed meanwhile): `look_inside` returns an error; the page falls back to adding the folder as today (`add(path)`), so the old behaviour is never lost. Test in Task 1 (`missing_folder_is_error`) and Task 3 (`look failure falls back to add`).
2. **Already-added match on Windows** differs in case or trailing slash (`C:\P\Shop\` vs `c:\p\shop`): still marked added. Test in Task 1 (`added_match_ignores_case_and_trailing_slash`).
3. **The picked folder is itself already a site, or a subfolder is a file named like a project** (e.g. a file called `blog`): files are not listed. Test in Task 1 (`files_are_not_projects`).
4. **Every project already added**: dialog shows them greyed and the main button is disabled ("Add 0 sites" disabled). Test in Task 3 (`allAdded disables main button` via `ticked` helper).
5. **Many subfolders** (e.g. 200 non-projects + 8 projects): only the 8 are listed, sorted by name, case-insensitive. Test in Task 1 (`lists_only_projects_sorted`).

---

### Task 1: core — list the projects inside a folder

**Files:**
- Create: `crates/core/src/inside.rs` (add `pub mod inside;` in `crates/core/src/lib.rs`)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
  #[serde(rename_all = "camelCase")]
  pub struct Inner { pub path: PathBuf, pub name: String, pub added: bool }
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
  #[serde(rename_all = "camelCase")]
  pub struct Inside { pub is_project: bool, pub projects: Vec<Inner> }
  pub fn is_project(dir: &Path) -> bool;
  pub fn look_inside(folder: &Path, added: &[PathBuf]) -> Result<Inside, String>;
  ```
  `name` = the subfolder's file name. When `is_project` is true, `projects` is empty (don't scan). Sort by name, case-insensitive.
  `added` match: compare paths as strings, lowercased, with trailing `\` and `/` trimmed (fn `same_folder(a, b) -> bool`, private).

- [ ] **Step 1: Write failing tests** in `inside.rs` `mod tests` using `tempfile` (already a dev-dep; check `crates/core/Cargo.toml`, add if not):
  - `project_folder_is_not_scanned`: dir with `composer.json` + a subfolder with `artisan` → `Inside { is_project: true, projects: vec![] }`.
  - `each_marker_counts`: five subfolders, each with one marker (`composer.json`, `artisan`, `package.json`, `index.php` as files; `public` as dir) → 5 projects.
  - `lists_only_projects_sorted`: subfolders `Shop` (composer.json), `api` (artisan), `notes` (empty), `.git` (with package.json), `node_modules` (package.json), `vendor` (composer.json) → names `["api", "Shop"]`, `is_project: false`.
  - `files_are_not_projects`: a file named `blog` and a dir `docs/public/` → only `docs`.
  - `added_match_ignores_case_and_trailing_slash`: `added = [ <tmp>/SHOP/ as string uppercased-on-the-last-part + "/" ]` — build it as `PathBuf::from(format!("{}/", tmp.join("shop").display()).to_uppercase())` with real folder `shop` → `added: true`; the other project `added: false`.
  - `missing_folder_is_error`: path that doesn't exist → `Err(_)`.
  - `empty_folder`: no subfolders → `Ok(Inside { is_project: false, projects: vec![] })`.

- [ ] **Step 2: Run** `cargo test -p locadev-core inside` — expect compile failure (module missing). (Check the core package name in `crates/core/Cargo.toml`.)

- [ ] **Step 3: Implement** `is_project`, `look_inside`, `same_folder` with `std::fs::read_dir`; skip entries that are not dirs (`entry.file_type()?.is_dir()`, so symlinks/junctions to dirs are skipped too — my call, avoids loops). A `read_dir` error on the folder → `Err(format!("{} can't be read: {e}", folder.display()))`; an unreadable entry is skipped.

- [ ] **Step 4: Run** `cargo test -p locadev-core inside` — all pass.

- [ ] **Step 5: Commit** `core: list the projects inside a folder`.

### Task 2: Tauri command `look_inside`

**Files:**
- Modify: `src-tauri/src/commands.rs` (next to `add_sites`), `src-tauri/src/lib.rs` (register in `generate_handler!`)
- Modify: `frontend/src/lib/api.ts`

**Interfaces:**
- Consumes: `locadev_core::inside::{look_inside, Inside}`.
- Produces (Rust): `#[tauri::command] pub async fn look_inside(app: AppHandle, path: String) -> Result<Inside, String>` — uses `read_sites` to collect `cfg.sites[].path`, then runs the core fn (inside `read_sites` is fine: it only reads).
- Produces (TS, `api.ts`):
  ```ts
  export type Inner = { path: string; name: string; added: boolean };
  export type Inside = { isProject: boolean; projects: Inner[] };
  export const lookInside = (path: string) => invoke<Inside>('look_inside', { path });
  ```

- [ ] **Step 1: Implement** the command and the TS binding (no unit test: thin glue; covered by Task 1 and Task 3).
- [ ] **Step 2: Run** `cargo clippy --all-targets -- -D warnings` and `cargo check -p locadev --target x86_64-pc-windows-msvc` — clean.
- [ ] **Step 3: Commit** `look_inside command`.

### Task 3: Sites page — ask before adding a folder of projects

**Files:**
- Modify: `frontend/src/lib/sites/sites.ts`
- Create: `frontend/src/lib/sites/InsideDialog.svelte`
- Modify: `frontend/src/routes/+page.svelte`
- Test: `frontend/tests/unit/sites.test.ts`

**Interfaces:**
- Consumes: `lookInside`, `Inside`, `Inner` from Task 2; existing `addFolder`, `addFolders`.
- Produces in `sites.ts`:
  ```ts
  export type Choice = { kind: 'one' } | { kind: 'inside'; inside: Inside } | { kind: 'error'; message: string };
  export async function chooseAdd(path: string): Promise<Choice>;   // 'inside' only when !isProject && projects.length > 0
  export function ticked(projects: Inner[], unticked: Set<string>): string[]; // paths of not-added, not-unticked projects
  export function addLabel(n: number): string; // 1 → "Add 1 site", n → "Add n sites"
  ```

- [ ] **Step 1: Write failing tests** in `sites.test.ts` (mock `invoke` as the file already does):
  - `project folder adds directly`: invoke resolves `{ isProject: true, projects: [] }` → `chooseAdd('C:\\p\\shop')` equals `{ kind: 'one' }`; invoke called with `('look_inside', { path: 'C:\\p\\shop' })`.
  - `plain folder without projects adds directly`: `{ isProject: false, projects: [] }` → `{ kind: 'one' }`.
  - `folder of projects asks`: `{ isProject: false, projects: [a, b] }` → `{ kind: 'inside', inside: … }`.
  - `look failure falls back to add`: invoke rejects `'C:\\x can\'t be read'` → `{ kind: 'error', message: "C:\\x can't be read" }`.
  - `ticked skips added and unticked`: projects `blog`(added:false), `crm`(added:true), `shop`(added:false), unticked `{shop path}` → `[blog path]`; all added → `[]`.
  - `addLabel`: `addLabel(1) === 'Add 1 site'`, `addLabel(7) === 'Add 7 sites'`.

- [ ] **Step 2: Run** `npm test` in `frontend/` — new tests fail.

- [ ] **Step 3: Implement** the three functions in `sites.ts`.

- [ ] **Step 4: Build `InsideDialog.svelte`** with family-ui `Modal`, `Button` (match how the rename modal in `+page.svelte` uses `Modal`). Props: `folder: string` (path shown as the folder's name), `inside: Inside`, `busy: boolean`, `onAdd(paths: string[])`, `onAddFolder()`, `onCancel()`. Copy:
  - title: `This folder holds N projects` (N = `inside.projects.length`; "1 project" when 1);
  - one row per project: checkbox + name; added ones: checkbox disabled and unchecked, text `(already a site)`, muted;
  - buttons: primary `addLabel(ticked.length)` (disabled when 0 or busy), secondary `Add the folder itself as one site`, ghost `Cancel`;
  - while `busy`: buttons disabled, primary shows the family-ui loading state if Button has one.
  - Empty state cannot occur (dialog only opens with ≥1 project).

- [ ] **Step 5: Wire it in `+page.svelte`:** new state `inside = $state<{ path: string; inside: Inside } | null>(null)`. Replace the direct `add(path)` in `chooseFolder()` and in the single-drop branch (`paths.length === 1`) with `startAdd(path)`:
  - `chooseAdd(path)` → `'one'` or `'error'` → `add(path)` (error: the old behaviour; the error isn't shown since adding the folder will report its own problem if any — my call); `'inside'` → set `inside`.
  - Show a loading state while looking: reuse `adding = true` around `chooseAdd`.
  - `onAdd(paths)` → `inside = null; await addMany(paths)`. `onAddFolder()` → `inside = null; await add(path)`. `onCancel()` → `inside = null`.
  - The rename flow (`add(path, wanted)`) keeps calling `add` directly.

- [ ] **Step 6: Run** in `frontend/`: `npm run check && npm run build && npm test` — all pass.

- [ ] **Step 7: Commit** `Add folder offers the projects inside`.

### Task 4: Docs and finish

- [ ] **Step 1:** In `docs/superpowers/specs/2026-12-17-locadev-design.md` §5.2, after the Header buttons line, add one line: "Adding a folder that is not a project but holds projects asks whether to add those projects (one prompt) or the folder itself (see `2026-12-18-add-projects-inside-design.md`)." Update `docs/superpowers/plans/2026-12-17-handoff.md` with one line saying this is done.
- [ ] **Step 2:** Run all CLAUDE.md checks (`cargo fmt --all`, clippy, `cargo test`, Windows check, frontend checks). All clean.
- [ ] **Step 3:** Commit `docs: add the projects inside`; push the branch.
- [ ] **Step 4:** Whole-branch review (`superpowers:requesting-code-review`), fix findings, then `superpowers:verification-before-completion`.
