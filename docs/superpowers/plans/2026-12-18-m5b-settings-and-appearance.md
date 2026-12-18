# M5b — Settings and Appearance: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A complete **Settings** page (default PHP, projects folder, start with Windows, ports, data and logs folders, updates), a full **Appearance** page (look, theme, navigation, surfaces, density, text size, motion, page layouts), and two more **Sites page layouts**: Cards and Split.

**Architecture:**
- Settings that live in `config.json` go through new commands; the one that lives in Windows (start with Windows) is a `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value written with `winreg` (added in M5a). `--autostart` starts the app in the tray: the window is created hidden and shown unless that flag is present.
- Appearance is entirely frontend: family-ui's settings store (`appearance`, `update`, `applyLook`, `setLayout`, `resetToClassic`, `restore`) and parts (`Choice`, `Miniature`, `LayoutMenu`, `LayoutMiniature`). Choices stay in the window's storage (`locadev-appearance`), as now.
- Sites layouts are family-ui **option layouts** of the `sites` slot (`view: list | cards | split`). The Sites page renders by `layoutFor($appearance, 'sites').options.view`. The site details body moves into one component, so the details page and the Split layout share it.

**Tech Stack:** As M5a. No new crates or packages.

**Spec:** `docs/superpowers/specs/2026-12-17-locadev-design.md`. M5b is §10 item 5 (second half). The details are in §2 item 14, §5.1, §5.2 (layouts A/B/C), §5.7 (tray), §5.8, §6.6 and **§6.14** (Settings and Appearance parts). Mockups A/B/C: https://claude.ai/artifact/SVyAcGhmJ8hMTNE9pdqbH8 (read it with the artifacts `read_artifact` tool before Task 4). The M1b–M5a rulings still hold.

**Model:** Opus for Tasks 3–4 (UI design, `frontend-design` skill) and Task 1's autostart part (writes the registry). Sonnet is fine for Task 2. Task 5's review is Opus.

## Facts checked on 2026-12-18

- family-ui (`de44a23`) exports in `family-ui/appearance/settings`: `appearance`, `storageWorks`, `currentTheme`, `motionLevel`, `reducedMotion`, `update(patch)`, `applyLook(id)` (returns the old settings for Undo), `setLayout(slot, id)`, `resetToClassic()`, `restore(s)`, `isChangedFromLook(s)`, `layoutFor(s, slot)`. The value lists are in `family-ui/appearance/schema`: `NAVS` (left, right, top, rail), `CARDS` (flat, outlined, raised, glass), `TILES` (plain, tinted, gradient, ring), `TABLES` (lines, striped), `RADII` (sharp, soft, round), `DENSITIES` (comfortable, compact), `FONTS` (s, m, l), `MOTIONS` (full, subtle, off). `THEMES` (six) and `LOOKS`/`layoutsFor` are in `family-ui/appearance/registry`.
- family-ui has **no** Appearance page component: vpsManager's page is app code. locaDev builds its own from the parts above.
- `optionPage({ view: [...] }, defaultLayout)` takes the allowed values; a layout manifest (`kind: "vpsm.layout"`, `page: "sites"`, `options.view`) picks one.
- The window is visible from `tauri.conf.json` today (no `visible` key). The single-instance plugin already calls `tray::show_window`.

## Global Constraints

- Everything listens on `127.0.0.1` only. Never build shell command strings.
- Every screen has empty, loading and error states.
- No `unsafe` without a `// SAFETY:` comment.
- Before committing: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo check -p locadev --target x86_64-pc-windows-msvc`, `cargo check -p locadev-shim --target x86_64-pc-windows-msvc`, and in `frontend/`: `npm run check && npm run build && npm test`.

## Review Focus

1. **Start with Windows after the exe moved** (a reinstall elsewhere, or `locadev.previous.exe` running after going back): the switch reads on only when the Run value names **this** exe; turning it on rewrites it. Test in Task 1.
2. **A projects folder that is relative, empty, or on a drive that isn't there**: refused with a plain message; a missing folder on an existing drive is fine (New site creates it). Test in Task 1.
3. **Navigation on Top, Rail or Right**: the sidebar's foot (Appearance, Settings) and the Tools heading must stay reachable and readable. Screenshot each in Task 3.
4. **Split layout when the chosen site is removed, or there are no sites**: falls back to the first site, or the Sites empty state. Test in Task 4.
5. **Storage blocked, or the PC asks for reduced motion**: the Appearance page says choices won't be kept (`storageWorks`), and the Motion control is disabled with the reason. Check in Task 3.

---

### Task 1: Settings commands and start with Windows (core + app)

**Files:**
- Create: `crates/core/src/autostart.rs`, `src-tauri/src/sys/autostart.rs`
- Modify: `crates/core/src/lib.rs`, `crates/core/src/ports.rs` (`port_list`), `crates/core/src/sites.rs` (`set_projects_dir`), `src-tauri/src/commands.rs` (`SettingsView`, new commands), `src-tauri/src/lib.rs` (register; show the window unless `--autostart`), `src-tauri/tauri.conf.json` (`"visible": false` on `main`), `src-tauri/src/sys/mod.rs`

**Interfaces:**
- Produces:
  - `autostart::run_value(exe: &Path) -> String`: `"<exe>" --autostart` (the path in double quotes). `autostart::is_ours(value: &str, exe: &Path) -> bool`: equal to `run_value(exe)`, comparing the path case-insensitively.
  - `sys::autostart::{get() -> io::Result<Option<String>>, set(exe: &Path) -> io::Result<()>, clear() -> io::Result<()>}`: value `locaDev` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Non-Windows: `Err("only on Windows")`.
  - `#[derive(Serialize)] pub struct PortInfo { pub port: u16, pub what: String, pub state: PortState }`, `#[serde(rename_all = "lowercase")] pub enum PortState { Ours, Free, Taken }`; `ports::port_list(installed_php: &[String], control_port: u16) -> Vec<(u16, String)>`: 80 and 443 "Web server", 3306 "MariaDB", 7700 "Meilisearch", 1025 "Mailpit (mail in)", 8025 "Mailpit (inbox)", the control port "locaDev (Turn on button)", and each installed PHP's `pool_ports` "PHP 8.4 workers". Share ports (47900–47999) are one text line on the page, not checked.
  - `Sites::set_projects_dir(&mut self, dir: &Path) -> Result<(), SiteError>`: absolute, not empty, its drive/root exists; saves config.
  - `SettingsView` gains `projects_dir: String`, `logs_dir: String`, `start_with_windows: bool`, `start_with_windows_error: Option<String>`, `installed_php: Vec<String>`, `ports: Vec<PortInfo>`. `Ours` = the service on that port is running in the supervisor (`effects.running_pids()` names); else `check_ports` decides `Free`/`Taken`.
  - Commands: `set_projects_dir(path: String)`, `set_start_with_windows(on: bool)`, `open_data_folder()`, `open_logs_folder()` (both through `open::` like `open_folder`). Default PHP uses M5a's `php_set_default`.
  - Start: `lib.rs` shows and focuses `main` in `setup` unless `std::env::args()` has `--autostart`.

- [ ] **Step 1: Write the failing tests:** `autostart::tests::value_is_quoted_exe_with_flag`, `is_ours_ignores_case_and_rejects_other_exe` (`locadev.previous.exe` → false); `ports::tests::list_has_web_services_control_and_pools` (8.4 → 9840–9843 labelled "PHP 8.4 workers"); `sites::tests::projects_dir_refuses_relative_and_empty`, `projects_dir_on_missing_drive_refused` (Windows-only), `projects_dir_saved`.
- [ ] **Step 2:** They fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Tests pass; full pre-commit list passes.
- [ ] **Step 5: Commit** "Settings: projects folder, start with Windows, ports, folders".

### Task 2: The Settings page

**Files:**
- Modify: `frontend/src/routes/settings/+page.svelte`, `frontend/src/lib/api.ts`
- Create: `frontend/src/lib/settings.ts`, `frontend/tests/unit/settings.test.ts`

**Interfaces:**
- Consumes: Task 1 commands, M5a's `php_set_default`.
- Produces (`settings.ts`, pure): `portStateText(p: PortInfo): string` ("locaDev", "free", "used by another program"), `groupPorts(ports: PortInfo[]): { what: string; ports: number[]; state: PortState }[]` (pool ports of one version on one line, "9840–9843").

- [ ] **Step 1: Write the failing tests** for both helpers.
- [ ] **Step 2:** They fail.
- [ ] **Step 3: Implement the page**, cards top to bottom:
  - **General:** Default PHP `<select>` (installed versions; "Install more on the PHP page" link); Projects folder (path + **Change…** with the dialog plugin's folder picker; errors inline); **Start with Windows** switch ("Starts in the tray, without opening the window"; the error line when the registry can't be read).
  - **Updates:** as today.
  - **Ports:** a table of `groupPorts`; "Share uses 47900–47999, the first free one."
  - **Folders:** Data folder (read-only, **Open**), **Open logs folder**.
  - **About:** version and commit.
  - States: skeleton, error with **Try again**, as today.
- [ ] **Step 4:** Tests and the full pre-commit list pass; screenshot under Xvfb, light and dark.
- [ ] **Step 5: Commit** "Settings page: general, ports, folders".

### Task 3: The Appearance page (UI, Opus, `frontend-design`)

**Files:**
- Create: `frontend/src/routes/appearance/+page.svelte`, `frontend/src/lib/appearance/page.ts`, `frontend/tests/unit/appearance-page.test.ts`
- Modify: `frontend/src/lib/nav.ts` (`NAV_FOOT` = Appearance (`@lucide/svelte/icons/palette`), then Settings), `frontend/tests/unit/nav.test.ts`, `frontend/src/lib/appearance/slots.ts` (keep `RESERVED_SLOTS` minus `sites`)

**Interfaces:**
- Consumes: family-ui settings/registry/schema exports listed under Facts.
- Produces (`page.ts`, pure): `NAV_LABELS`, `CARD_LABELS`, `TILE_LABELS`, `TABLE_LABELS`, `RADIUS_LABELS`, `DENSITY_LABELS`, `FONT_LABELS`, `MOTION_LABELS`: `Record<value, string>` covering every schema value (test: keys equal the schema list); `options<T>(values: readonly T[], labels: Record<T, string>): { value: T; label: string }[]` for `Choice`.

- [ ] **Step 1: Write the failing tests:** each label map covers its schema list exactly; `options` keeps the schema order; nav test: the foot is Appearance then Settings.
- [ ] **Step 2:** They fail.
- [ ] **Step 3: Implement the page**, sections top to bottom:
  - **Look:** a card per `LOOKS` entry with a `Miniature`; choosing one calls `applyLook` and shows a toast with **Undo** (`restore(old)`). When `isChangedFromLook`, a line says "Changed from Classic".
  - **Theme:** six cards (`Choice` `variant="cards"` with `Miniature`); **Match my computer** checkbox; when on, two selects: light theme and dark theme (`auto.light`, `auto.dark`).
  - **Navigation:** `Choice` over `NAVS`.
  - **Surfaces:** Cards, Tiles, Tables, Corners.
  - **Density** and **Text size**.
  - **Motion:** disabled with "Your computer asks for less motion" while `$reducedMotion`.
  - **Page layouts:** per page with layouts (today: Sites), `LayoutMenu slot="sites"`.
  - **Reset to Classic**, with Undo.
  - `!$storageWorks` → an `Alert`: "These choices apply now, but won't be kept after a restart."
- [ ] **Step 4:** Tests and the full pre-commit list pass. Under Xvfb, screenshot: the page in Pilot and Paper; the app with Navigation **Top**, **Rail** and **Right** (Review Focus 3), each with the Sites page and the sidebar foot visible; Motion disabled under `prefers-reduced-motion` (Chromium flag).
- [ ] **Step 5: Commit** "Appearance page".

### Task 4: Sites page layouts: Cards and Split (UI, Opus, `frontend-design`)

**Files:**
- Create: `frontend/src/lib/appearance/builtin/sites-cards.json`, `frontend/src/lib/appearance/builtin/sites-split.json`, `frontend/src/lib/sites/SiteCard.svelte`, `frontend/src/lib/sites/SiteDetails.svelte`, `frontend/src/lib/sites/layout.ts`, `frontend/tests/unit/sites-layout.test.ts`
- Modify: `frontend/src/lib/appearance/slots.ts` (`sites: optionPage({ view: ['list', 'cards', 'split'] }, 'builtin.sites-list')`), `frontend/src/lib/appearance/registry.ts` (register the two layouts), `frontend/src/routes/+page.svelte` (render by view; `LayoutMenu slot="sites"` in the page head), `frontend/src/routes/site/+page.svelte` (now a thin wrapper around `SiteDetails`)

**Interfaces:**
- Consumes: Task 3 (Page layouts section shows the new layouts automatically).
- Produces:
  - Layout manifests `builtin.sites-cards` ("Cards", "A card per site", `view: "cards"`) and `builtin.sites-split` ("Split", "Sites on the left, details on the right", `view: "split"`).
  - `SiteDetails.svelte` with props `{ name: string; compact?: boolean }`: everything the details page shows today (processes, output tabs, env switch, share panel, PHP picker from M5a). `compact` drops the back link and the page heading.
  - `SiteCard.svelte` with the same props and events as `SiteRow` (switch, link, folder, PHP, services, Open, Share, terminal, PhpStorm, details).
  - `layout.ts`: `pickSelected(names: string[], wanted: string | null): string | null` (wanted if present, else the first, else null).
  - Split keeps the selected site in the URL (`/?site=shop`) via `replaceState`, so the tray's and Dashboard's links still land right.

- [ ] **Step 1: Write the failing tests:** `pickSelected` (present, removed → first, empty → null); the registry lists three Sites layouts with List first.
- [ ] **Step 2:** They fail.
- [ ] **Step 3: Implement.** Follow mockups B and C for spacing and hierarchy, in family-ui tokens. Cards: a responsive grid (`minmax(280px, 1fr)`). Split: a 280 px list on the left (name, on dot, shared badge), `SiteDetails compact` on the right; under 900 px window width it falls back to List. The empty state (no sites) is the same in every layout. Moving the details into `SiteDetails` must not change the details page (compare screenshots before and after).
- [ ] **Step 4:** Tests and the full pre-commit list pass. Under Xvfb with three sites (one on, one shared), screenshot List, Cards and Split, light and dark; remove the selected site in Split and check it falls back.
- [ ] **Step 5: Commit** "Sites page: Cards and Split layouts".

### Task 5: Spec, review, rulings, handoff

- [ ] **Step 1: Spec.** Check §6.14 and §12 match what was built.
- [ ] **Step 2: Whole-branch review** (`superpowers:requesting-code-review`, Opus) with the Review Focus. One fix pass, each fix with a test that failed first.
- [ ] **Step 3: Write `docs/superpowers/plans/2026-12-18-m5b-rulings.md`.**
- [ ] **Step 4: Update the handoff** to "M5 done, M6 next", with the owner's checks on the PC:
  - Settings: change the default PHP and the projects folder; New Laravel site uses both.
  - Start with Windows on; sign out and in: locaDev is in the tray, no window. Off: it doesn't start.
  - Ports: with nothing on, 80/443 and 1025/8025 read "locaDev", 3306 "free" (or "used by another program" with XAMPP running).
  - Appearance: try a few themes and Navigation Top; restart locaDev: the choices stay. Reset to Classic, then Undo.
  - Sites: switch to Cards and Split from the Sites page; turning a site on and Share work the same in each.
- [ ] **Step 5: Verification** (`superpowers:verification-before-completion`). Push the branch.
