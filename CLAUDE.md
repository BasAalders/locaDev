# locaDev — instructions for Claude

A Windows tray app (Tauri) for local `https://<name>.bas` development sites, in
the spirit of Laravel Herd. Full design: `docs/superpowers/specs/2026-12-17-locadev-design.md`.
Read it before doing any work.

## The owner

- Mostly **directs and tests**; does not review every line of code. Explain things in plain language, short and concrete.
- Ask before big changes to the design. Small calls: make them and say so.
- Tests the real app on their own Windows PC; sessions run on Linux.

## Model policy — which model does what

| Work | Model |
|---|---|
| Brainstorming, design docs, architecture decisions, implementation plans | **Opus** |
| **Security-sensitive code**: the elevated hosts helper, the control server and its checks, process supervision, self-update, anything that runs commands or writes outside the data folder | **Opus** |
| Code review of finished milestones, hard bugs | **Opus** |
| **UI design**: new screens, mockups, visual polish (use the `frontend-design` skill) | **Opus** |
| Routine implementation from an approved plan: Svelte pages, templates, straightforward tests, docs | **Sonnet** |
| Trivial mechanical tasks | **Haiku** (or Sonnet) |

If unsure, use Opus.

## Workflow

1. New feature or milestone → `superpowers:brainstorming` → update the design doc → owner approves.
2. `superpowers:writing-plans` → plan in `docs/superpowers/plans/YYYY-MM-DD-<milestone>.md`.
3. Execute **natively** with `superpowers:executing-plans`, with `superpowers:test-driven-development`.
4. One whole-branch review at the end of the milestone (`superpowers:requesting-code-review`), then `superpowers:verification-before-completion`.
5. One fresh session per milestone; push everything before ending a session.

## Hard rules

- Everything listens on `127.0.0.1` only.
- **Never build shell command strings.** `std::process::Command` with argument lists.
- The elevated hosts helper takes no paths or text from outside: it reads the app's own config and writes only the managed block.
- The off page's control endpoint does exactly one thing (turn that site on) and checks Origin and the site's token.
- Every nginx change is checked with `nginx -t` and rolled back on failure.
- Every child process lives in the app's Job Object, so nothing outlives the app.
- No secrets in the repo. No `unsafe` Rust without a comment justifying it.

## Stack & conventions

- `crates/core`: all logic that can be tested on any OS. `src-tauri`: Windows-only parts (`src/sys/`), commands, tray.
- `frontend/`: SvelteKit (adapter-static) + TypeScript + Tailwind 4 + `family-ui` (pinned by commit/tag). The app's CSS needs `@source '../node_modules/family-ui/dist';`. npm 11 is required (`npx -y npm@11 install` where npm 10 is installed).
- The look comes from `BasAalders/family-ui`: change the look there, then move both vpsManager and locaDev to its new tag. Every screen has empty, loading and error states.
- Before committing: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo check -p locadev --target x86_64-pc-windows-msvc`, and in `frontend/`: `npm run check && npm run build && npm test`.
- Linux sessions need Tauri's libraries for the workspace to build: `apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`.
- No CI: there are no paid Actions minutes. The build on the owner's PC is the real build check.
