<!--
For the maintainer and his agents. Outside pull requests are not accepted: open an issue and link your fork's branch there (see .github/CONTRIBUTING.md).
Title: a conventional commit (checked by CI), e.g. `fix(privacy): strip GPS from HEIC`. It becomes the squash commit on main.
Label: bug, translation or enhancement, so the release notes sort it.
-->

## What and why

<!-- What changed and why. Name the root cause for a fix. -->

Fixes #<!-- issue number; one "Fixes #n" line per issue so it closes on merge. Reporter: @handle (thanked in the release notes) -->

## How it was verified

<!-- The test that failed before and passes now, the commands run, and anything checked by hand. -->

## Security & Architecture Checklist

- [ ] **No new `unwrap()`/`expect()` outside tests** — Production code uses `?`, `match`, or `.unwrap_or_default()`. If added, include `// SAFETY:` comment justifying the panic.
- [ ] **Filesystem I/O validated via `revault_core::paths`** — All new filesystem operations pass through `src-tauri/core/src/paths.rs` validation before touching the system.
- [ ] **No secrets in diff** — No API keys, credentials, private keys, or sensitive data committed.
- [ ] **No Tauri in `revault-core`** — Business logic stays in `src-tauri/core/` (no Tauri dependency, so a `tauri::` import fails to compile); only `src/lib/ipc/` imports `@tauri-apps/*` (enforced by `ipc/boundary.test.ts`).
- [ ] **New dependencies reviewed for license** — If adding a crate, license is compatible (MIT, Apache 2.0, BSD, etc.) and cross-platform. Run `cargo deny check licenses` (from `src-tauri/`) to verify.
- [ ] **`unsafe` blocks justified** — Every `unsafe` has a `// SAFETY:` comment explaining why it's sound.

## Testing

- [ ] Tests added or updated for new logic (unit tests in `src-tauri/core/src/**/*.rs` or Vitest in `src/lib/**/*.test.ts`)
- [ ] **OR** N/A — no testable logic added (e.g., pure documentation, config-only changes)
- [ ] `cargo test` passes (from `src-tauri/`)
- [ ] `pnpm test` passes (Frontend)

## Tested On

<!-- CI runs the Rust tests on Linux, macOS and Windows. Tick where you ran the app by hand. -->

- [ ] macOS
- [ ] Windows
- [ ] Linux
