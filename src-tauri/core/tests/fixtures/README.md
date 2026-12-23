# Test fixtures

Small files shaped like real exports, used by `../image_fixtures.rs` and
`../pdf_fixtures.rs`. All metadata is fake: camera Make `TestCam`, author
`Test Author`, city `Fakeville`, location 40.4462, -3.7083. Never replace these
with personal photos.

Regenerate everything with `./generate.sh` (macOS). The script is the exact
list of commands; this table says which tool wrote what.

| File | Shape | Written by |
|------|-------|------------|
| `photo_gps_iptc.jpg` | 64x48, Exif (Make, Artist, DateTimeOriginal, GPS IFD) + XMP (`exif:GPSLatitude/Longitude` plus device, date and author copies: `tiff:Make`, `exif:LensModel`, `xmp:CreateDate`, `dc:creator`..., Lightroom style elements) + IPTC (APP13) + COM | ImageIO (`imageio.swift`), XMP packet set by the inline Python, COM by `wrjpgcom` |
| `portrait_orientation6.{jpg,png,heic}` | stored 64x48, red block top-left, Exif Orientation 6 (shows 48x64, red top-right); the HEIC also has an `irot` box | ImageIO |
| `portrait_orientation6.webp` | same pixels, EXIF chunk (Make, Model, Orientation 6) | `cwebp`, then `webpmux -set exif` with the PNG's `eXIf` |
| `drone_xmp_gps.jpg` | Exif Make only, GPS only in XMP (attribute form, plus `drone-dji:*`) | ImageIO + inline Python |
| `exif_xmp_text.png` | `eXIf` (Make, Artist, DateTimeOriginal, GPS) + `iTXt` XMP with `exif:GPS*`, `dc:creator` and `photoshop:DateCreated` + `tEXt` Comment | ImageIO + inline Python (`tEXt`) |
| `alpha_exif_xmp.webp` | lossy with alpha: VP8X + ALPH + VP8 + EXIF (raw TIFF, the PNG's `eXIf`: Make, Artist, DateTimeOriginal, GPS) + XMP (same packet as the JPEG) | `cwebp`, then `webpmux -set exif/xmp` |
| `photo_svtav1.avif` | the same 64x48 pixels as AV1 4:2:0 (no metadata) | ffmpeg 9.1 `libsvtav1` (SVT-AV1 4.3) + ffmpeg's `avif` muxer |
| `cmyk_generic.jpg` | the same 64x48 pixels as a CMYK JPEG (Adobe APP14, inverted samples) with macOS's Generic CMYK profile embedded (55 KB of the file) | `sips -m` (ColorSync) |
| `photo_gps.heic` | HEIC with Exif Make, Artist, DateTimeOriginal and GPS + XMP `dc:creator` | ImageIO |
| `three_pages.pdf` | 3 pages, Flate content `RV-PAGE-n-MARKER` per page, Info Author/Creator, XMP metadata stream | `cargo run -p revault-core --example make_pdf_fixture` (lopdf) |
| `enc_rc4_128.pdf`, `enc_aes_128.pdf`, `enc_aes_256_objstm.pdf` | `three_pages.pdf` encrypted with RC4-128 (R3), AES-128 (R4) and AES-256 (R6, in object streams); user password `user-pw`, owner `owner-pw` | `qpdf --encrypt` |
| `enc_owner_only_rc4.pdf` | same, RC4-128 with an empty user password and printing disallowed (restrictions only) | `qpdf --encrypt` |
| `two_pages.docx` | minimal Word package (no styles, no fonts): paragraph "Copper lantern on page one", a page break, paragraph "Quiet harbour on page two"; used by the e2e Word → PDF spec | inline Python `zipfile`, fixed timestamps |
| `ocr_page.jpg` + `ocr_page.txt` | 1000x368 crop of a synthetic degraded scan (Times New Roman, 0.7 degree tilt, blur, noise, JPEG q55): seven Spanish/German/French/Portuguese lines with «», €, ß, ç, ñ. The `.txt` is the reference text oar-ocr 0.12 reads from it with the same pinned PP-OCRv6 small models | AppKit/Core Image script, lossless `jpegtran -crop`; text from `oar ocr --det --rec --dict`; not part of `generate.sh` (it needs the models and oar-ocr) |

Why the Python patches: ImageIO moves `exif:GPS*` from XMP into the Exif GPS
IFD when it writes a JPEG, and writes PNG comments into XMP, so it cannot
produce an XMP-only-GPS JPEG or a PNG `tEXt` chunk. exiftool and ImageMagick
were not installed when these were made.

Not a fixture: the Windows Explorer XP tags (XPAuthor, XPComment...). ImageIO
cannot write them, so the `with_xp_tags` helper in `image_fixtures.rs` adds
them with little_exif to a fixture copy (`photo_gps_iptc.jpg` for the author
strip test, `drone_xmp_gps.jpg`, which has no Artist, for the XPAuthor scan test).

Not included: an MP4 with GPS. Video privacy runs through the ffmpeg binary,
which CI does not have, so a fixture there would only feed skipped tests.
