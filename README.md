<div align="center">

<img src=".github/assets/banner.png" alt="ReVault — optimize your photos and videos, 100% offline" width="820" />

![CI](https://img.shields.io/github/actions/workflow/status/revaultapp/revault/ci.yml?branch=main&style=flat)
![License](https://img.shields.io/github/license/revaultapp/revault?style=flat)
![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue?style=flat)

[Discussions](https://github.com/revaultapp/revault/discussions) · [Issues](https://github.com/revaultapp/revault/issues) · [Security](.github/SECURITY.md)

</div>

ReVault is an offline-first desktop app that compresses, converts, and cleans up your photos and videos — fast, private, and entirely on your machine.

## Privacy & Offline

- 100% local processing — images and video never leave your machine
- No account, no server, no cloud
- No telemetry, no tracking
- Open source and auditable — all processing logic lives in the `revault-core` crate at `src-tauri/core/`

## Features

- **Compress** — JPEG (mozjpeg), PNG (oxipng), WebP, AVIF, with quality control
- **Convert** — HEIC (native decode), PNG, JPEG, WebP, with batch processing
- **Resize** — batch image resize with anti-upscaling safeguards
- **Duplicates** — find exact duplicates (SHA256) or perceptually similar images (pHash)
- **Privacy** — strip EXIF, GPS, camera info, and metadata from images
- **Video** — compress with CRF presets, privacy modes, MOV→MP4 remux, lossless trim
- **Audio Extraction** — pull the audio track out of a video
- **GIF Export** — create animated GIFs from video clips via gifski
- **PDF Tools** — strip metadata, compress streams, merge/split, Images → PDF, and PDF → Images
- **In-app updates** — signed updates, checked against the GitHub release feed

## Installing

An unsigned build is normal for a small open-source project, not a red flag — the warnings below appear because the app isn't code-signed yet, not because it's unsafe. The source is fully auditable in this repo.

Requires **macOS 13.1 (Ventura) or later** on Mac.

Download the latest release for your platform and bypass the warning as follows:

- **macOS:** On first launch, macOS will block the app (Gatekeeper). Go to **System Settings → Privacy & Security** and click the **Open Anyway** button next to ReVault. Alternatively, remove the quarantine flag in Terminal:
  ```bash
  xattr -dr com.apple.quarantine /Applications/ReVault.app
  ```

- **Windows:** When SmartScreen appears, click **More info** → **Run anyway**.

Signed and notarized builds are planned for a future release.

Release builds also publish Tauri's signed updater artifacts and `latest.json` for
the in-app update flow. The updater validates those artifacts with ReVault's
embedded public updater key; it does not replace platform code signing.

## Tech Stack

- **Backend:** Rust
- **Frontend:** Svelte 5 + TypeScript
- **Framework:** [Tauri v2](https://v2.tauri.app/)
- **Build:** Vite

## Development

### Prerequisites

- [Rust](https://rustup.rs/) (latest stable; `rust-toolchain.toml` selects it)
- [Node.js](https://nodejs.org/) (v22.19+)
- [pnpm](https://pnpm.io/) 11 (pinned in `package.json`; a newer pnpm switches to it automatically)
- [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

### Setup

```bash
pnpm install
pnpm tauri dev
```

### Run Rust tests

```bash
cd src-tauri
cargo test
```

## Contributing

See [CONTRIBUTING.md](.github/CONTRIBUTING.md) and [ARCHITECTURE.md](ARCHITECTURE.md).

## Security

Please report vulnerabilities privately rather than opening a public issue — see [SECURITY.md](.github/SECURITY.md).

## License

[MIT](LICENSE)
