# ReVault Agent Guide

## Product

ReVault is an offline-first desktop app for image and video optimization: compression, conversion, resize, duplicate analysis, privacy metadata stripping, video compression, and GIF export.

Core positioning: open source, local-only processing, cross-platform desktop, no server dependency.

## How Work Is Done

Mandatory for every session and agent in this repo. On the maintainer's machine, a hook lets a general-purpose agent start only on Opus with a brief that names both ponytail skills, keeps `revault-*` agents on Opus, and allows `gh pr create` only from a subagent on Opus at high effort or more that has used both skills and left the changed files formatted. The rest, the worktree and the project skill included, is on whoever does the work. The `revault-*` agents and skills named here live in the maintainer's `.claude/`, which is not in git; `ponytail` is a Claude Code plugin.

1. Every change is made by an agent on Opus at high effort, in its own worktree (`revault-implementer`). Independent changes run in parallel; two agents never edit the same file at once. The main session plans, coordinates and answers questions.
2. The agent loads `ponytail:ponytail` before writing and runs `ponytail:ponytail-review` on its own diff before the pull request, plus the one project skill that fits: `revault-test-patterns` or `revault-security-check`.
3. Check, do not remember: Context7 before using or changing a library's API; the web, at the primary source, for facts the code cannot show (versions, file formats, OS behaviour, licences). The link goes in the pull request. A change that needs neither needs no lookup.
4. `revault-reviewer`, which never sees the author's reasoning, reads every pull request before it is merged. At most two rounds.
5. Everything reaches `main` through a pull request with the required checks green, administrators included. The owner merges.
6. Ideas become small issues first (`revault-spec`); approved ones are worked in turns (`revault-issue-batch`).

## Stack

- Tauri 2.13 desktop app. Rust MSRV 1.94 (`rust-version` in `src-tauri/Cargo.toml`).
- Frontend: Svelte 5 runes, TypeScript, SvelteKit 3 SPA/static adapter, Vite 8. Kit config lives in the `sveltekit()` plugin call in `vite.config.js` (there is no `svelte.config.js`).
- Backend: Rust. Business logic belongs in Rust, not TypeScript.
- Package manager: `pnpm` only.
- Font: the system's own on macOS, the bundled Inter (`@fontsource-variable/inter`, with its optical sizes) elsewhere (`--font`).
- Icons: the new design has none: words only, plus the logo shield once in the menu. The pages not yet redesigned still use the app's own SVGs. The duotone set is `src/lib/ui/icons/`: a complete primary stroke plus a non-essential `--icon-duo` fill layer. The `@lucide/svelte` icons still in the code are being replaced: add no new ones. If a change needs a new pictogram, stop and ask the owner.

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
pnpm format        # Prettier, writes
pnpm format:check  # Prettier, CI gate
pnpm e2e           # builds the debug app with the `e2e` feature, drives it via WebDriver; needs pdfium fetched, ffmpeg + qpdf on PATH (exiftool optional), REVAULT_TEST_MEDIA=<corpus dir> optional (adds the corpus specs), REVAULT_GIFSKI_PATH=<gifski 1.34.0 binary> for the GIF spec (skipped without it)
./scripts/make-test-corpus.sh [--big]   # macOS: builds test-corpus/ (gitignored), a customer-like disk: every image/video/audio/PDF/Word type, duplicates, privacy tags, managed-library and corrupt-file traps; manifest.json holds the expectations. Then REVAULT_TEST_MEDIA=$PWD/test-corpus pnpm e2e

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

- `src-tauri/core/` (crate `revault-core`): pure Rust business logic. It has no Tauri dependency, so a `tauri::` import there does not compile (`ARCHITECTURE.md`, Key decisions).
- `src-tauri/src/commands/` (app crate `revault`): thin Tauri IPC wrappers only. Validate/receive args, call `revault_core`, return results.
- Frontend stores/components handle UI state and orchestration only.
- File path validation must go through `revault_core::paths` before filesystem operations.
- Output paths must avoid clobbering existing files.
- Error types: every Tauri command returns `Result<T, revault_core::Error>`, on the wire `{"kind":"cancelled"}` or `{"kind":"failed","message":"..."}`, read in the frontend only via `isCancelled(e)` / `errorMessage(e)` from `src/lib/ipc/`. In core, encode/decode returns `Box<dyn Error>` and the cancellable jobs (video compress, audio extract, GIF export, PDF to images, OCR and its model download) return `revault_core::Error`, with `Error::Cancelled` for a cancel (never a message string); a cancelled photo batch (Optimize, Convert, Resize) answers `Ok` with the photos it finished; match the family you extend. Full rules and the why: `ARCHITECTURE.md` (Errors, Key decisions).

## Current Modules

Rust core modules (`src-tauri/core/src/`, crate `revault-core`):

- `image::compress`: JPEG/PNG/WebP/AVIF image optimization and output path resolution. `detect_format` picks the kept format for Optimize, Resize and the MCP dry runs, by the file's content before its extension: HEIC, and a TIFF or JXL whose header declares alpha (in Optimize only up to WebP's 16383 px a side), become WebP; BMP and the rest become JPEG.
- `image::codec`: shared decode/encode helpers (JPEG, WebP, AVIF) used by the `image` and `pdf` modules, and colour profiles: Optimize, Convert and Resize copy the source's RGB ICC profile into JPEG/PNG/WebP output (`embed_icc`, img-parts) and convert to sRGB for AVIF (`into_srgb`, moxcms; ravif writes no profile); CMYK JPEGs decode through their profile (`decode_cmyk_jpeg`). Thumbnails decode JPEGs at the smallest DCT scale that covers them (`decode_jpeg_scaled`, full decode as fallback); Similar dedupe keeps the full decode, because the scaled pHash regroups look-alikes near the threshold.
- `image::heic`: native HEIC and AVIF decode (the `image` crate only encodes AVIF): ImageIO on macOS, drawn into 8-bit sRGB so 10-bit and wide-gamut files come out right; WIC on Windows (needs Microsoft's HEVC / AV1 extensions); none on Linux. Transparency comes back as straight-alpha RGBA, an opaque picture as plain RGB; on Windows only if Microsoft's extension hands the alpha over (not checked there).
- `image::io`: format detection, decoding, thumbnails, dimensions (JXL is decode-only, used for thumbnails — no JXL encoding).
- `image::resize`: image resize engine.
- `dedupe`: SHA256 exact duplicate detection (only files that share a size are read) and similar mode: a pHash within 24 only makes two photos candidates, then `same_picture` lines them up and compares detail and colour tile by tile, `same_print` compares what is on an even background digit by digit (2048 px), and every file of a group must match the one it keeps. Files are hashed in parallel (`image::budget::par_map`); byte-identical copies are decoded once, and candidates once more to compare them (twice if more than 8 look alike). Each group's files come keeper first (`keeper_first`); the frontend only reads `files[0]`.
- `gif`: GIF export via the gifski sidecar.
- `video::{compress, trim, audio}`: FFmpeg sidecar video compression, trim, audio extract, privacy modes, preview/size estimation; `video::avchd` runs every stream copy and rewrites the MDPM messages AVCHD cameras put inside the H.264 stream (location, date, camera), by an allow-list of tags per privacy mode; it follows the packets of MPEG-TS and .mpg, and refuses H.264 in containers it cannot follow (.wmv). It also reads the recording date from the first of them (`recording_date`), which compress writes to the MP4 when the container has none, except in `full`.
- `ocr`: PP-OCRv6 small text detection (DB post-processing in `ocr::db`) and recognition (CTC) on tract; `image_to_text`.
- `pdf::{optimize, merge_split, from_images, from_docx, organize, sign, protect, render, searchable}`: PDF metadata stripping and stream compression, merge/split (plus the shared page-tree `inherited` helper), images to PDF, Word (.docx) to PDF, page organize (rotate/reorder/delete), visual signature stamping, password protect/unlock (AES-256), page rendering, thumbnails and previews (pdfium), OCR text layer (`searchable`). Open a PDF with `pdf::load`, never `lopdf::Document::load`: lopdf answers `Ok` for a locked or damaged file without the objects it could not read, and saving that destroys the document; `load` refuses both.
- `tools::{ffmpeg, gifski, ocr_models}`: on-demand sidecar and OCR model downloads with pinned versions and SHA-256.
- `cancel`: shared cancellation flag for long jobs.
- `paths`: shared input path validation and output naming (`output_path`: `{stem}{suffix}.{ext}`, never clobbering; `write_new`: `create_new` write; `temporary_output_path` + `install_temp_output`: write beside the output, then take its name only if it is still free).
- `privacy`: EXIF/GPS/metadata reading and stripping.
- `scanner`: folder image scanning.

MCP server (`src-tauri/mcp/`, crate `revault-mcp`): `revault mcp --allow <dir>…`, stdio only, dispatched in `src/main.rs` before Tauri starts. Thin adapter over `revault_core` on rmcp, like the commands. See the MCP section below and `MCP.md`.

Tauri command modules mirror the app features: `compress`, `convert`, `dedupe`, `delete`, `gif`, `ocr`, `pdf`, `privacy`, `resize`, `scanner`, `thumbnail`, `video`.

## Frontend Structure

- `src/routes/+layout.svelte`: shell with sidebar/topbar/content.
- `src/routes/+page.svelte`: manual page switch based on `activePage`.
- `src/lib/ipc/`: the only code that imports `@tauri-apps/*`. `ipc/boundary.test.ts` fails the test run if any other non-test source file does.
- `src/lib/features/<feature>/`: page, panels, store and tests of one feature (`dashboard`, `optimize`, `duplicates`, `privacy`, `video`, `pdf`, `settings`, `updates`).
- `src/lib/ui/`: reusable components. A screen of the new design is a `ToolLayout` with a `SegmentedControl tools`, a `FileList` of `FileRow` (or a `DropZone`), one `Card` per setting (`ChoiceGroup`, `ValueButton`, `Field`, `Slider`, `ToggleSwitch`) and one `ActionPanel` (with a `Meter`); `Notice` and `Dialog` for the rest. `ToolShell`, `Deck`, `RunSummary` and `ProgressRing` serve the pages not yet redesigned.
- A redesigned page adds its id to `redesigned` in `src/lib/shared/nav.ts`: the shell then drops the TopBar, gives it the whole height and keeps its name as a hidden `h1`, so its own headings start at `h2`.
- `src/lib/shell/`: app chrome (Sidebar, TopBar). The window's bar and buttons are the system's; on macOS its three buttons lie over the menu (`titleBarStyle: Overlay`), and only there the page has drag regions.
- `src/lib/shared/`: i18n, locale, navigation, history, savings, utils, types. `ui/`, `shell/` and `shared/` do not import from `features/`.
- Import from `src/lib` with the `#lib` subpath alias (`package.json` `imports`) and the real file extension, e.g. `#lib/shared/nav.ts`, `#lib/shared/i18n/index.ts`. SvelteKit 3 no longer provides `$lib`.
- Routing is manual via `src/lib/shared/nav.ts`, not SvelteKit file routes.
- Formatting is Prettier (`pnpm format`); CI fails on `pnpm format:check`.
- Use Svelte 5 runes in components. Avoid legacy reactive patterns in new code.
- Use component-scoped CSS and tokens from `src/app.css`; no Tailwind.

Current sidebar pages:

- Home (page id `dashboard`)
- Optimize
- Duplicates
- Privacy
- Video
- PDF
- Settings

## Feature Status

- Image compression: mature. JPEG via mozjpeg (SIMD on every platform: nasm on x86_64), PNG via oxipng (libdeflate level 12; Zopfli only for the Smallest preset), WebP, AVIF (ravif speed 6 for every preset), screenshots warnings, output-folder support.
- Convert/resize: implemented, with default output folder fallback and anti-upscale UX for resize. Optimize, Convert, and Resize share one `qualityPreset` store (compress-owned); resize maps the preset per-format in Rust (`resolve_encode_params`, values pinned to `image/compress.rs`).
- Duplicate analysis: exact SHA mode plus Similar mode for near duplicates (recompressed, resized, slightly cropped or brightened, converted); burst frames, retouched versions and different documents stay apart. The file a group keeps is chosen in Rust: most pixels; among files within 2% of that, one at least 1.5x sharper (Laplacian variance at 1024 px); else most bytes, oldest, shortest path. Byte-identical files are never decoded for it. No "why kept" badge yet.
- Privacy: image metadata scan/strip UI, selective GPS/device/date/author stripping.
- Video: FFmpeg sidecar, presets, cancellation, size prediction, privacy modes `off | smart | gps_only | full` (applied to compress, trim and audio extract — trim stays a lossless stream-copy; all three share the container-level tag args of `privacy_tag_args`: `off` maps every tag, `gps_only` keeps only the container tags in `GPS_ONLY_KEEPS` and the stream tags in `GPS_ONLY_STREAM_KEEPS`, so an unknown location key is lost rather than leaked; both write Apple's and Android's camera tags with `-movflags +use_metadata_tags`, never `smart`/`full`; a stream copy in any mode but `off` also goes through `video::avchd`), trim to start/end range. Accepts camera containers (.mts/.m2ts, .mpg/.mpeg, .wmv, .dv besides mp4/mov/avi/mkv/webm/m4v/3gp); compress always writes MP4, deinterlaces field-coded sources (AVCHD 1080i) and tone-maps HDR (HLG/PQ) to SDR BT.709 for the 8-bit H.264 presets (swscale on FFmpeg 8, zscale on the 6.0.1 Linux sidecar) while High Quality's 10-bit HEVC keeps it HDR. A job fails only on a non-zero ffmpeg exit or an output without the expected stream (`run_ffmpeg`/`check_output`); Error lines in ffmpeg's log are just the failure detail.
- GIF export: implemented via gifski sidecar from the Video flow.
- PDF Tools: metadata stripping, stream compression with embedded image re-encoding, merge/split (combine PDFs, extract page ranges), images to PDF, Word (.docx) to PDF (in-process `jubarte-render`, zip-bomb and size checks in `pdf::from_docx`), PDF to images, Organize (rotate/reorder/delete pages, `_organized`), Sign (drawn or imported visual signature, not a PKI signature, `_signed`), and Password (add AES-256 / remove a known password, `_protected` / `_unlocked`). The section opens on a cover with the names of the ten jobs (`PdfCover`, the job on screen is `pdfMode` in `modes.ts`); each job is a `PdfTool` (way back, empty screen, green panel, announcements) around its own files and settings. The words for engine failures are in `modes.ts` (`KNOWN`), matched to the Rust messages by a test.
- Home (`features/dashboard/DashboardPage.svelte`): a grid that fits the window (two columns that scroll under 1080 px wide or 700 px high). With something recovered: the total over twelve months that add up (`MonthSteps`), before and after, by type; without it, a first day of sentences and the folder scan. The repeated photos and "Your privacy" cards change on their own. A figure the app cannot stand behind any more (`$history.duplicates.old`) is always dated. `FolderScan.svelte` has no card of its own, so Optimize can use it too. The latest jobs (`LatestJobs.svelte`) go in the menu, only on Home, from `src/routes/+layout.svelte`.
- Dropping on Home (`features/dashboard/drop.ts`): photos to Compress, videos to Video, PDFs to PDF's Compress list, the rest named and left alone; nothing starts by itself. `dropNews` (`shared/nav.ts`) holds what still waits in another page: the menu's counts and `DropNote.svelte` read it.
- Settings: theme (light/dark/system), language selector, default output folder, global processing defaults (image preset, video preset, video privacy — `null` = remember last use; non-null values seed the tool stores at init AND propagate to them live, wired via `persistedWithGlobalDefault` in `utils.ts`; persisted values are guarded by try/catch + allowlist validators), a static statement (no account, no tracking, open source; it must not deny the network use of update checks and tool downloads), and the app version injected from `package.json` via `__APP_VERSION__` (Vite `define`) with the update check.
- Localization: UI shipped in English, Spanish, French, German, and Brazilian Portuguese (`src/lib/shared/i18n/locales/`). Add a locale by creating `<xx>.ts` (annotate `: Dictionary` for compile-time key parity) and wiring it in `shared/i18n/index.ts` + `shared/locale.svelte.ts`; `locale.test.ts` enforces key parity across every registered locale. zh-Hans (and then ja) deferred pending a CJK font fallback — Inter has no CJK coverage.
- OCR: PDF page job "Recognize text": scanned PDF → `_searchable.pdf` (invisible Occulta text layer, `pdf::searchable`) and image → copyable text / `.txt`. Text detection runs multithreaded on the rayon pool (tract `multithread-mm`). Models download on first use (`tools::ocr_models`); tests that need them are `#[ignore]` (`REVAULT_OCR_MODELS`, filled by `cargo run -p revault-core --example fetch_ocr_models -- <dir>`), run in CI on ubuntu.
- Removed/deferred scope: organize/rename, collage, watermark, cloud.

## Design Tokens

Source of truth is `src/app.css`: glass cards over a wall of light, with one green panel per screen, in both themes. The tokens under "only what the pages not yet redesigned still use" go with those pages.

- Surfaces are the global classes `.glass` (a card), `.glass.still` (no blur: any card with a list or that scrolls), `.glass.lit` (the green panel: it changes the tokens for whatever is inside) and `.well` (a hollow where you choose, write or drop). Floating layers use the opaque `--bg-solid`.
- `--lift` is the chosen option and the plain button; `--gem` is what is on; `--surface-2` a quiet block.
- The main button is `--primary-bg` with `--text-on-accent`, via `ui/Button.svelte`. Text in the accent colour, and the focus ring, use `--accent-text`.
- Page: `--shell-bg` (the wall); `--mist` is the same wall as it looks through the glass, for `.still` and for the pages with text straight on it.
- Never a `backdrop-filter` on a scrolling list (WebKitGTK cost), and write its value out instead of using a variable (some WebKit versions drop it).
- `@media (prefers-reduced-transparency: reduce)` swaps glass for solid cards, a flat page and no blur.
- Errors have words and a line around them, not a colour.
- Contrast: `src/contrast.test.ts` checks every text token on every surface over every stop of `--mist`, in both themes.
- Type sizes: `--text-xs` (13 px) to `--text-figure` (50 px); body is 15 px.
- Illustrations and the logo shield: `ui/Art.svelte` (every spot illustration) and `ui/Seal.svelte`, painted by the `--art-*` tokens.
- App icon: `src-tauri/icons/*` (including the macOS 26 `AppIcon.icon` in `bundle.icon`), `static/favicon.png` and the README banner are generated from the SVG masters in `design/icon-2026-12/` (README there); regenerate them, don't edit the PNGs. `Seal.svelte` draws the same shield paths.
- Radius tokens: `--radius-sm`, `--radius-md`, `--radius-lg`, `--radius-xl`.
- Animation tokens: `--duration-fast`, `--duration-normal`, `--ease-out`.

## MCP Server

- Same executable as the app: `main.rs` routes `revault mcp …` to `revault_mcp::main` before `revault_lib::run()`, so no window opens and single-instance never sees those args. Logs go to stderr only; stdout is the protocol.
- rmcp is pinned to the minor (`~3.16`) with default features off: no HTTP transport (the server cannot listen) and no chrono. Bump by hand and re-check the spec.
- Every path goes through `Jail` (`revault_core::paths::confine`, canonicalized against the `--allow` roots from `paths::allowed_root`, library guard included) before core sees it, inputs and `output_dir` alike. Never pass a raw tool argument to core.
- v1 tools create new files only (`destructiveHint: false`) or read. Nothing deletes, moves, overwrites, downloads or asks for a password. Destructive work and PDF passwords go to the app through `review_in_revault` (`--action` handoff, `open::from_paths`; `--action password <file.pdf>` opens PDF > Password). Adding a destructive tool is a product decision, not a refactor.
- Layout: `lib.rs` (args, `main`), `server.rs` (state, `job`, the `ServerHandler`), `jail.rs`, `sanitize.rs`, `prompts.rs`, and `tools/<family>.rs`, each a `#[tool_router(router = <family>_router)]` block summed in `tools::router()`.
- Every result leaves through `ServerHandler::call_tool` in `server.rs`, which runs `sanitize::clean` over every string (hidden characters become a visible `\u{…}`, strings cut at 1024 chars); `Jail::path` reverses the escape on the way in. Don't build a result that skips it.
- CI step "MCP server has no network code" fails on an HTTP/TLS crate in `cargo tree -p revault-mcp` (core pruned) or a `download…(`/socket call in `mcp/src`; the next step runs the official MCP Inspector (`--cli`) against `examples/serve.rs`.
- Options: `--read-only` (`ReVault::read_only` drops every route not annotated `read_only_hint`), `--log <file>` (`ReVault::log_to`, one JSONL line per call written from `call_tool`; `written` collects every `output`/`outputs` field, skipped on `dry_run`). Every writing tool takes `dry_run`: `plan.rs` builds the names as the core does, over its `paths::first_available_path`, and each family has a test comparing a dry run to the real run; keep them when adding a writer. Limits: 1000 files and 20 GiB per call (`jail.rs`), one job plus 8 waiting (`MAX_WAITING`).
- Engines: `engines.rs` checks FFmpeg, gifski and the OCR models where the app installs them (`dirs::data_dir()/com.revault.desktop`); a missing one is a tool error sending the person to the app. pdfium is found in the bundle the way tauri-utils' `resource_dir` does (mirrored; debug builds honour `REVAULT_PDFIUM_PATH`). Never call a `tools::*::download` from the MCP (CI greps for it).
- Protocol surface: resources `revault://capabilities` (live JSON) and `revault://guide` (`mcp/SKILL.md`, also an Agent Skill) in `resources.rs`; written files come back as `resource_link` (max 20); server info carries title, description, website and the 64 px logo as a data: URI. Distribution: `mcp/mcpb/manifest.json` (MCPB 0.3, starts the installed app; `--allow a b` is accepted for its folder list) and `mcp/server.json` (registry entry `io.github.revaultapp/revault`); a unit test keeps the manifest's tool list equal to the server's. The release job `mcpb` packs `revault.mcpb` onto the draft release and saves the filled `server.json` as an artifact; publishing to the registry is manual (MCP.md, Publishing).
- Tool outputs are MCP-side structs (`FileResult`, `BatchOutput`, ...), not core types: core stays free of schemars. One file job at a time (`ReVault::job`, a semaphore); a request's cancellation sets the `AtomicBool` the core's cancellable jobs poll.
- Every tool and parameter needs a doc comment (it is the description models read); `every_tool_and_parameter_is_described` enforces it. Tool names are verb_object snake_case.
- Windows: the release exe is a GUI-subsystem program; stdio still works because hosts pass pipe handles. `tests/mcp_stdio.rs` proves it on windows-latest. Don't add `AttachConsole` or a console side binary unless that test or a real host says otherwise.
- Claims in docs: "any MCP-compatible assistant", never "any LLM"; "processed locally, what the assistant reads goes to its provider if it is a cloud model", never "nothing leaves your device".

## Testing Baseline

Test counts are not kept here: run the suites to get them.

- Rust (`cd src-tauri && cargo test`):
  - `revault-core`: unit tests beside the code, plus `core/tests/` on real-export fixtures (`core/tests/fixtures/README.md`).
  - `revault-mcp`: unit tests beside the code, plus `mcp/tests/`: an rmcp client over an in-memory pipe (`client.rs`), media tools over the protocol (`media.rs`) and randomized `paths::confine` (`confine.rs`; `REVAULT_CONFINE_SEED` replays a failure).
  - `revault` (app crate): `tests/mcp_stdio.rs` starts the built binary with `mcp` over pipes; on Windows it flips a copy to the GUI subsystem, as the release exe is.
- Rust tests that can pass without checking anything:
  - The video tests that run real ffmpeg (`video::{compress, trim, audio}`, the dry-run test in `mcp/tests/media.rs`) return early without ffmpeg/ffprobe, as in the CI job `platform-test` (macOS, Windows). The `quality` job (ubuntu) runs them with FFmpeg 6.0.1. Run them locally with both installed.
  - Off macOS, the fixture tests skip decoding HEIC and AVIF files. The symlink tests in `paths` are Unix-only.
- `#[ignore]` tests (from `src-tauri/`):
  - pdfium and OCR: set `REVAULT_PDFIUM_PATH` and `REVAULT_OCR_MODELS` (on Linux also `REVAULT_FFMPEG_ARCHIVE`, the pinned FFmpeg archive), then `cargo test -p revault-core --lib --test pdf_fixtures -- --ignored`. CI runs them on ubuntu.
  - GPS strips on every corpus photo with a location, not run in CI: `REVAULT_TEST_MEDIA=<corpus> cargo test -p revault-core --test image_fixtures -- --ignored corpus`.
- Frontend (`pnpm test`): Vitest, `*.test.ts` beside the source.
- End to end (`e2e/specs/`, WebdriverIO against the real debug app):
  - Runs only in CI, never locally: it drives the real app, and the owner must never see a test run on his screen. The `pnpm e2e` lines under Commands describe what those jobs need.
  - The e2e window is hidden (`tauri.e2e.conf.json`), so waits on visibility time out: use `waitForEnabled`, not `waitForClickable`/`waitForDisplayed`.
  - CI jobs `e2e` (ubuntu) and `e2e-platform` (macOS, Windows) run every spec without the corpus.
  - The corpus specs (`corpus*.e2e.ts`, sharing `e2e/corpus.ts`) and one OCR test skip without `REVAULT_TEST_MEDIA`. CI job `Corpus e2e` (`.github/workflows/corpus-e2e.yml`, macOS, about an hour) builds the corpus and runs them: nightly on main, by hand (`gh workflow run corpus-e2e.yml --ref <branch>`), and on pull requests touching the corpus script, `e2e/` or the workflow.
  - An `it.skip` there pins a known app bug, written up in a `BUG (...)` comment above it; un-skip it in the pull request that fixes the bug.

## Git Notes

- Default branch: `main`.
- Commit style: conventional commits, for example `fix(security): ...`, `feat(video): ...`, `docs: ...`.
- Do not commit stale research docs as active product truth. If a research/spec doc is useful but old, clearly label it historical before committing.
- `AGENTS.md` is the maintained agent guide. Do not recreate a duplicate `CLAUDE.md` in this repo.

## Useful Docs

- `README.md`: public overview.
- `ARCHITECTURE.md`: layout, boundaries, error contract and key decisions.
- `.github/CONTRIBUTING.md`: contribution guidelines.
