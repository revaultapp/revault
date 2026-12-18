# Third-Party Licenses

ReVault's own source code is distributed under the **MIT License** (see `LICENSE`).

This file documents third-party components that are distributed alongside ReVault
but are governed by their own licenses. Components are listed by integration type.

---

## Sidecar Binaries

These programs are invoked by ReVault via subprocess (CLI arguments + files on disk).
They are **not** compiled into or linked with the ReVault binary. Per the
[GNU GPL FAQ on aggregation](https://www.gnu.org/licenses/gpl-faq.html#MereAggregation),
communication via pipes, sockets, and command-line arguments between separate programs
does not create a "combined work" — each program retains its own license.

---

### gifski

| Field       | Value |
|-------------|-------|
| Version     | 1.34.0 |
| Upstream    | https://github.com/ImageOptim/gifski |
| Author      | Kornel Lesiński (ImageOptim) |
| License     | **AGPL-3.0-or-later** |
| Integration | Sidecar binary — invoked via `std::process::Command`, never linked |

#### How gifski is distributed with ReVault

gifski is **not bundled in the ReVault installer**. On the first use of the
"Export as GIF" feature, ReVault downloads the appropriate pre-built binary from
ReVault's own GitHub Releases:

```
https://github.com/revaultapp/revault/releases/download/gifski-v1.34.0/gifski-1.34.0-{target}.tar.gz
```

Where `{target}` is one of:
- `aarch64-apple-darwin` (macOS Apple Silicon)
- `x86_64-apple-darwin` (macOS Intel)
- `x86_64-unknown-linux-gnu` (Linux x86_64)
- `x86_64-pc-windows-msvc` (Windows x86_64, `.zip` instead of `.tar.gz`)

These binaries are built from source by ReVault's CI pipeline
(`.github/workflows/gifski-release.yml`) using `cargo install gifski --locked`.
The build is reproducible and triggered by pushing a `gifski-v*` tag.

#### Compliance obligations (AGPL-3.0)

The AGPL-3.0 license requires that the following be made available to users who
receive the binary:

1. **License text** — a copy of the AGPL-3.0 license (`gifski-LICENSE.txt`) is
   packaged inside every binary archive distributed by ReVault
   (e.g., `gifski-1.34.0-aarch64-apple-darwin.tar.gz`). It is stored alongside
   the binary in ReVault's local data directory after download.

2. **Source code (AGPL §6 written offer)** — the complete, corresponding source
   code for each gifski version ReVault distributes is available upstream at a
   version-specific permalink. For gifski v1.34.0:
   https://github.com/ImageOptim/gifski/tree/1.34.0
   (tarball: https://github.com/ImageOptim/gifski/archive/refs/tags/1.34.0.tar.gz)

   ReVault also offers, valid for three years from distribution of each binary,
   to provide the corresponding source on physical media at no more than the
   cost of performing the copy. Contact: revaulthq@gmail.com.

3. **No modifications** — ReVault distributes gifski unmodified. If ReVault ever
   modifies gifski source, the modified source must be published under AGPL-3.0
   and distributed alongside the modified binary.

#### Why gifski instead of FFmpeg's built-in GIF encoder

FFmpeg's native GIF output uses a fixed 256-color global palette with no adaptive
dithering, producing visible banding in gradients and files 20–58% larger than
gifski for equivalent visual quality. gifski uses per-frame palette optimization
and error-diffusion dithering. The quality difference is the justification for the
additional sidecar complexity.

#### Commercial licensing

If ReVault ever introduces a proprietary tier that requires linking gifski
statically, a commercial license is available from Kornel Lesiński:
https://kornel.ski/contact

---

### FFmpeg

| Field       | Value |
|-------------|-------|
| Version     | Pinned static build (see `src-tauri/core/src/tools/ffmpeg.rs`) |
| Upstream    | https://ffmpeg.org |
| License     | **GPL-2.0+** (libx264/libx265 enabled) |
| Integration | Sidecar binary — invoked via `ffmpeg-sidecar` crate, never linked |

ReVault uses a GPL build of FFmpeg — libx264/libx265 are required for the
video compression presets (`VideoPreset::codec()`), and neither has an LGPL
build option. FFmpeg is downloaded on first use via a pinned, SHA-256-verified
URL (never linked into the ReVault binary itself, so GPL does not propagate to
ReVault's own MIT license). FFmpeg's license: https://ffmpeg.org/legal.html

Where the download comes from:

- **Windows, Linux, Intel macOS:** directly from the builder's own site (Gyan
  Doshi's `GyanD/codexffmpeg` releases, johnvansickle.com, evermeet.cx). ReVault
  does not host or modify these files.
- **Apple Silicon macOS:** built by ReVault in CI from pinned sources
  (`scripts/build-ffmpeg-macos.sh`, `.github/workflows/ffmpeg-release.yml`) and
  published as a `ffmpeg-arm64-mac-v*` pre-release. Each such release carries the
  complete corresponding source (GPL-2.0 §3(a)): the exact FFmpeg, x264, x265,
  LAME and dav1d source tarballs, the build script, `BUILD-INFO.txt` and
  `SHA256SUMS`.

---

## Bundled Native Libraries

These are dynamically-loaded shared libraries (`.dylib`/`.so`/`.dll`) shipped as
raw assets inside the installer and loaded at runtime — neither invoked via
subprocess (unlike the sidecars above) nor statically compiled into the ReVault
binary (unlike the Rust crates below).

### PDFium

| Field       | Value |
|-------------|-------|
| Upstream    | https://pdfium.googlesource.com/pdfium/ (Google) |
| Binaries    | https://github.com/bblanchon/pdfium-binaries (release `chromium/7947`) |
| License     | **BSD-3-Clause** (PDFium core) / **Apache-2.0** |
| Integration | Bundled dynamic library, loaded at runtime via the `pdfium-render` crate for the "PDF → Images" feature |

#### How PDFium is distributed with ReVault

The pre-built pdfium shared library is fetched by `scripts/fetch-pdfium.sh` (which
verifies a pinned SHA-256 over the archive bytes before extraction) and bundled
into the installer as a Tauri resource (`src-tauri/resources/pdfium/`). It is
**not** downloaded at end-user runtime — it ships inside the app and is signed
alongside it. The library is loaded on demand through `Pdfium::bind_to_library`.

#### Bundled third-party notices

The pdfium binary statically incorporates several third-party libraries. Their
license notices ship alongside the library in
`src-tauri/resources/pdfium/licenses/` (bundled into the app) and cover:
FreeType, ICU, HarfBuzz (via ICU), libjpeg-turbo, OpenJPEG, libpng, libtiff,
lcms, zlib, Abseil, AGG 2.3, fast_float, simdutf, and llvm-libc — all under
permissive (BSD/MIT/zlib/FTL-style) licenses. The complete texts are in that
directory and are distributed verbatim with every build.

---

## Rust Crate Dependencies

All Rust crates compiled into the ReVault binary use permissive or file-level
copyleft licenses compatible with ReVault's MIT license. A complete machine-readable
list is available via:

```bash
cd src-tauri && cargo license
```

Notable crates with non-MIT licenses (all compatible):

| Crate | License | Notes |
|-------|---------|-------|
| `mozjpeg` | zlib/libjpeg | JPEG compression |
| `pdfium-render` | MIT/Apache-2.0 | High-level wrapper that loads the bundled PDFium library (see Bundled Native Libraries above) |
| `oxipng` | MIT | PNG optimization |
| `jubarte-render`, `jubarte-dom`, `jubarte-opc` | Apache-2.0 | Word (.docx) → PDF layout engine. NOTICE: "Jubarte, Copyright 2026 Jandira Technologies, LLC". Compiles in the Carlito and Liberation Sans/Serif/Mono fonts, unmodified, under the **SIL Open Font License 1.1** (Carlito © 2010-2013 tyPoland Łukasz Dziedzic; Liberation © 2010 Google Corporation, © 2012 Red Hat, Inc.); the license texts ship in the crate as `assets/fonts/LICENSE-Carlito` and `LICENSE-Liberation`. Two math-layout source files are adapted from markdown2pdf (MIT, © 2023 Ismael Shakverdiev) |
| `ravif` | MIT/Apache-2.0 | AVIF encoding |
| `rayon` | MIT/Apache-2.0 | CPU parallelism |
| `cssparser`, `selectors`, `dtoa-short`, `option-ext` | MPL-2.0 | Transitive deps of WebKitGTK (Linux only). MPL-2.0 is file-level copyleft — only modifications to these source files must be shared under MPL-2.0. No effect on ReVault's MIT license. |
| `r-efi` | MIT OR Apache-2.0 OR LGPL-2.1+ | Used under MIT. |

---

### Archive format handling (gifski download)

When the user triggers "Export as GIF" for the first time, ReVault downloads the
gifski sidecar binary (see above) from GitHub Releases and extracts it using
pure-Rust archive libraries rather than invoking system tools (`tar`, `Expand-Archive`).

**Reason:** System tool availability is not guaranteed — PowerShell's `Expand-Archive`
is restricted in some corporate Windows environments, and `/usr/bin/tar` flags differ
between macOS and GNU tar. Using library-level extraction gives controlled error
messages and identical behaviour across all three supported platforms.

Crates used for extraction:

| Crate | Version | License | Role |
|-------|---------|---------|------|
| `flate2` | 1.x | MIT OR Apache-2.0 | gzip decompression (`.tar.gz`) |
| `tar` | 0.4 | MIT OR Apache-2.0 | `.tar` entry iteration (Unix/macOS) |
| `zip` | 8.x | MIT | `.zip` entry iteration (Windows) |
| `ureq` | 3.x | MIT OR Apache-2.0 | HTTPS download with rustls (no OpenSSL dep) |

All four crates were already present as transitive dependencies in `Cargo.lock` before
this feature — adding them as direct dependencies does not introduce new code into the
binary. No AGPL, GPL, or otherwise copyleft crates are used for archive handling.

---

*Last updated: April 2026. Maintained by the ReVault project.*
*If you believe a license is missing or incorrectly stated, please open an issue.*
