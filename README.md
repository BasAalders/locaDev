# locaDev

Local websites on Windows: add a folder and it becomes `https://<name>.bas`,
served by the app's own nginx and PHP. Sites are off until you turn them on.

Design: `docs/superpowers/specs/2026-12-17-locadev-design.md`.

## Install

On the Windows PC, download `scripts/install.ps1` from this repository and run it
in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1
```

It lists any build tools that are missing (Git, Node with npm 11, Rust, the
Visual Studio C++ Build Tools) with the `winget` line for each, checks that git
can read this repository and `BasAalders/family-ui`, clones `main` into
`%LOCALAPPDATA%\locaDev\source`, builds the app and runs its installer. After
that the app updates itself by building new commits on `main` the same way.

Run the script again at any time to rebuild from the newest `main`.

## Develop

- Rust workspace: `crates/core` (all logic, tested on any OS) and `src-tauri`
  (the Windows app).
- `frontend/`: SvelteKit + family-ui. Needs npm 11 (`npx -y npm@11 install`).
- Before committing:

  ```bash
  cargo fmt --all && cargo clippy --all-targets -- -D warnings && cargo test
  ```

  ```bash
  cd frontend && npm run check && npm run build && npm test
  ```

  ```bash
  cargo check -p locadev --target x86_64-pc-windows-msvc
  ```
