# M1a — Shared look package (`family-ui`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move vpsManager's look (themes, tokens, appearance engine, generic components) into a private npm package `family-ui` that vpsManager uses first and locaDev uses next, with vpsManager looking and behaving exactly as before.

**Architecture:** A new repo `BasAalders/family-ui` holds a Svelte 5 component library built with `@sveltejs/package`. App-specific data (page slots, layouts, looks' layout choices, storage key) stays in each app and is passed in through two factories: `createRegistry` and `createAppearance`. vpsManager's frontend depends on the package by git tag and deletes its own copies.

**Tech Stack:** Svelte 5, SvelteKit packaging (`@sveltejs/package`), TypeScript 5.9, Tailwind 4 tokens, vitest. Same versions as `vpsManager/frontend/package.json`.

**Spec:** `docs/superpowers/specs/2026-12-17-locadev-design.md` §6.6 (locaDev repo). vpsManager's own appearance design: `vpsManager/docs/superpowers/specs/2026-12-11-appearance-design.md`.

## Global Constraints

- The package holds **only the look**: tokens, themes, Looks' surface fields, appearance settings engine, layout engine, motion, generic components. No API calls, no session, no app routes.
- Both apps pin it by **git tag**: `"family-ui": "github:BasAalders/family-ui#vX.Y.Z"`.
- vpsManager must look and behave **exactly as before**: every existing vpsManager test passes unchanged in meaning (imports may change).
- vpsManager's checks before every commit there: `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`, `npm run check && npm run build && npm test` (vpsManager CLAUDE.md).
- Built-in theme ids stay `builtin.pilot`, `builtin.midnight`, `builtin.paper`, `builtin.aurora`, `builtin.ocean`, `builtin.duo`; default theme `builtin.pilot`, default light `builtin.paper`.
- The storage key stays `vpsm-appearance` in vpsManager (saved choices must survive the move).
- Uploaded/custom content can never run script (vpsManager appearance §8 contract) — the validators move unchanged.
- English only; IBM Plex Sans/Mono; Lucide icons.

## Review Focus

1. **A vpsManager user's saved appearance** (localStorage `vpsm-appearance`, also the legacy key) still loads after the switch → same look on first paint. Test: Task 4 keeps `appearance-settings.test.ts` and `appearance-prepaint.test.ts` passing against the package.
2. **The pre-paint script in `app.html`** must still mirror the package's lists → Task 4 keeps `appearance-prepaint.test.ts`, now importing the lists from the package.
3. **The server's update script builds the frontend with `npm ci` as the checkout owner** → the private git dependency must resolve over that user's SSH key. Task 5 adds a check to `installer/update.sh`'s preflight with a clear error.
4. **CI without access to the private package** fails with an unreadable npm error → Task 5 adds the token step and documents the secret name.
5. **CSS layer order** (themes, tokens, ui in `components`, appearance and motion unlayered) changes when the CSS moves → Task 3 exports one `family-ui/styles.css` that keeps the order exactly, and Task 4 replaces the imports in `app.css` with it.

---

### Task 1: Create the package repo and move the engine (pure TypeScript)

The owner creates the empty private repo `BasAalders/family-ui` first (Claude offers the "new repository" button). Then it is attached to the session.

**Files (in `family-ui`):**
- Create: `package.json` (name `family-ui`, `"type": "module"`, `svelte` + `exports` fields, scripts `package`, `check`, `test`), `svelte.config.js`, `vite.config.ts`, `tsconfig.json`, `README.md`
- Create (moved from `vpsManager/frontend/src/lib/appearance/`): `src/lib/appearance/{schema,validate,contrast,css,layout,motion,actions,undo,liveQueue,miniature}.ts`
- Create (moved): `src/lib/appearance/builtin/themes/*.json` (all six)
- Create (moved): `scripts/gen-themes.mts`
- Create (moved from vpsManager `tests/unit/`): `tests/unit/appearance-{validate,css,layout,motion,undo,miniature,themes}.test.ts`, `live-queue.test.ts`, `motion-actions.test.ts`, `appearance-fixtures.ts`

**Interfaces:**
- Produces: package entry `family-ui/appearance` re-exporting everything those files export today, unchanged names and types (`ThemeManifest`, `LookManifest`, `LayoutManifest`, `validateTheme`, `validateLook`, `validateLayout`, `themesFileCss`, …), plus `BUILTIN_THEMES: readonly ThemeManifest[]`.

- [ ] **Step 1:** Copy the files above; fix imports to relative paths. `layout.ts` and `validate.ts` currently import `SLOTS`/`SlotName` from `slots.ts`: change those functions to take the slot catalogue as a parameter (`slots: SlotCatalogue`, type `Record<string, SlotDef>`); move the `SlotDef`, `BlockDef`, `Band` types into `schema.ts`. `SlotName` becomes `string` in the package.
- [ ] **Step 2:** Update the moved tests to pass a fixture slot catalogue (copy vpsManager's `SLOTS` into `tests/unit/appearance-fixtures.ts` as `FIXTURE_SLOTS`).
- [ ] **Step 3:** Run `npm test` in `family-ui`. Expected: all moved tests PASS.
- [ ] **Step 4:** Commit `move appearance engine from vpsManager`.

### Task 2: Factories for registry and settings

**Files (in `family-ui`):**
- Create: `src/lib/appearance/registry.ts`, `src/lib/appearance/settings.ts` (from vpsManager's, made app-neutral)
- Test: `tests/unit/appearance-registry.test.ts`, `tests/unit/appearance-settings.test.ts` (moved, adapted)

**Interfaces:**
- Produces:
  - `createRegistry(cfg: { themes: readonly ThemeManifest[]; looks: readonly LookManifest[]; layouts: readonly LayoutManifest[]; slots: SlotCatalogue; defaultTheme: string; defaultLight: string; defaultLook: string }): Registry`
  - `interface Registry { themes; looks; layouts; slots; findTheme(id: string): ThemeManifest; findLook(id: string): LookManifest | null; layoutsFor(slot: string): LayoutManifest[]; findLayout(slot: string, id?: string): LayoutManifest; layoutByOptions(slot: string, want: Record<string,string>): LayoutManifest | null }` — same behaviour as today's functions.
  - `interface AppearanceStorage { read(key: string): string | null; write(key: string, value: string): boolean; remove(key: string): void }` and `localStorageAdapter: AppearanceStorage` (today's try/catch behaviour; `storageWorks` turns false on failure).
  - `createAppearance(cfg: { registry: Registry; storage: AppearanceStorage; key: string; legacyKey?: string }): Appearance` where `Appearance` holds today's exports as members: `appearance`, `storageWorks`, `currentTheme`, `motionLevel`, `reducedMotion`, `update`, `applyLook`, `settingsForLook`, `setLayout`, `resetToClassic`, `restore`, `start` (was `startAppearance`), `layoutFor`, `isChangedFromLook`, `attrsFor`, `parseSettings`.

- [ ] **Step 1:** Adapt the moved registry and settings tests to build a registry from the six themes, vpsManager's five looks and its layouts as fixtures, and a fake `AppearanceStorage` (a `Map`), with `key: 'vpsm-appearance'`, `legacyKey` = vpsManager's old key. Assertions stay as they are today.
- [ ] **Step 2:** Add `test('a storage write failure flips storageWorks and keeps the in-memory change')`: fake storage whose `write` returns false → after `update({motion:'off'})`, `get(storageWorks) === false` and `get(appearance).motion === 'off'`.
- [ ] **Step 3:** Run tests → FAIL (factories missing).
- [ ] **Step 4:** Implement both factories by wrapping today's module code in closures; no behaviour change. The dev-only validation of built-ins runs inside `createRegistry` when `import.meta.env.DEV`.
- [ ] **Step 5:** Run `npm test` → PASS. Commit `registry and settings as factories`.

### Task 3: Components and styles

**Files (in `family-ui`):**
- Create (moved from `vpsManager/frontend/src/lib/ui/`): `Alert, Badge, Button, Card, EmptyState, Input, Kbd, LineChart, Modal, PasswordInput, ProgressBar, Skeleton, StatTile, Steps, ThemeToggle, Toast, UsageBar, CopyField .svelte`, `menuKeys.ts`, `tokens.css`, `ui.css`, `appearance.css`, `motion.css`, generated `themes.css`
- Create (moved helpers they need): `src/lib/chart.ts`, `src/lib/clipboard.ts`, `src/lib/toast.ts` (from `stores/toast`)
- Create (moved from `lib/appearance/`): `Choice, LayoutMenu, LayoutMiniature, Miniature, PageLayout, ViewMiniature .svelte`
- Create: `src/lib/styles.css`, `src/lib/index.ts`
- Test (moved): `chart.test.ts`, `menu-keys.test.ts`, `tokens.test.ts`

**Interfaces:**
- Produces: `family-ui` (components + `toast` store + helpers), `family-ui/appearance` (Task 1–2 + the appearance Svelte components, which now take `appearance: Appearance` / `registry: Registry` as props instead of importing module singletons), `family-ui/styles.css`.
- Stays in vpsManager (app-specific, imports session/API/nav): `ActivityBar, AgentBadge, AuthShell, CommandPalette, Faceplate, ImpersonationBanner, JobLog, Logo, NavList, RecoveryCodes, Sidebar, StatusDot, TopBar, TopNav, TwoFactorSetup`, `sites.css`, `databases.css`.

- [ ] **Step 1:** Move the files; replace `$lib/...` imports with package-relative ones. `styles.css` contains, in this order: `themes.css`, `tokens.css`, `ui.css layer(components)`, `appearance.css` (unlayered), `motion.css` (unlayered), with the comments from vpsManager's `app.css` explaining why.
- [ ] **Step 2:** `npm run check` (svelte-check, `--fail-on-warnings`) → PASS; `npm test` → PASS; `npm run package` → `dist/` built.
- [ ] **Step 3:** Commit, tag `v1.0.0`, push tag.

### Task 4: vpsManager uses the package

**Files (in `vpsManager`, on a branch):**
- Modify: `frontend/package.json` (add `"family-ui": "github:BasAalders/family-ui#v1.0.0"`), `frontend/src/app.css` (import `family-ui/styles.css` in place of the five moved files; keep `sites.css`, `databases.css`, fonts, `@theme`)
- Create: `frontend/src/lib/appearance/index.ts` — vpsManager's own `slots.ts`, `pages.ts`, looks and layouts JSON stay here; it builds `export const registry = createRegistry({...})` and `export const appearance = createAppearance({ registry, storage: localStorageAdapter, key: 'vpsm-appearance', legacyKey: <today's OLD_KEY> })`, and re-exports the old names (`startAppearance = appearance.start`, `update`, `applyLook`, …) so the 85 importing files change as little as possible.
- Modify: every file importing a moved module → import from `family-ui` / `family-ui/appearance` / `$lib/appearance` (the re-export).
- Delete: the moved files and moved tests from vpsManager.
- Modify: `tests/unit/appearance-prepaint.test.ts` → compare `app.html`'s lists with the package's exported lists.

- [ ] **Step 1:** Make the changes; `npm ci` in `frontend`.
- [ ] **Step 2:** Run `npm run check && npm run build && npm test` → all PASS, no warnings.
- [ ] **Step 3:** Run the Playwright suite once (`npm run test:e2e -- --trace off`) → PASS. Compare a screenshot of the dashboard and the Appearance page in each of the five Looks with `main` (same pixels within anti-aliasing).
- [ ] **Step 4:** `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test` → PASS (panel embeds the build).
- [ ] **Step 5:** Commit `use family-ui for the shared look`.

### Task 5: CI and server access to the private package

**Files (in `vpsManager`):**
- Modify: `.github/workflows/ci.yml` — before `npm ci`: `git config --global url."https://x-access-token:${{ secrets.FAMILY_UI_TOKEN }}@github.com/".insteadOf "ssh://git@github.com/"` (and the same for `git@github.com:`).
- Modify: `installer/update.sh` — preflight: as the checkout owner, `git ls-remote git@github.com:BasAalders/family-ui.git` must succeed, else `die "this user's SSH key cannot read BasAalders/family-ui; see docs/install.md"`.
- Modify: `docs/install.md` — one step: the owner's GitHub SSH key must have access to `family-ui` (true for a personal key); CI secret `FAMILY_UI_TOKEN` (fine-grained, `family-ui` only, Contents: read).

- [ ] **Step 1:** Make the changes. Ask the owner to add the `FAMILY_UI_TOKEN` secret to vpsManager.
- [ ] **Step 2:** Push the branch; CI → green.
- [ ] **Step 3:** Owner updates the server with the panel's Update button; the preflight passes and the panel looks the same. (Owner check.)
- [ ] **Step 4:** Ask the owner before merging the vpsManager branch.
