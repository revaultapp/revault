<div align="center">

<img src=".github/assets/banner.png" alt="ReVault: optimize your photos and videos, 100% offline" width="820" />

**Find duplicate photos and strip private metadata, then compress images, video and PDFs. All on your own machine.**

[![CI](https://img.shields.io/github/actions/workflow/status/revaultapp/revault/ci.yml?branch=main&label=CI)](https://github.com/revaultapp/revault/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/github/license/revaultapp/revault)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-informational)

[Download](#download) · [Features](#features) · [Build from source](#build-from-source) · [Contributing](.github/CONTRIBUTING.md)

</div>

<!--
Screenshots to capture (none exist yet; the README is written to read well without them).
Save as PNG in .github/assets/screenshots/, captured at the default 1250x820 window on a
Retina display (2500x1640), sample files only (no real GPS, names or faces):
  1. duplicates-dark.png   Duplicates, Similar mode, results with 2-3 groups and a ~% match badge
  2. privacy-dark.png      Privacy, a photo selected with its GPS/device/date metadata visible
  3. dashboard-dark.png    Dashboard with savings chart and recent activity filled in
  4. optimize-dark.png     Optimize, a finished batch with the before/after slider
  5. video-dark.png        Video, a clip loaded with preset, size estimate and trim range
  6. pdf-dark.png          PDF tools, merge/split with a few files
  7. settings-light.png    Settings in light theme (language, defaults, zero-telemetry note)
  8. duplicates-light.png  Same as 1 in light theme
Then put 1 (or a 1+2 side by side) under the "why" paragraph and the rest in a Screenshots
section after Features.
-->

ReVault is an open-source desktop app for cleaning up a photo library and the files you share. It finds exact and near-duplicate images, removes location, camera and date metadata before you send a file to anyone, and shrinks images, videos and PDFs. Your files are processed locally and never uploaded: there is no account, no server and no telemetry.

Most compressors stop at making files smaller. ReVault also finds the copies you don't need and lets you choose which private metadata leaves with a file, offline, in one app for macOS, Windows and Linux.

## Features

### Privacy

- See the GPS location, device, capture date and author stored in a photo before you share it.
- Remove only what you choose: GPS, device, date, author, or all four.
- Every strip also drops XMP, IPTC, JPEG comments and PNG text, which repeat the same data as free text. The orientation is kept, so rotated photos stay upright without re-encoding.
- If a file's Exif cannot be edited tag by tag, ReVault removes all of its metadata instead and writes back only the orientation.
- Embedded motion photos and HDR gain maps are removed too, since they carry their own Exif and GPS.
- Works on JPEG, PNG, WebP and HEIC. The cleaned file is saved as a copy; the original is not touched.
- Videos: choose a privacy mode (off, smart, GPS only, full) for compressed and trimmed output.

### Duplicates

- **Exact** mode matches byte-identical files by SHA-256.
- **Similar** mode uses perceptual hashing to catch resized, recompressed or converted copies, with a match percentage.
- Scan several folders at once, see how much space each group wastes, and move the copies you pick to the system trash.

### Images

- Compress JPEG (mozjpeg), PNG (oxipng), WebP and AVIF with quality presets.
- Convert between JPEG, PNG, WebP and AVIF. Reads HEIC/HEIF (on macOS, and on Windows with Microsoft's HEVC Video Extensions), JPEG XL, TIFF and BMP.
- Batch resize that warns before upscaling.
- Results are written as new files next to the originals or in a folder you choose; existing files are never overwritten.

### Video

- Compress with three presets and a size estimate before you start. MOV can be remuxed to MP4.
- Trim to a start and end point without re-encoding.
- Extract the audio track to M4A or MP3.
- Export a clip as an animated GIF (gifski).

### PDF

- Optimize: strip metadata and recompress streams and embedded images.
- Merge PDFs or split out page ranges.
- Combine images into a PDF (fit, A4 or Letter).
- Render pages to JPG or PNG at 150 or 300 DPI.

### App

- Dashboard with space saved over time, savings by file type and recent activity.
- English, Spanish, French, German and Brazilian Portuguese.
- Light, dark or system theme, a default output folder and default presets.
- Signed in-app updates that never interrupt a running job.

## Download

> [!NOTE]
> No release has been published yet. Until the first one, [build from source](#build-from-source).

Installers will be attached to each release on the [Releases page](https://github.com/revaultapp/revault/releases):

| Platform | Files | Requirement |
| --- | --- | --- |
| macOS | `.dmg` for Apple Silicon and Intel | macOS 13.1 (Ventura) or later |
| Windows | `.msi` or `-setup.exe` | 64-bit Windows 10 or 11 |
| Linux | `.AppImage`, `.deb` or `.rpm` | x86_64 |

Early builds are not code-signed yet, so the operating system warns on first launch:

- **macOS:** Gatekeeper blocks the first launch. Open **System Settings → Privacy & Security** and click **Open Anyway** next to ReVault, or run:
  ```bash
  xattr -dr com.apple.quarantine /Applications/ReVault.app
  ```
- **Windows:** when SmartScreen appears, click **More info → Run anyway**.

In-app updates are signed separately: the app checks each update against the public key built into it, whether or not the installer was code-signed.

## Privacy and network use

- Images, videos and PDFs are processed on your machine and never uploaded.
- No account, no analytics, no crash reporting, no usage pings. Settings shows this as a fixed statement, not a toggle.
- ReVault makes only two kinds of network request:
  - **Update check:** it fetches `latest.json` from this repository's GitHub releases.
  - **ffmpeg and gifski:** they are not bundled. The first time a video or GIF feature needs one, you start a one-time download from the Video page. Each archive URL is fixed and its SHA-256 is pinned in the source; a mismatch installs nothing.
- Neither request sends file contents, file names or usage data.

The reasoning behind these rules is in [ARCHITECTURE.md](ARCHITECTURE.md#offline-only-zero-telemetry).

## Build from source

### Prerequisites

- [Rust](https://rustup.rs/) stable, 1.94 or newer (`rust-toolchain.toml` selects stable)
- [Node.js](https://nodejs.org/) 22.19 or newer
- [pnpm](https://pnpm.io/) 11 (pinned in `package.json`)
- The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. On Debian or Ubuntu, CI installs:
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libxdo-dev libssl-dev nasm
  ```

### Run

```bash
git clone https://github.com/revaultapp/revault.git
cd revault
pnpm install
./scripts/fetch-pdfium.sh   # once per clone: downloads the pinned pdfium library (bash; use Git Bash on Windows)
pnpm tauri dev
```

### Test

```bash
pnpm format:check && pnpm check && pnpm test

cd src-tauri
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

## Architecture

A Tauri v2 app. All processing is Rust, in the `revault-core` crate (`src-tauri/core/`), which has no Tauri dependency. The Svelte 5 + TypeScript frontend only shows state and starts jobs. [ARCHITECTURE.md](ARCHITECTURE.md) covers the layout and the decisions behind it.

## Contributing

Bug reports, fixes and translations are welcome. Read [CONTRIBUTING.md](.github/CONTRIBUTING.md) before opening a pull request. Report security issues privately, as described in [SECURITY.md](.github/SECURITY.md).

## License

ReVault is released under the [MIT License](LICENSE). Bundled and downloaded third-party components (pdfium, ffmpeg, gifski and others) keep their own licenses, listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
