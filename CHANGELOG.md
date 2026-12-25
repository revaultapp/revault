# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- **Organize PDF pages**: New PDF mode that shows a thumbnail of every page and lets you rotate pages left or right, move them earlier or later, and delete them, then saves a new `_organized` PDF (the original is never overwritten). Rotation adds to the rotation a page already has, including one inherited from the document; deleted pages leave no content behind in the new file, and the last page cannot be deleted. Every control is a labelled button, so the whole tool works from the keyboard
- **Sign PDF**: Place a visual signature on any page: draw it on a pad (mouse, trackpad, touch or pen) or import a PNG/JPEG, with an optional white-background removal for scans. Click or drag on the page preview to place it, move it with the arrow keys, and set its size with a slider; rotated and cropped pages are handled. The original page content is kept untouched and the result is saved as a new `_signed` PDF. It is an image of a signature, not a certified digital signature, and the signature image is never saved or uploaded
- **PDF Password**: A new PDF mode adds an open password (AES-256, the PDF 2.0 standard) or removes one you know, writing a new `_protected` / `_unlocked` copy next to the original. Unlock reads RC4 and AES-128/256 files, opened with either the user or the owner password, and restriction-only PDFs need no password at all. Every protected file is reopened and checked object by object before it is written, and an unlocked file whose content did not decrypt cleanly is refused rather than saved. Passwords are never logged, stored or shown in error messages
- **Text recognition (OCR)**: A new PDF mode turns a scanned PDF into a searchable one: each page without text gets an invisible text layer over the unchanged page image, so it can be selected, copied and searched, and a new `_searchable` PDF is written next to the original (pages that already have text are left alone). Drop a photo or image instead and the recognized text is shown to copy or save as a `.txt` file. Runs entirely on the computer with PP-OCRv6 small (Latin-script languages, Chinese and Japanese in one model, no language to choose) on the pure-Rust tract engine; the ~31 MB of models download once on first use from pinned Hugging Face revisions with SHA-256 checks, and the download can be cancelled. About 1.3 s per dense A4 page at 300 DPI on Apple Silicon
- **Word → PDF**: New PDF mode that converts a Word document (.docx) to PDF on the device, with the pure-Rust jubarte layout engine (no LibreOffice, no download, no upload). Fonts the document asks for but the machine lacks are replaced with metric-compatible look-alikes (Carlito for Calibri, Liberation for Arial, Times New Roman and Courier New), so line and page breaks stay close to Word's on macOS and Linux too. The PDF is saved next to the document as `name.pdf` (or `name_2.pdf` if that exists; nothing is overwritten). A .docx is a ZIP archive, so before converting ReVault inflates every entry and refuses zip bombs and oversized packages: more than 10,000 entries, more than 256 MiB unpacked, an entry that inflates more than 100x past 1 MiB, or more than 8 MiB of document XML
- **Right-click in the file manager**: "Optimize with ReVault" and "Remove metadata with ReVault" on images (Optimize also on videos) and "Find duplicates with ReVault" on folders. Windows: Explorer verbs written by the installer (under "Show more options" on Windows 11) plus ReVault in "Open with", without taking over the default app; removed on uninstall. macOS: Finder Services and "Open With" (never the default app). Linux (deb/rpm): "Open With" everywhere plus Dolphin and Nemo menu entries. The app opens on the matching page with the files or folder loaded (a running ReVault is reused), and nothing starts until you press the button. Menu labels are English-only for now

### Changed
- **Faster image, PDF and OCR work**: AVIF encodes 1.4-10x faster at the same size (within 3%) and quality; PNG optimization is 20-30x faster on Balanced and High quality (libdeflate, 0.3-4% larger), while Smallest keeps the slow Zopfli pass; thumbnails decode JPEGs at reduced size (1.3-1.7x faster, a third of the memory); PDF Optimize resizes large images 1.6x faster with a third less memory; OCR finds text on a page about 3x faster. On Windows, JPEG encode is now 1.5x and decode 2x faster (SIMD was off there), and PDF Optimize now uses the same JPEG encoder as macOS and Linux, so its files come out smaller (a photo album: 1.0 MB instead of 1.8 MB)
- **Transparent pictures on JPEG get a white background**: JPEG cannot store transparency, and clear areas used to come out black (or show colours hidden under them) with hard edges. Optimize, Convert, Resize and thumbnails now blend them over white, as Images to PDF already did
- **App icon**: the shield is slightly larger

### Fixed
- **Move to Trash on macOS**: Duplicates no longer asks for permission to control Finder, and no longer waits for ever when nobody answers that prompt. Files still go to the Trash and can be dragged back out, but Finder may not offer "Put Back" for them
- **Reduce motion**: With the system setting on, the progress percentage, the Video settings panel and the "format not supported" message now change at once instead of animating
- **PDF tools no longer write a broken file from a damaged or password-protected PDF**: Optimize and Merge reported success for these and wrote a PDF nothing could open, or one without the pages or pictures they could not read. The PDF tools, Unlock and PDF to images included, now check that every object the document uses could be read, stop on the file if not ("not a valid PDF or is corrupted", or "password-protected — unlock it first") and write nothing; the rest of an Optimize batch still runs.
- WebP output from grayscale and 16-bit images no longer fails with "Unimplemented"
- Optimize and Resize keep the transparency of a TIFF or JPEG XL picture: it is saved as WebP, as HEIC already is, instead of a JPEG that cannot hold it. Without transparency it is still saved as JPEG, and so is one that Optimize would write wider or taller than WebP allows (16,383 pixels)
- A BMP that declares transparency but never fills it in is read as a normal picture; Images to PDF turned it into a blank white page
- Transparency in HEIC and AVIF pictures is kept in PNG, WebP and AVIF output (macOS; on Windows only when Microsoft's HEIF extension hands the transparency over)
- A TIFF with the LZW compression used before 1992, or with damaged LZW data, now says what is wrong and to save it again in another app, instead of "invalid code in LZW stream"
- **Location left in trimmed camcorder videos**: AVCHD cameras (.mts, .m2ts) write the GPS position, date and camera model inside the video stream itself, where Trim's lossless copy kept them even with a privacy mode on. Now "Location only" keeps just the date and camera there, "Recommended" just the date, and "Maximum" nothing, in Trim and when Compress keeps the original streams; picture and sound do not change. H.264 inside a .wmv file cannot be cleaned this way, so with a privacy mode on Trim asks to compress it instead
- **A file saved while a batch runs is no longer overwritten**: Privacy, Optimize, Convert, Resize and the PDF Optimize mode pick their output names when a batch starts, and replaced any file that took one of those names before its turn. That file is now kept and its row shows an error. A read-only photo, or one locked in Finder, can now be cleaned, and no longer leaves a locked copy with its location behind
- **FFmpeg installs on Linux**: the download in the Video page always ended in "Couldn't download. Check your connection and try again." there. On every system, a download that is cut short no longer counts as installed: Video offers it again, and an FFmpeg that already works is left alone until the new one is complete
- **Portrait videos**: Balanced and Smallest limit the short side, so a 1080x1920 video stays 1080x1920 in Balanced instead of 608x1080
- **iPhone videos with spatial audio**: they now compress, without the spatial track, which FFmpeg cannot read, and Extract audio takes the first track it can read. If it can read none, both stop with an error
- **Videos named .MP4 or .MOV**: when Compress keeps the original with "No changes", it is an exact copy, subtitles included
- **Date and camera lost from videos**: Compress, Trim and Extract audio keep the recording date and the camera model with "No changes" and "Location only", as they promise, and "No changes" also keeps the location iPhones write. Compressing an AVCHD camcorder video keeps its recording date too, except in "Maximum"
- **Cancel and progress in Video**: Cancel and the percentage now show while a video, an audio extract or a GIF export runs, and a Cancel pressed right after starting is no longer ignored
- Images: files whose names differ only in case no longer clash in a batch, a `.jpeg` no longer comes out larger than the original, and the file's real format is used when its extension is wrong. Resize, and Convert to WebP or AVIF, refuse an animated PNG or WebP instead of turning it into a still. The savings estimate for PNGs no longer runs the slow Smallest compression
- A TIFF whose colours are stored already multiplied by the transparency ("premultiplied") no longer gets dark edges in Optimize, Convert, Resize, thumbnails and Images to PDF
- Text (OCR) reads black text on a transparent background, such as a logo saved as PNG; it could answer "No text was found in this image"
- PDF Password protects PDFs that Word, Acrobat and many other programs write in compressed form; it stopped with "Protecting this PDF failed a safety check — nothing was written"
- Merging PDFs keeps the fonts, crop and rotation that pages inherit; a failed split no longer leaves pages behind, and splitting a long PDF into single pages is much faster
- Duplicates says how many items it could not read; updates wait for every PDF job; photo lists with thousands of files no longer freeze for minutes; the Home scan counts JPG and JPEG together

### Fixed
- **Cancel in the last phase of a GIF export**: pressing Cancel while the GIF file was being finished did nothing and the file was saved anyway; now the export stops and leaves no file

## [0.1.0] - 2026-12-18

First public release.

### Added
- **Image Compression**: JPEG (mozjpeg SIMD), PNG (oxipng+zopfli), WebP, AVIF (ravif) with quality control; JXL decode support (thumbnails)
- **Convert/HEIC**: Native HEIC decoding on macOS (ImageIO) and Windows (WIC, with Microsoft's HEVC Video Extensions installed), format conversion to JPEG/PNG/WebP/AVIF, auto-detect iPhone photos
- **Resize**: Batch image resize engine with anti-upscaling warnings and default output folder; uses the same quality preset as Optimize and Convert, mapped per output format
- **Duplicates**: Exact duplicate detection (SHA-256) and Similar mode for perceptual duplicates (pHash DoubleGradient); duplicates are moved to the system trash, never deleted outright
- **Privacy**: Metadata stripping for JPEG, PNG, WebP and HEIC images with selective controls for GPS, device, date and author (author also removes captions, comments and the title, subject, keywords and author fields Windows adds in file Properties), where any selection also drops XMP, IPTC, JPEG comments, camera-maker JPEG blocks (which can hold serial numbers) and PNG text chunks, since they mirror those categories in free-form text that Exif tag edits cannot reach; a file whose Exif cannot be edited tag by tag gets a full strip instead, which writes back only the Orientation tag of rotated photos so they stay upright without re-encoding; motion photos and HDR gain maps (images appended after the main JPEG) are removed whenever metadata is stripped, since they carry their own Exif and GPS
- **Video Compression**: FFmpeg backend with CRF presets (Smallest/Balanced/HighQuality), MOV→MP4 remux, privacy modes (Off/Smart/GPS-only/Full), size prediction
- **Video Trim**: Cut a video to a start/end range with fast, lossless stream-copy (ffmpeg -c copy); non-clobbering output, range validated against real media duration; the selected privacy mode is applied to trimmed output too
- **Audio Extraction**: Extract the audio track from MP4/MOV to lossless M4A (stream copy when the source is AAC) or MP3 at 128/192/320 kbps; the selected video privacy mode applies to the audio file too, so the recording location is only copied over when privacy is Off
- **GIF Export**: Create animated GIFs from video via gifski sidecar with streaming pipeline and cancellation
- **PDF Tools**: PDF metadata stripping, stream compression with embedded image re-encoding, and merge/split (combine multiple PDFs, extract page ranges)
- **Images → PDF**: Combine multiple images into one PDF, one page per image, with Fit/A4/Letter page sizes and margins
- **PDF → Images**: Render all pages or a page range to JPG/PNG at 150/300 DPI using a bundled pdfium library (shipped in the installer, never downloaded at runtime)
- **Dashboard**: Storage analysis, compression savings tracker, monthly savings history and charts, savings by file type, quick actions, recent activity; responsive layout
- **Settings**: Light/dark/system theme (follows the OS appearance on first launch), default output folder, global processing defaults (image preset, video preset, video privacy mode), app version, and a zero-telemetry statement
- **In-app updates**: Signed updates delivered through GitHub Releases; checks after startup, can be postponed for 24 hours, never interrupts active processing, and installs only when the user restarts
- **Internationalization**: Full English, Spanish, French, German and Brazilian Portuguese UI translation with a language selector in Settings, persisted preference (localStorage), and automatic browser-locale detection on first launch
- **UI/UX**: Custom window chrome with cross-platform window controls, progress indicators, before/after comparison slider with keyboard navigation
- **Accessibility**: ARIA roles and full keyboard navigation for segmented controls, sidebar, and toggles; global `prefers-reduced-motion` support
- **Security**: Input path validation across all command entry points, memory limits on HEIC/JXL decode, ffmpeg and gifski archive SHA-256 verification, dependency auditing; developer-only binary path overrides (`REVAULT_GIFSKI_PATH`, `REVAULT_PDFIUM_PATH`) are ignored by release builds
- **Packaging**: macOS ad-hoc code signing for Apple Silicon Gatekeeper compatibility; requires macOS 13.1 (Ventura) or later
- **On-demand tools**: ffmpeg and gifski are not bundled; the Video page downloads them once when first needed, from fixed URLs with pinned SHA-256 checksums, including a native Apple Silicon ffmpeg build

[Unreleased]: https://github.com/revaultapp/revault/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/revaultapp/revault/releases/tag/v0.1.0
