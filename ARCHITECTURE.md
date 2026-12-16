# ReVault architecture

> The layout below is the result of the 2026-12 restructure, including the IPC
> error contract of [ADR 0002](docs/adr/0002-ipc-error-contract.md). Decisions
> and their reasons are in [docs/adr/](docs/adr/).

ReVault is an offline desktop app for images, video and PDFs: compress, convert,
resize, find duplicates, strip private metadata, trim and compress video, export
GIFs, and PDF tools. It is a Tauri v2 app: a Rust backend that does all the
work, and a Svelte 5 + TypeScript frontend that only shows state and starts
jobs. There is no server, no account and no telemetry ([ADR 0007](docs/adr/0007-offline-zero-telemetry.md)).

## Layout

```
src-tauri/                 Cargo workspace root, Tauri app crate "revault"
  core/                    crate revault-core: all business logic, no Tauri dependency
    src/image/             compress, codecs, resize, decode (HEIC, JXL), thumbnails
    src/video/             compress, trim, audio extract
    src/pdf/               optimize, merge/split, images to PDF, render (pdfium)
    src/tools/             on-demand ffmpeg and gifski downloads
    src/privacy.rs dedupe.rs scanner.rs gif.rs paths.rs cancel.rs error.rs
  src/commands/            thin Tauri IPC adapters, one file per feature
  src/lib.rs               plugin setup and command registration
src/
  routes/                  app shell layout and the page switch (routing is a store, not files)
  lib/ipc/                 the only code that imports @tauri-apps/*
  lib/features/<feature>/  page, panels and store of one feature
                           (dashboard, optimize, duplicates, privacy, video, pdf, settings, updates)
  lib/ui/                  reusable components (Button, DropZone, ToolShell, icons, ...)
  lib/shell/               app chrome (Sidebar, TopBar, WindowControls)
  lib/shared/              i18n, locale, navigation, history, savings, utils, types
  app.css                  design tokens
```

**Rust boundary.** `revault-core` has no Tauri dependency, so a `tauri::` import
in core does not compile ([ADR 0001](docs/adr/0001-pure-core-crate.md)). Code
grouped by feature, not by layer. Commands receive arguments, run core work on a
blocking thread (`spawn_blocking`) and return the result; anything that needs
`tauri::` (resource paths, events, app handle) stays in the command.

**Frontend boundary.** Only `src/lib/ipc/` imports `@tauri-apps/*`;
`ipc/boundary.test.ts` fails the test run if any other non-test source file
does (tests may mock `@tauri-apps/*` directly).
`ui/`, `shell/` and `shared/` do not import from `features/`.
Imports use the `#lib/*` alias (`package.json` `imports`).

## One feature end to end: Privacy strip

1. `features/privacy/PrivacyPage.svelte`: the user drops files (`ui/DropZone`)
   and picks what to remove. Files and options live in the feature store
   `features/privacy/privacy.ts`.
2. The page calls `invoke("strip_files_selective", { paths, outputDir, stripGps, ... })`
   from `#lib/ipc`.
3. `src-tauri/src/commands/privacy.rs` builds `StripOptions` and runs
   `revault_core::privacy::strip_selective_batch` in `spawn_blocking`.
4. Core validates the output folder (`paths::validate_output_dir`), reserves a
   new non-clobbering name per file (`paths::first_available_path`), validates
   each input (`paths::validate_input_path`) and strips in parallel (rayon).
   Originals are never modified.
5. Core returns `Vec<StripResult>`: one entry per file, with `error: Some(..)`
   for files that failed, so one bad file does not fail the batch.
6. The page marks each file done or failed in the store and records the result
   in `shared/history` and `shared/activity` for the Dashboard.

## Errors

- Inside core, two families on purpose: in-process encode/decode returns
  `Box<dyn Error>`; helpers return a formatted `String`. Extend the family you
  are in.
- The four cancellable jobs (video compress, audio extract, GIF export, PDF to
  images) return `revault_core::Error` and signal a cancel with
  `Error::Cancelled`, never with a message string.
- Every command returns `Result<T, revault_core::Error>`; the other families
  convert at the boundary (`?`, `.map_err(Error::from)`). On the wire it is
  `{"kind":"cancelled"}` or `{"kind":"failed","message":"..."}`, read in the
  frontend only through `isCancelled(e)` / `errorMessage(e)` from `ipc/`
  ([ADR 0002](docs/adr/0002-ipc-error-contract.md)).
- Per-file failures in a batch are data in the result, not an IPC error.
- No `unwrap()` / `expect()` in production code without a `// SAFETY:` comment.

## Tests

- Rust: inline `#[cfg(test)] mod tests` next to the code they test, mostly in
  `revault-core`, plus integration tests on real-export fixtures in
  `src-tauri/core/tests/` (see `tests/fixtures/README.md`). Run
  `cd src-tauri && cargo test`. One `#[ignore]` real-render pdfium test runs in
  CI on Ubuntu.
- Frontend: Vitest, `*.test.ts` next to the source (`src/**/*.test.ts`, jsdom).
  Includes the IPC boundary test, locale key parity and color contrast checks.
- CI: one Ubuntu job runs Prettier, build, type check, Vitest, `cargo fmt`, strict clippy,
  `cargo audit`, `cargo deny` and Rust tests; macOS and Windows run clippy and
  Rust tests.

## Rules for contributors

- Business logic goes in `revault-core`. Commands stay thin.
- Every filesystem path from the frontend goes through `paths` before use.
  Never overwrite: outputs get a fresh name or a temp file that is installed
  at the end.
- Frontend: Svelte 5 runes, component-scoped CSS with tokens from `app.css`,
  no Tailwind. Every user-facing string goes through i18n in all five locales.
- No network calls beyond the updater and the user-started sidecar downloads,
  and no telemetry ([ADR 0007](docs/adr/0007-offline-zero-telemetry.md)).
- New dependencies need a permissive license (`cargo deny` checks Rust crates).
- Before a PR: `pnpm format:check`, `pnpm check`, `pnpm test`, `pnpm build`, and in `src-tauri/`
  `cargo fmt --all -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test`.
- A decision that future contributors would ask "why?" about gets an ADR in
  [docs/adr/](docs/adr/).
