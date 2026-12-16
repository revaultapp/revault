# 0006. ffmpeg and gifski are downloaded on demand with pinned SHA-256

- Status: Accepted
- Date: 2026-04-11 (SHA-256 pinning added 2026-06-28 for gifski, 2026-07-03 for ffmpeg)

## Context

Video features need ffmpeg (GPL static builds, because presets use libx264
and libx265) and GIF export needs gifski (AGPL-3.0). Bundling both would
grow every installer by tens of MB for users who may never touch video, and
would mix GPL/AGPL binaries into the MIT installer.

Downloading executables at runtime is a supply-chain risk: a moved or
tampered archive becomes code execution.

## Decision

- Neither binary is bundled. The user starts the download from the Video
  page the first time a feature needs it; the binary goes into the app data
  directory.
- Every archive URL is a fixed, versioned URL with a SHA-256 hash pinned in
  the source. The download is verified before extraction; a mismatch aborts
  and nothing is installed.
- Sources: ffmpeg from versioned third-party releases (Windows, Linux, Intel
  macOS) or our own GitHub release (Apple Silicon); gifski built from source
  by our `gifski-release.yml` workflow and published on our GitHub releases.
- Developer path overrides (`REVAULT_GIFSKI_PATH`, `REVAULT_PDFIUM_PATH`)
  only exist in debug builds.

## Consequences

- Smaller installer; licenses of the sidecars stay separate from the app.
- Video and GIF need one network download the first time. Everything after
  that is offline (see ADR 0007).
- Updating a sidecar means updating its URL and hash together, in code.
- pdfium is different: it is a library loaded in-process, so it is bundled
  (ADR 0004).
