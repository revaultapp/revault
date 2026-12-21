<div align="center">
  <!-- Theme-aware hero: replace the two sources with .github/assets/banner-dark.png and .github/assets/banner-light.png once they exist. -->
  <picture>
    <source srcset=".github/assets/banner.png" media="(prefers-color-scheme: dark)" />
    <source srcset=".github/assets/banner.png" media="(prefers-color-scheme: light)" />
    <img src=".github/assets/banner.png" alt="ReVault: optimize your photos and videos, never uploaded" width="820" />
  </picture>

  [![CI](https://img.shields.io/github/actions/workflow/status/revaultapp/revault/ci.yml?branch=main&label=CI&style=flat&colorA=000000&colorB=000000)](https://github.com/revaultapp/revault/actions/workflows/ci.yml)
  [![License: MIT](https://img.shields.io/github/license/revaultapp/revault?style=flat&colorA=000000&colorB=000000)](LICENSE)
  [![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-000000?style=flat&colorA=000000&colorB=000000)](#download)

  <p>
    <a href="https://github.com/revaultapp/revault/releases">Download</a> · <a href="ARCHITECTURE.md">Architecture</a> · <a href=".github/CONTRIBUTING.md">Contributing</a> · <a href="https://github.com/revaultapp/revault/issues">Issues</a>
  </p>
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

## ReVault

ReVault is an open-source desktop app that finds exact and near-duplicate photos and removes the location, camera and date metadata from a file before you send it to anyone. It also shrinks images, videos and PDFs. Everything runs on your own machine: no account, no server, no telemetry.

### Why ReVault

Most compressors stop at making files smaller. ReVault also finds the copies you don't need and lets you choose which private metadata leaves with a file, offline, in one app for macOS, Windows and Linux.

## Features

- **Privacy** (JPEG, PNG, WebP and HEIC; the cleaned file is saved as a copy and the original is not touched)
  - See the GPS location, device, capture date and author in a photo, then remove only what you choose: GPS, device, date, author, or all four. Author also removes captions, comments and the title, subject, keywords and author fields Windows adds in file Properties.
  - Every strip also drops XMP, IPTC, JPEG comments, camera-maker JPEG blocks (which can hold serial numbers) and PNG text, which repeat the same data as free text. The orientation is kept, so rotated photos stay upright without re-encoding.
  - If a file's Exif cannot be edited tag by tag, ReVault removes all of its metadata instead and writes back only the orientation.
  - Embedded motion photos and HDR gain maps are removed too, since they carry their own Exif and GPS.
  - Videos: a privacy mode (off, smart, GPS only, full) for compressed, trimmed and extracted-audio output.
- **Duplicates:** Exact mode matches byte-identical files by SHA-256; Similar mode uses perceptual hashing to catch resized, recompressed or converted copies, with a match percentage. Scan several folders at once, see the space each group wastes, and move the copies you pick to the system trash.
- **Images:** compress JPEG (mozjpeg), PNG (oxipng), WebP and AVIF with quality presets, convert between them, and batch resize with a warning before upscaling. Reads HEIC/HEIF and AVIF (on macOS, and on Windows with Microsoft's HEVC Video Extensions / AV1 Video Extension), JPEG XL, TIFF and BMP. Colour profiles (Adobe RGB, Display P3) are carried into the output, and CMYK JPEGs are converted to sRGB through their profile. Results are new files next to the originals or in a folder you choose; existing files are never overwritten.
- **Video:** compress to MP4 with three presets and a size estimate, trim without re-encoding, extract audio to M4A or MP3, export a clip as an animated GIF (gifski).
- **PDF:** optimize (strip metadata, recompress streams and embedded images), merge, split out page ranges, combine images into a PDF (fit, A4 or Letter), convert Word documents (.docx) to PDF, render pages to JPG or PNG at 150 or 300 DPI, place a drawn or imported signature on a page, and make scanned PDFs searchable or copy the text out of a photo (OCR, on your machine).
- **AI assistants (MCP):** run ReVault's image, duplicate, privacy and PDF tools from Claude, Cursor, VS Code or any other MCP-compatible assistant, limited to the folders you allow. It never deletes or overwrites: deleting duplicates opens ReVault so you decide. See [MCP.md](MCP.md).
- **App:** a dashboard of space saved, savings by file type and recent activity; English, Spanish, French, German and Brazilian Portuguese; light, dark or system theme, a default output folder and default presets; signed in-app updates that never interrupt a running job.

## Download

| Platform | Installer |
| --- | --- |
| macOS 13.1 (Ventura) or later | `.dmg` for Apple Silicon and Intel |
| Windows 10 or 11, 64-bit | `.msi` or `-setup.exe` |
| Linux, x86_64 | `.AppImage`, `.deb` or `.rpm` |

Installers go on the [Releases page](https://github.com/revaultapp/revault/releases). Early builds are not code-signed, so macOS Gatekeeper and Windows SmartScreen warn on first launch.

On macOS the app is not notarized yet, so the first launch is blocked.
Open **System Settings → Privacy & Security** and click **Open Anyway** next to ReVault; you only need to do it once.

<details>
<summary>Opening an unsigned build</summary>

- **macOS:** besides **Open Anyway** above, you can clear the quarantine flag from Terminal:
  ```bash
  xattr -dr com.apple.quarantine /Applications/ReVault.app
  ```
- **Windows:** when SmartScreen appears, click **More info → Run anyway**.

</details>

## Privacy

Images, videos and PDFs are processed on your machine and never uploaded, and there is no account, analytics, crash reporting or usage ping. ReVault makes only two kinds of network request: the update check, which fetches `latest.json` from this repository's GitHub releases and verifies each update against the public key built into the app; and the one-time ffmpeg or gifski download you start from the Video page (or the text recognition models from the PDF page), from a fixed URL whose SHA-256 is pinned in the source, so a mismatch installs nothing. Neither sends file contents, file names or usage data ([why](ARCHITECTURE.md#offline-only-zero-telemetry)). The MCP server makes no network request at all; what an assistant reads from its results goes to that assistant's model provider if it is a cloud model ([MCP.md](MCP.md#privacy-what-the-assistant-sees)).

## Contributing

ReVault is open source, but not open to outside code: the maintainer and his AI agents write every change. You help most with a [bug report](https://github.com/revaultapp/revault/issues/new?template=bug_report.yml), a [translation fix](https://github.com/revaultapp/revault/issues/new?template=translation.yml) or an idea in [Discussions](https://github.com/revaultapp/revault/discussions), and reporters are thanked in the release notes. [CONTRIBUTING.md](.github/CONTRIBUTING.md) explains why and what happens next, and how to build from source; [ARCHITECTURE.md](ARCHITECTURE.md) explains how the code is laid out.

## Security

Please report vulnerabilities privately, as described in [SECURITY.md](.github/SECURITY.md), not in a public issue.

## License

[MIT](LICENSE). Bundled and downloaded third-party components (pdfium, ffmpeg, gifski, the OCR models and others) keep their own licenses, listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
