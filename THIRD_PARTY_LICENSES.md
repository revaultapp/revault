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
| Binaries    | https://github.com/bblanchon/pdfium-binaries (release `chromium/8218`) |
| License     | **BSD-3-Clause** (PDFium core) / **Apache-2.0** |
| Integration | Bundled dynamic library, loaded at runtime via the `pdfium-render` crate for the "PDF to images" feature |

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
FreeType, ICU, HarfBuzz, libjpeg-turbo, OpenJPEG, lcms, zlib, Abseil, AGG 2.3,
Brotli, Dragonbox, fast_float, Highway, libyuv, simdutf, llvm-libc, and the Rust
standard library — all under permissive (BSD/MIT/Apache-2.0/Boost/zlib/FTL-style)
licenses. The complete texts are in that directory and are distributed verbatim
with every build.

---

## Interface Font

### Inter

| Field       | Value |
|-------------|-------|
| Upstream    | https://github.com/rsms/inter, packaged by Fontsource (`@fontsource-variable/inter`) |
| Copyright   | Copyright 2016 The Inter Project Authors (https://github.com/rsms/inter) |
| License     | **SIL Open Font License 1.1** (full text below) |
| Integration | WOFF2 files bundled with the interface, unmodified. Used on Windows and Linux; macOS shows its system font |

```
-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
```

---

## Text Recognition (OCR) Models, Font and Ported Code

### PP-OCRv6 small models

| Field       | Value |
|-------------|-------|
| Upstream    | https://github.com/PaddlePaddle/PaddleOCR (Baidu PaddlePaddle) |
| Files       | `PaddlePaddle/PP-OCRv6_small_det_onnx` and `PaddlePaddle/PP-OCRv6_small_rec_onnx` on Hugging Face: `inference.onnx` (both) and the recognizer's `inference.yml` (its character dictionary) |
| License     | **Apache-2.0** (declared on both model cards; full text below) |
| Integration | Data files, downloaded on demand and run in-process by tract. Never bundled in the installer |

The models are **not bundled**. The first time the user picks "Recognize text" on
the PDF page, ReVault downloads about 31 MB straight from Hugging Face, from
URLs pinned to a commit (det `28fe5895c24fd108c19eb3e8479f4ab385fbfc62`, rec
`b8f84f0b80c529de40b4fbb3544b84fa7233a513`), and checks a SHA-256 pinned in
`src-tauri/core/src/tools/ocr_models.rs` before keeping each file. ReVault does
not modify or re-host them.

### Occulta glyphless font

| Field       | Value |
|-------------|-------|
| Upstream    | https://github.com/ocrmypdf/OCRmyPDF (`src/ocrmypdf/data/Occulta.ttf`) |
| Copyright   | (C) 2026 James R. Barlow |
| License     | **Apache-2.0** (per OCRmyPDF's `REUSE.toml` and the font's own name table; full text below) |
| Integration | 13 KB font compiled into the binary (`src-tauri/core/src/pdf/Occulta.ttf`) and embedded, unmodified, in every searchable PDF ReVault writes |

Only the font file is used. OCRmyPDF's code (MPL-2.0) is not copied; the
text-layer writer in `pdf/searchable.rs` is ReVault's own.

### Ported pre- and post-processing

`src-tauri/core/src/ocr/` reimplements PaddleOCR's text-detection
post-processing (DB: threshold, minimum-area boxes, unclip) and CTC
recognition decoding, following PaddleOCR and its ports RapidOCR
(https://github.com/RapidAI/RapidOCR) and oar-ocr
(https://github.com/GreatV/oar-ocr), all **Apache-2.0**, and the sonos/tract
`examples/ppocr` example (**MIT OR Apache-2.0**). The detection thresholds are
PaddleX's `OCR.yaml` values for PP-OCRv6.

### Apache License 2.0 (full text)

<details>
<summary>Apache License, Version 2.0</summary>

```text
Apache License
Version 2.0, January 2004
http://www.apache.org/licenses/

TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

1. Definitions.

"License" shall mean the terms and conditions for use, reproduction, and distribution as defined by Sections 1 through 9 of this document.

"Licensor" shall mean the copyright owner or entity authorized by the copyright owner that is granting the License.

"Legal Entity" shall mean the union of the acting entity and all other entities that control, are controlled by, or are under common control with that entity. For the purposes of this definition, "control" means (i) the power, direct or indirect, to cause the direction or management of such entity, whether by contract or otherwise, or (ii) ownership of fifty percent (50%) or more of the outstanding shares, or (iii) beneficial ownership of such entity.

"You" (or "Your") shall mean an individual or Legal Entity exercising permissions granted by this License.

"Source" form shall mean the preferred form for making modifications, including but not limited to software source code, documentation source, and configuration files.

"Object" form shall mean any form resulting from mechanical transformation or translation of a Source form, including but not limited to compiled object code, generated documentation, and conversions to other media types.

"Work" shall mean the work of authorship, whether in Source or Object form, made available under the License, as indicated by a copyright notice that is included in or attached to the work (an example is provided in the Appendix below).

"Derivative Works" shall mean any work, whether in Source or Object form, that is based on (or derived from) the Work and for which the editorial revisions, annotations, elaborations, or other modifications represent, as a whole, an original work of authorship. For the purposes of this License, Derivative Works shall not include works that remain separable from, or merely link (or bind by name) to the interfaces of, the Work and Derivative Works thereof.

"Contribution" shall mean any work of authorship, including the original version of the Work and any modifications or additions to that Work or Derivative Works thereof, that is intentionally submitted to Licensor for inclusion in the Work by the copyright owner or by an individual or Legal Entity authorized to submit on behalf of the copyright owner. For the purposes of this definition, "submitted" means any form of electronic, verbal, or written communication sent to the Licensor or its representatives, including but not limited to communication on electronic mailing lists, source code control systems, and issue tracking systems that are managed by, or on behalf of, the Licensor for the purpose of discussing and improving the Work, but excluding communication that is conspicuously marked or otherwise designated in writing by the copyright owner as "Not a Contribution."

"Contributor" shall mean Licensor and any individual or Legal Entity on behalf of whom a Contribution has been received by Licensor and subsequently incorporated within the Work.

2. Grant of Copyright License. Subject to the terms and conditions of this License, each Contributor hereby grants to You a perpetual, worldwide, non-exclusive, no-charge, royalty-free, irrevocable copyright license to reproduce, prepare Derivative Works of, publicly display, publicly perform, sublicense, and distribute the Work and such Derivative Works in Source or Object form.

3. Grant of Patent License. Subject to the terms and conditions of this License, each Contributor hereby grants to You a perpetual, worldwide, non-exclusive, no-charge, royalty-free, irrevocable (except as stated in this section) patent license to make, have made, use, offer to sell, sell, import, and otherwise transfer the Work, where such license applies only to those patent claims licensable by such Contributor that are necessarily infringed by their Contribution(s) alone or by combination of their Contribution(s) with the Work to which such Contribution(s) was submitted. If You institute patent litigation against any entity (including a cross-claim or counterclaim in a lawsuit) alleging that the Work or a Contribution incorporated within the Work constitutes direct or contributory patent infringement, then any patent licenses granted to You under this License for that Work shall terminate as of the date such litigation is filed.

4. Redistribution. You may reproduce and distribute copies of the Work or Derivative Works thereof in any medium, with or without modifications, and in Source or Object form, provided that You meet the following conditions:

     (a) You must give any other recipients of the Work or Derivative Works a copy of this License; and

     (b) You must cause any modified files to carry prominent notices stating that You changed the files; and

     (c) You must retain, in the Source form of any Derivative Works that You distribute, all copyright, patent, trademark, and attribution notices from the Source form of the Work, excluding those notices that do not pertain to any part of the Derivative Works; and

     (d) If the Work includes a "NOTICE" text file as part of its distribution, then any Derivative Works that You distribute must include a readable copy of the attribution notices contained within such NOTICE file, excluding those notices that do not pertain to any part of the Derivative Works, in at least one of the following places: within a NOTICE text file distributed as part of the Derivative Works; within the Source form or documentation, if provided along with the Derivative Works; or, within a display generated by the Derivative Works, if and wherever such third-party notices normally appear. The contents of the NOTICE file are for informational purposes only and do not modify the License. You may add Your own attribution notices within Derivative Works that You distribute, alongside or as an addendum to the NOTICE text from the Work, provided that such additional attribution notices cannot be construed as modifying the License.

     You may add Your own copyright statement to Your modifications and may provide additional or different license terms and conditions for use, reproduction, or distribution of Your modifications, or for any such Derivative Works as a whole, provided Your use, reproduction, and distribution of the Work otherwise complies with the conditions stated in this License.

5. Submission of Contributions. Unless You explicitly state otherwise, any Contribution intentionally submitted for inclusion in the Work by You to the Licensor shall be under the terms and conditions of this License, without any additional terms or conditions. Notwithstanding the above, nothing herein shall supersede or modify the terms of any separate license agreement you may have executed with Licensor regarding such Contributions.

6. Trademarks. This License does not grant permission to use the trade names, trademarks, service marks, or product names of the Licensor, except as required for reasonable and customary use in describing the origin of the Work and reproducing the content of the NOTICE file.

7. Disclaimer of Warranty. Unless required by applicable law or agreed to in writing, Licensor provides the Work (and each Contributor provides its Contributions) on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied, including, without limitation, any warranties or conditions of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A PARTICULAR PURPOSE. You are solely responsible for determining the appropriateness of using or redistributing the Work and assume any risks associated with Your exercise of permissions under this License.

8. Limitation of Liability. In no event and under no legal theory, whether in tort (including negligence), contract, or otherwise, unless required by applicable law (such as deliberate and grossly negligent acts) or agreed to in writing, shall any Contributor be liable to You for damages, including any direct, indirect, special, incidental, or consequential damages of any character arising as a result of this License or out of the use or inability to use the Work (including but not limited to damages for loss of goodwill, work stoppage, computer failure or malfunction, or any and all other commercial damages or losses), even if such Contributor has been advised of the possibility of such damages.

9. Accepting Warranty or Additional Liability. While redistributing the Work or Derivative Works thereof, You may choose to offer, and charge a fee for, acceptance of support, warranty, indemnity, or other liability obligations and/or rights consistent with this License. However, in accepting such obligations, You may act only on Your own behalf and on Your sole responsibility, not on behalf of any other Contributor, and only if You agree to indemnify, defend, and hold each Contributor harmless for any liability incurred by, or claims asserted against, such Contributor by reason of your accepting any such warranty or additional liability.

END OF TERMS AND CONDITIONS

APPENDIX: How to apply the Apache License to your work.

To apply the Apache License to your work, attach the following boilerplate notice, with the fields enclosed by brackets "[]" replaced with your own identifying information. (Don't include the brackets!)  The text should be enclosed in the appropriate comment syntax for the file format. We also recommend that a file or class name and description of purpose be included on the same "printed page" as the copyright notice for easier identification within third-party archives.

Copyright [yyyy] [name of copyright owner]

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
```

</details>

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
| `rmcp`, `rmcp-macros` | Apache-2.0 | Official Model Context Protocol SDK, for the `revault mcp` server (see `MCP.md`) |
| `tract-onnx` (and its `tract-*` crates) | MIT/Apache-2.0 | Pure-Rust ONNX inference for the OCR models (sonos/tract) |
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
