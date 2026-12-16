# ReVault Agent Guide

## Product

ReVault is an offline-first desktop app for image and video optimization: compression, conversion, resize, duplicate analysis, privacy metadata stripping, video compression, and GIF export.

Core positioning: open source, local-only processing, cross-platform desktop, no server dependency.

## Stack

- Tauri v2 desktop app.
- Frontend: Svelte 5 runes, TypeScript, SvelteKit 3 SPA/static adapter, Vite 8. Kit config lives in the `sveltekit()` plugin call in `vite.config.js` (there is no `svelte.config.js`).
- Backend: Rust. Business logic belongs in Rust, not TypeScript.
- Package manager: `pnpm` only.
- Font: Plus Jakarta Sans.
- Icons: `@lucide/svelte` by default. Two deliberate branded exceptions use custom duotone SVGs: the sidebar set in `src/lib/components/icons/`, and the Settings-only set in `src/lib/components/settings-icons/`. Both use a complete primary stroke plus a non-essential `--icon-duo` fill layer; do not extend either exception to unrelated pages.

## Commands

```bash
# One-time per clone: fetch the bundled pdfium dylib for PDF → Images.
# resources/pdfium/ is gitignored; tauri dev/build need it present to bundle.
./scripts/fetch-pdfium.sh

pnpm dev
pnpm tauri dev
pnpm build
pnpm check
pnpm test

cd src-tauri && cargo test
cd src-tauri && cargo fmt --all -- --check
cd src-tauri && cargo clippy --workspace -- -D warnings
cd src-tauri && cargo audit
```

CI runs the same strict clippy (`--all-targets --all-features`) as the local review command below, so test-target lints fail the PR, not just the local run:

```bash
cd src-tauri && cargo clippy --all-targets --all-features -- -D warnings
```

## Architecture Rules

- `src-tauri/src/core/`: pure Rust business logic. No `tauri::` imports.
- `src-tauri/src/commands/`: thin Tauri IPC wrappers only. Validate/receive args, call `core`, return results.
- Frontend stores/components handle UI state and orchestration only.
- File path validation must go through `core::paths` before filesystem operations.
- Output paths must avoid clobbering existing files.
- Error types in `core/` follow a deliberate split: simple in-process encode/decode ops return `Box<dyn Error>` (wrapping heterogeneous library errors); cancellable job/progress-callback ops (`video`, `gif`, `pdf_render`) return `String` (errors are already-formatted human messages, and the IPC boundary normalizes to `String` anyway). Match the family you're extending.
- Design-system exception: the Dashboard scan CTA intentionally uses the `--chart-hero-a/b` gradient to tie it to the chart's hero bar (contrast pre-validated in `app.css`). It is the only permitted gradient button; don't replicate it elsewhere or "fix" it back to flat.

## Current Modules

Rust core modules:

- `compression`: JPEG/PNG/WebP/AVIF image optimization and output path resolution (JXL is decode-only, used for thumbnails — no JXL encoding).
- `dedupe`: SHA256 exact duplicate detection and pHash similar mode.
- `gif`: GIF export via gifski sidecar.
- `heic`: native HEIC decode helpers.
- `image_io`: format detection, thumbnails, dimensions.
- `paths`: shared input path and output suffix validation.
- `pdf`: PDF metadata stripping, stream compression, and merge/split.
- `privacy`: EXIF/GPS/metadata reading and stripping.
- `resize`: image resize engine.
- `scanner`: folder image scanning.
- `video`: FFmpeg sidecar video compression, trim, privacy modes, preview/size estimation.

Tauri command modules mirror the app features: `compress`, `convert`, `dedupe`, `delete`, `gif`, `pdf`, `privacy`, `resize`, `scanner`, `thumbnail`, `video`.

## Frontend Structure

- `src/routes/+layout.svelte`: shell with sidebar/topbar/content.
- `src/routes/+page.svelte`: manual page switch based on `activePage`.
- `src/lib/components/`: page and shared UI components.
- Import from `src/lib` with the `#lib` subpath alias (`package.json` `imports`) and the real file extension, e.g. `#lib/stores/nav.ts`, `#lib/i18n/index.ts`. SvelteKit 3 no longer provides `$lib`.
- `src/lib/stores/`: shared state and store tests.
- Routing is manual via `src/lib/stores/nav.ts`, not SvelteKit file routes.
- Use Svelte 5 runes in components. Avoid legacy reactive patterns in new code.
- Use component-scoped CSS and tokens from `src/app.css`; no Tailwind.

Current sidebar pages:

- Dashboard
- Optimize
- Duplicates
- Privacy
- Video
- PDF
- Settings

## Feature Status

- Image compression: mature. JPEG via mozjpeg, PNG via oxipng, WebP, AVIF, screenshots warnings, output-folder support.
- Convert/resize: implemented, with default output folder fallback and anti-upscale UX for resize. Optimize, Convert, and Resize share one `qualityPreset` store (compress-owned); resize maps the preset per-format in Rust (`resolve_encode_params`, values pinned to `compression.rs`).
- Duplicate analysis: exact SHA mode plus Similar pHash mode for near duplicates.
- Privacy: image metadata scan/strip UI, selective GPS/device/date/author stripping.
- Video: FFmpeg sidecar, presets, cancellation, size prediction, privacy modes `off | smart | gps_only | full` (applied to both compress and trim — trim stays a lossless stream-copy; privacy args are container-level via `trim_privacy_args`), trim to start/end range.
- GIF export: implemented via gifski sidecar from the Video flow.
- PDF Tools: metadata stripping, stream compression with embedded image re-encoding, and merge/split (combine PDFs, extract page ranges).
- Dashboard: implemented with savings, storage analysis, quick actions, and recent activity; charts, component interactions, localization, responsive layout, and accessibility are covered by frontend tests.
- Settings: theme (light/dark/system), language selector, default output folder, global processing defaults (image preset, video preset, video privacy — `null` = remember last use; non-null values seed the tool stores at init AND propagate to them live, wired via `persistedWithGlobalDefault` in `utils.ts`; persisted values are guarded by try/catch + allowlist validators), a static zero-telemetry statement, and the app version injected from `package.json` via `__APP_VERSION__` (Vite `define`).
- Localization: UI shipped in English, Spanish, French, German, and Brazilian Portuguese (`src/lib/i18n/locales/`). Add a locale by creating `<xx>.ts` (annotate `: Dictionary` for compile-time key parity) and wiring it in `i18n/index.ts` + `stores/locale.svelte.ts`; `locale.test.ts` enforces key parity across every registered locale. zh-Hans (and then ja) deferred pending a CJK font fallback — Plus Jakarta Sans has no CJK coverage.
- Removed/deferred scope: organize/rename, collage, watermark, cloud, OCR.

## Design Tokens

Source of truth is `src/app.css`.

- Accent: `--accent: #10D87A`.
- Light background: `--bg-main: #f0f3f6`.
- Dark background: `--bg-main: #060808`.
- Chrome/sidebar background: `--chrome-bg: #0c0f0e`.
- Radius tokens: `--radius-sm`, `--radius-md`, `--radius-lg`, `--radius-xl`.
- Animation tokens: `--duration-fast`, `--duration-normal`, `--duration-slow`, `--ease-out`, `--ease-spring`.

## Testing Baseline

Current test suite (verified 2026-07-19, including the cross-screen coherence package and Dashboard chart/component, localization, responsive, and accessibility coverage):

- Rust: 247 unit tests via `cd src-tauri && cargo test` (+1 `#[ignore]` real-render test, run in CI on ubuntu and locally with `REVAULT_PDFIUM_PATH` set).
- Frontend: 340 Vitest tests via `pnpm test`.
- Total: 587 passing tests.

Always verify counts after changing tests by running the commands above; this section should be updated when tests are added or removed.

## Git Notes

- Default branch: `main`.
- Commit style: conventional commits, for example `fix(security): ...`, `feat(video): ...`, `docs: ...`.
- Do not commit stale research docs as active product truth. If a research/spec doc is useful but old, clearly label it historical before committing.
- `AGENTS.md` is the maintained agent guide. Do not recreate a duplicate `CLAUDE.md` in this repo.

## Useful Docs

- `README.md`: public overview.
- `CONTRIBUTING.md`: contribution guidelines.
- `NEXT_STEPS.md`: current working backlog (if present).
