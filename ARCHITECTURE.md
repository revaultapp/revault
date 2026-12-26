# ReVault architecture

ReVault is an offline desktop app for images, video and PDFs: compress, convert,
resize, find duplicates, strip private metadata, trim and compress video, export
GIFs, and PDF tools. It is a Tauri v2 app: a Rust backend that does all the
work, and a Svelte 5 + TypeScript frontend that only shows state and starts
jobs. There is no server, no account and no telemetry ([offline only](#offline-only-zero-telemetry)).
The reasons behind the layout are in [Key decisions](#key-decisions).

## Layout

```
src-tauri/                 Cargo workspace root, Tauri app crate "revault"
  core/                    crate revault-core: all business logic, no Tauri dependency
    src/image/             compress, codecs, resize, decode (HEIC, AVIF, JXL), thumbnails
    src/video/             compress, trim, audio extract
    src/pdf/               optimize, merge/split, images to PDF, Word to PDF, organize, sign,
                           protect/unlock, render (pdfium), searchable (OCR text layer)
    src/ocr/               PP-OCRv6 text detection + recognition on tract
    src/tools/             on-demand ffmpeg, gifski and OCR model downloads
    src/privacy.rs dedupe.rs scanner.rs gif.rs paths.rs cancel.rs error.rs
    src/open.rs            right-click / Open With paths (`--action <tool> <paths>`), validated before the UI sees them
  mcp/                     crate revault-mcp: MCP server (`revault mcp --allow <dir>`), thin adapter over core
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
in core does not compile ([pure core crate](#pure-core-crate-thin-tauri-adapters)). Code
grouped by feature, not by layer. Commands receive arguments, run core work on a
blocking thread (`commands::blocking`, or `spawn_blocking` for core calls that
cannot fail) and return the result; anything that needs `tauri::` (resource
paths, events, app handle) stays in the command. A string that picks an option
arrives as a core enum (`serde(rename_all = "lowercase")`), not a `match`.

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
4. Core validates the output folder and reserves a new non-clobbering
   `{stem}_stripped.{ext}` per file (`paths::output_path`), validates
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
- The cancellable jobs (video compress, audio extract, GIF export, PDF to
  images, OCR and its model download) return `revault_core::Error` and signal a cancel with
  `Error::Cancelled`, never with a message string. The photo batches (Optimize, Convert,
  Resize) keep what they finished, so a cancelled one answers `Ok` with those photos;
  the ones the cancel left out are missing from the list.
- Rust can only stop a job it has already registered, so the frontend sends every job that has a
  Cancel through `cancellable` (`ipc/`): it never sends one cancelled before that, and repeats a
  cancel that got to Rust before its job.
- Every command returns `Result<T, revault_core::Error>`; the other families
  convert at the boundary (`?`, `.map_err(Error::from)`). On the wire it is
  `{"kind":"cancelled"}` or `{"kind":"failed","message":"..."}`, read in the
  frontend only through `isCancelled(e)` / `errorMessage(e)` from `ipc/`
  ([one IPC error contract](#one-ipc-error-contract-cancelled-or-failed)).
- Per-file failures in a batch are data in the result, not an IPC error.
- No `unwrap()` / `expect()` in production code without a `// SAFETY:` comment.

## Tests

- Rust: inline `#[cfg(test)] mod tests` next to the code they test, mostly in
  `revault-core`, plus integration tests on real-export fixtures in
  `src-tauri/core/tests/` (see `tests/fixtures/README.md`). Run
  `cd src-tauri && cargo test`. The `#[ignore]` tests that need pdfium or the
  downloaded OCR models run in CI on Ubuntu; the one opening Protect output
  with its password binds pdfium directly, which is safe only because it is
  the sole pdfium user in its test process.
- Frontend: Vitest, `*.test.ts` next to the source (`src/**/*.test.ts`, jsdom).
  Includes the IPC boundary test, locale key parity and color contrast checks.
- End to end: `pnpm e2e` (WebdriverIO, `e2e/`) drives a debug build that embeds a
  localhost WebDriver server (`tauri-plugin-wdio-webdriver`, Cargo feature `e2e`,
  config `tauri.e2e.conf.json` with its own identifier). No WebDriver can drive the
  native file picker, so in `VITE_E2E` builds `ipc/index.ts` `open()` returns paths a
  spec preset; that build also skips the update check. Release builds have neither,
  and a CI step fails if they ever do.
- CI: one Ubuntu job runs Prettier, build, type check, Vitest, `cargo fmt`, strict clippy,
  `cargo audit`, `cargo deny` and Rust tests; macOS and Windows run clippy and
  Rust tests.

## Rules for contributors

- Business logic goes in `revault-core`. Commands stay thin.
- Every filesystem path from the frontend goes through `paths` before use.
  Never overwrite: outputs get a fresh name from `paths::output_path`, then
  are written with `paths::write_new` (`create_new`) or through a temp file
  that is installed at the end.
- Frontend: Svelte 5 runes, component-scoped CSS with tokens from `app.css`,
  no Tailwind. Every user-facing string goes through i18n in all five locales.
- No network calls beyond the updater and the user-started sidecar downloads,
  and no telemetry ([offline only](#offline-only-zero-telemetry)).
- New dependencies need a permissive license (`cargo deny` checks Rust crates).
- Before a PR: `pnpm format:check`, `pnpm check`, `pnpm test`, `pnpm build`, and in `src-tauri/`
  `cargo fmt --all -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test`.
- A decision that future contributors would ask "why?" about gets a short
  entry in [Key decisions](#key-decisions): the decision and the reason.

## Key decisions

### Pure core crate, thin Tauri adapters

All business logic lives in its own crate, `revault-core` (`src-tauri/core/`),
whose `Cargo.toml` has no Tauri dependency, so the compiler enforces the
boundary that a CI grep for `use tauri::` used to guard (and missed fully
qualified paths). Inside it, code is grouped by feature, not by layer. There
are no DDD layers or single-implementation traits: ReVault has no database,
server or long-lived domain state, every feature is "take files, transform
them, report results". Core tests run with plain `cargo test`, no Tauri
runtime. If a second front end (a CLI) ever appears, the crate is already
the reuse point.

### One IPC error contract: cancelled or failed

Cancellation used to be the string `"cancelled"`, detected in the frontend
with `msg.includes("cancelled")`, so any error that contained the word read
as a cancel. Every command now returns `revault_core::Error`
(`Cancelled | Failed(String)`), serialized as `{"kind":"cancelled"}` or
`{"kind":"failed","message":"..."}`. Cancel detection is a tag check, and all
stores share one handler (`isCancelled` / `errorMessage`). Core keeps its two
internal families and converts only at the boundary; per-file batch failures
stay data (`Option<String>`), not errors.

### Word to PDF in-process; no other Office conversion

Word (.docx) to PDF uses `jubarte-render`, a pure-Rust layout engine
(Apache-2.0), linked into `revault-core`: no sidecar, no download. It beat
`docxide-pdf` on Word-made reference PDFs, and its embedded Carlito and
Liberation fonts (metric-compatible with Calibri, Arial, Times New Roman
and Courier New) make the layout independent of the fonts a machine has.
A .docx is an untrusted ZIP laid out in-process, so `pdf/from_docx.rs`
inflates every entry before the engine runs and refuses too many entries,
more than 256 MiB inflated, a 100x ratio past 1 MiB, or more than 8 MiB of
XML. XLSX/PPTX and PDF to Word stay out: LibreOffice adds about 300 MB and
is not closer to Word, OnlyOffice is AGPL, and no PDF to DOCX engine
rebuilds paragraphs and tables without an AGPL dependency.

### pdfium behind a single-thread actor

pdfium is not thread-safe, and `pdfium-render`'s `thread_safe` feature adds
an unsound blanket `Send + Sync` that segfaults under concurrency (upstream
issue #262).

- `pdfium-render` is used with `default-features = false`, which drops
  `thread_safe`.
- All pdfium calls go through one render thread (an actor in
  `core/src/pdf/render.rs`); the `Pdfium` instance never leaves it, callers
  send it work over a channel through `on_render_thread`. Rendering is
  serialized, which is fine for one user-driven job at a time.
- `pdfium-render` is capped `>=0.9.3, <0.9.7`: in 0.9.7 and 0.9.8
  `Pdfium::new` initializes pdfium only with `thread_safe` on, so without it
  the first PDF opened segfaults, whatever the pdfium binary. Raising the cap
  requires the ignored real-render test to pass (run in CI on Ubuntu).

### JPEG XL is decode-only

`.jxl` is accepted as input (decoded with the pure-Rust `jxl-oxide`, with the
same dimension limits as other formats) but never offered as output, because
most browsers, viewers and upload forms cannot open it yet. Outputs stay
JPEG, PNG, WebP and AVIF, and there is no JXL encoder dependency. Revisit
when Chrome displays JPEG XL by default.

### Global decode budget, image batches off the rayon pool

One image may decode up to 120 MP (`MAX_DECODE_PIXELS`, ~1 GB peak), and
batches ran one image per core, so a batch of large photos could exhaust a
low-RAM machine.

- `image/budget.rs` caps the pixels decoded at once across compress,
  convert, resize, thumbnails and dedupe at 240 MP (two full-size photos, or
  ~20 12 MP phone photos, so ordinary batches keep full parallelism).
  `check_decode_budget` reserves right after the header is read and the item
  holds it until its encode finishes. A single image above the cap runs
  alone instead of failing.
- AVIF output counts 5x its pixels (`AVIF_WEIGHT`): rav1e needs ~2.5 GB
  for a 48 MP photo against ~450 MB for JPEG, WebP or PNG. Thumbnails and
  dimension reads may start one image (120 MP) above the cap, so they never
  wait behind a long batch encode.
- Compress/convert and resize batches run on scoped OS threads (`par_map`),
  not rayon `par_iter`: a rayon worker blocked on the budget can sit on top
  of a stolen job that a budget holder's oxipng or ravif work is waiting
  for, which deadlocks. Waiting is therefore limited to non-rayon threads
  that hold nothing; rayon workers and holders never wait.

### ffmpeg and gifski are downloaded on demand, with pinned SHA-256

ffmpeg (GPL static builds, for libx264/libx265) and gifski (AGPL-3.0) are
not bundled: that would add tens of MB for users who never touch video and
mix GPL/AGPL binaries into the MIT installer.

- The user starts the download from the Video page the first time a
  feature needs it; the binary goes into the app data directory.
- Every archive URL is fixed and versioned, with its SHA-256 pinned in
  source and checked before extraction; a mismatch installs nothing.
  Updating a sidecar means changing URL and hash together.
- All three (ffmpeg, gifski, OCR models) go through one fetch,
  `tools::fetch_verified`: in memory, capped in size, hash-checked.
- Developer path overrides (`REVAULT_GIFSKI_PATH`, `REVAULT_PDFIUM_PATH`)
  exist only in debug builds.
- pdfium is the exception: it is loaded in-process, so it is bundled.
- The OCR models (PP-OCRv6 small, Apache-2.0, ~31 MB) follow the same rule
  from the PDF page: Hugging Face URLs pinned to a commit, SHA-256 checked on
  download and again before every load. They run on tract (pure Rust)
  because ONNX Runtime ships no macOS x86_64 build and needs macOS 14+.

### Leftover temporary files are found by their name, not from a list

A forced quit or a power cut in the middle of a job leaves its hidden
`.{stem}.revault-tmp-…` file, which can be gigabytes, in the user's folder.

- A list of pending files would be a record of people's files, which ReVault
  does not keep. The name carries the proof instead: the generation of the
  process that made it, a random number. `running.lock`, in the app's local data
  folder, holds those numbers and nothing about files.
- Every process that writes, the app and `revault mcp`, keeps that file locked
  while it lives; the system releases it when the process dies. A process that
  finds nobody else adds a new generation, so the ones before it are dead
  (`Session` in `core/src/paths.rs`). In a copy of the file (a new computer set
  up from a backup) the list starts empty: there they may be alive.
- The app, never the MCP server, moves those files to the Trash when a job is
  about to write in the same folder, and only if untouched for an hour. No other
  folder is looked at, so a leftover stays until that folder is used again.
- Folder scans, Duplicates and the MCP server never list a file with such a name
  (`paths::is_temporary_output`), and no output can take one.

### MCP server in the app executable, stdio only

`revault mcp --allow <dir>…` runs ReVault's tools for MCP-compatible assistants
(see `MCP.md`). It is a separate crate, `revault-mcp`, linked into the app
binary and dispatched in `main.rs` before Tauri starts.

- Same executable: no second copy of mozjpeg, ravif, lopdf and the rest in the
  installer, and nothing new to install. A separate crate keeps rmcp and its
  schemas out of `revault-core` and its tests free of Tauri.
- stdio only, with rmcp's HTTP transport not compiled in: no port, so no DNS
  rebinding or local-caller authentication to get right. The host starts and
  stops the process.
- Access is decided by the server, not the client: the `--allow` folders are the
  only roots (`paths::confine`). MCP `roots` is deprecated in the 2026-07-28
  spec and tool annotations are untrusted hints, so neither is relied on.
- No tool deletes or overwrites. Deleting goes back to the app through the
  `--action` handoff, where the person presses the button.

### Offline only, zero telemetry

Users hand ReVault personal photos, videos and documents, often to strip
location and device data before sharing, so files never leave the machine.

- No account, server, cloud feature, telemetry, analytics, crash reporting
  or usage ping. Settings shows a static statement, not a toggle: there is
  nothing to turn on.
- The only network requests are the update check and download (GitHub
  `latest.json`, verified with the embedded updater key) and the
  user-started sidecar downloads above. Neither sends file contents, names
  or usage data.
- The MCP server makes no network request; what an assistant reads from its
  results goes to that assistant's provider, which the docs say plainly.
- A PR that adds any other network call, or any telemetry (even opt-in), is
  out of scope. Priorities come from issues and bug reports.
