# 0004. pdfium behind a single-thread actor

- Status: Accepted
- Date: 2026-07-18 (version cap added 2026-12-16)

## Context

PDF to images rasterizes pages with pdfium (bundled dynamic library, fetched
by `scripts/fetch-pdfium.sh` and shipped as a Tauri resource) through the
`pdfium-render` crate. pdfium itself is not thread-safe. `pdfium-render`'s
`thread_safe` feature adds a blanket `Send + Sync` impl that is unsound
(upstream issue #262): it segfaults under concurrent access.

## Decision

- Depend on `pdfium-render` with `default-features = false`, which drops
  `thread_safe`.
- All pdfium access goes through one dedicated render thread (an actor in
  `pdf_render.rs`). The `Pdfium` instance is created on that thread and never
  leaves it; callers send requests over a channel and get replies back.
- Pin `pdfium-render` to `>=0.9.3, <0.9.7`: 0.9.7 segfaults in the
  real-render test against the pinned pdfium binary (chromium/7947).

## Consequences

- The unsound path is unreachable by construction, not by convention.
- PDF rendering is serialized. Acceptable: PDF to images is one user-driven
  job at a time.
- Upgrading `pdfium-render` past the cap requires the ignored real-render
  test to pass (`cargo test --lib -- --ignored` with `REVAULT_PDFIUM_PATH`,
  run in CI on Ubuntu).
