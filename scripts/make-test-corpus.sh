#!/usr/bin/env bash
# Builds a local test corpus that looks like a real customer's disk: a family photo library with
# duplicates, a phone dump, a freelancer's PDFs and Word files, videos and audio of every common
# type, plus the traps (managed photo libraries, read-only, corrupt, empty, unicode names).
#
#   scripts/make-test-corpus.sh [--big] [out-dir]     (default out-dir: <repo>/test-corpus)
#   REVAULT_TEST_MEDIA=<out-dir> pnpm e2e               (runs the specs against it)
#
# Real photos, PDFs and Word files come only from license-clean sources, each pinned by URL and
# SHA-256 (a mismatch aborts). Everything else is generated locally. No executables, no archives.
# The output is gitignored; MANIFEST.md / manifest.json in it say what each file tests.
# macOS only (sips, textutil, cupsfilter). Needs: brew install ffmpeg qpdf exiftool webp jpeg
set -euo pipefail

BIG=0
OUT=""
for arg in "$@"; do
  case "$arg" in
    --big) BIG=1 ;;
    -h | --help) sed -n '2,13p' "$0"; exit 0 ;;
    *) OUT="$arg" ;;
  esac
done
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${OUT:-$ROOT/test-corpus}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
# The rebuild below deletes everything in OUT: only ever in an empty folder or an earlier corpus.
if [[ -n "$(ls -A "$OUT")" && ! -f "$OUT/manifest.json" && ! -d "$OUT/sources/wikimedia" ]]; then
  echo "refusing to use $OUT: not empty and not a test corpus" >&2
  exit 1
fi

for tool in ffmpeg ffprobe qpdf exiftool cwebp img2webp jpegtran sips textutil cupsfilter curl shasum jq; do
  command -v "$tool" >/dev/null || { echo "missing $tool (brew install ffmpeg qpdf exiftool webp jpeg)" >&2; exit 1; }
done

SRC="$OUT/sources"   # pinned downloads, kept between runs
WORK="$OUT/.work"    # intermediate files
export SVT_LOG=1 # SVT-AV1: errors only
ff() { ffmpeg -nostdin -hide_banner -loglevel error -y "$@"; }
tag() { exiftool -q -overwrite_original "$@"; }

# Everything but the download cache is rebuilt from scratch.
chmod -R u+w "$OUT" 2>/dev/null || true
find "$OUT" -mindepth 1 -maxdepth 1 ! -name sources -exec rm -rf {} +
mkdir -p "$SRC" "$WORK"
: >"$WORK/files.tsv"
: >"$WORK/sources.tsv"

# note <path relative to OUT> <feature> <expected outcome>
note() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >>"$WORK/files.tsv"; }

# fetch <path under sources/> <sha256> <https url> <license and credit>
fetch() {
  local dest="$SRC/$1" sum
  printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" >>"$WORK/sources.tsv"
  if [[ -f "$dest" ]] && [[ "$(shasum -a 256 "$dest" | cut -d' ' -f1)" == "$2" ]]; then return; fi
  mkdir -p "$(dirname "$dest")"
  echo "download $1"
  curl -fsSL -g --proto =https --proto-redir =https --max-filesize 60000000 -o "$dest.part" "$3"
  sum="$(shasum -a 256 "$dest.part" | cut -d' ' -f1)"
  if [[ "$sum" != "$2" ]]; then
    rm -f "$dest.part"
    echo "SHA-256 mismatch for $1: got $sum, want $2" >&2
    exit 1
  fi
  chmod 644 "$dest.part"
  mv "$dest.part" "$dest"
}

echo "== downloads (verified by SHA-256)"
W=https://upload.wikimedia.org/wikipedia/commons
fetch wikimedia/jeep_gps_samsung.jpg 28431b43977a377ad04c11b3eff9d118dbe9e07da581e43b1a02583f7b34a3a2 "$W/7/73/Jeep_Patriot_St._Eustache_Public_Works.jpg" "Public domain, Wikimedia Commons"
fetch wikimedia/jeep_neardup_1280.jpg c23709a95ae5f98b3efc5ab632e9fc6a5668901090be581857b31d90552a7eac "$W/thumb/7/73/Jeep_Patriot_St._Eustache_Public_Works.jpg/1280px-Jeep_Patriot_St._Eustache_Public_Works.jpg" "Public domain, Wikimedia Commons"
fetch wikimedia/jeep_neardup_960.jpg 6aa74d94e0b7144cab86cab7728d99454510a3e5aa4b073a7346d1467f27fafb "$W/thumb/7/73/Jeep_Patriot_St._Eustache_Public_Works.jpg/960px-Jeep_Patriot_St._Eustache_Public_Works.jpg" "Public domain, Wikimedia Commons"
fetch wikimedia/looters_scan_page.png 1b791b69e1116f01e03f8ed6763619eb8c5bc8acd9962c45e561f9cd7ce8fe53 "$W/c/c5/Looters_of_the_Public_Domain_400.png" "Public domain, Wikimedia Commons"
fetch wikimedia/altvater_1922.webp ecf67cca65c2ec048cb8ca7130da5f6db38ea443454645c7889c4d001a00e7fa "$W/3/30/Heinrich_Altvater_%281922_football_photograph%29.webp" "Public domain, Wikimedia Commons"
fetch wikimedia/niedecker.webp 1a4e6541f48ee48972efcc623baa4ce225a9b650a713792bf26cc889fba333a6 "$W/b/bd/Lorine_Niedecker_reading_by_river.webp" "Public domain, Wikimedia Commons"
fetch wikimedia/birds_insects_6p_scan.pdf 5f3fe85cd311fc857675c1110363188745c5a5ff305cdb7aeabc141db0fa0a78 "$W/2/2b/Birds_as_a_factor_in_controlling_insect_depredations_%28IA_birdsasfactorinc162cott%29.pdf" "Public domain (US government, Internet Archive scan)"
N=https://images-assets.nasa.gov/image
fetch nasa/ksc_sunrise_canon5d4.jpg fed568f8a3b02af6c19eb69cd1bb68beebf8f533cddd5c97abf769c81d55cbe0 "$N/KSC-20180621-PH_KLS01_0091/KSC-20180621-PH_KLS01_0091~orig.JPG" "Public domain, NASA (KSC-20180621-PH_KLS01_0091)"
fetch nasa/cernan_portrait_scan.jpg d3374aba36863b9fbcf0c96db12e9fafc80cd87147fb140b3decf85ce2abc7e1 "$N/s64-31845/s64-31845~orig.jpg" "Public domain, NASA (s64-31845)"
fetch nasa/iss_earth_nikon_d3s.jpg 6a7e66fdf00c1e7cc2cecbbc06527c8f68eadb983d72b7f4550073e8d3e6f5f0 "$N/iss030e119777/iss030e119777~orig.jpg" "Public domain, NASA (iss030e119777)"
fetch nasa/apollo11_aldrin.jpg e34e716f1dd66040e9fd89454f3a390b11ecd9619321b963b0b7631dffe32021 "$N/as11-40-5903/as11-40-5903~orig.jpg" "Public domain, NASA (as11-40-5903)"
fetch av1-avif/sdr_cosmos07296_yuv420.avif 54fe6bc2d3ce22f7c117d46ea86bb561f9e7973b6c90816c844c078b062ef3f0 "https://raw.githubusercontent.com/AOMediaCodec/av1-avif/main/testFiles/Netflix/avif/sdr_cosmos07296_cicp1-13-6_yuv420_limited_qp40.avif" "BSD-2-Clause, AOMediaCodec/av1-avif"
fetch av1-avif/tomsk_with_thumbnails.avif e1635d66a6ba59c59893a0a2f17dc4fbda89183d8f2e78919bc472091a9de6e8 "https://raw.githubusercontent.com/AOMediaCodec/av1-avif/main/testFiles/Microsoft/Tomsk_with_thumbnails.avif" "BSD-2-Clause, AOMediaCodec/av1-avif"
fetch libheif/example.heic 7f8b363e4936c0666a25f64f3a92fda10bd8e5453be4592530b65a55dd98f3f2 "https://raw.githubusercontent.com/strukturag/libheif/master/examples/example.heic" "MIT, strukturag/libheif examples"
fetch libheif/with-alpha-512x512.heic dac399d3bf1019baaf5f88eef8b277087d0643e735db947c42355237bb9d0221 "https://raw.githubusercontent.com/strukturag/libheif/master/tests/data/with-alpha-512x512.heic" "LGPL-3.0, strukturag/libheif test data"
fetch libjxl/bicycles.jxl 8ef03ccccb45bdb5f3d37c9a4c392f745e3e4ad7f4ffc2cbc1e1ba68487a75a6 "https://raw.githubusercontent.com/libjxl/conformance/master/testcases/bicycles/input.jxl" "BSD-3-Clause, libjxl/conformance"
fetch libjxl/lz77_flower.jxl 41046f0de4dd36177aefa9b53fe6c3cd35a8e2c215a8d41ca89a6a9bc7f27541 "https://raw.githubusercontent.com/libjxl/conformance/master/testcases/lz77_flower/input.jxl" "BSD-3-Clause, libjxl/conformance"
T=https://gitlab.com/libtiff/libtiff/-/raw/master/test/images
fetch libtiff/rgb-3c-8b.tiff 21a751d4d6cad3903e4833db726c1b645fc88a1161efffcabaf9ce9c8c8f7084 "$T/rgb-3c-8b.tiff" "libtiff license (BSD-style)"
fetch libtiff/quad-lzw-compat.tiff 081118d951224d9909b105bb75f9667fd817e7b95122d141e91b43604dacd78b "$T/quad-lzw-compat.tiff" "libtiff license (BSD-style)"
fetch libtiff/custom_dir_EXIF_GPS.tiff 70bbe67a6d1db0e562690505578ef798f61969b8c609c8886bd8545b4f9c1126 "$T/custom_dir_EXIF_GPS.tiff" "libtiff license (BSD-style)"
fetch raw-pixls/iphone8_16bit.dng 75cc053e427c3ca2dfa8526dc6c9c77fdb265bc5d005af1fd408b5084250a9fc "https://raw.pixls.us/getfile.php/2835/nice/Apple%20-%20iPhone%208%20-%2016bit%20(4%3A3).dng" "CC0, raw.pixls.us"
fetch raw-pixls/canon_eos7d_sraw2.cr2 3789b1ba5d880613104637c40a06619cd9f3b54b0cf62d2d95b9f9e885edcf6e "https://raw.pixls.us/getfile.php/129/nice/Canon%20-%20EOS%207D%20-%20sRAW2%20(sRAW)%20(3%3A2).CR2" "CC0, raw.pixls.us"
fetch blender/sintel_trailer-480p.mp4 b670602fa00934ca27c4351bb0efe7ea7a07fae57284e44226025eeed7c51254 "https://download.blender.org/durian/trailer/sintel_trailer-480p.mp4" "CC BY 3.0, (c) Blender Foundation, durian.blender.org"
fetch irs/fw4_text_form.pdf 92444d8856ce55d9e25dca8b6d1420634fc68b11e1ab1f760916ea29ddd312b2 "https://www.irs.gov/pub/irs-prior/fw4--2026.pdf" "Public domain (US government work), Form W-4 (2026), the immutable prior-year archive"
fetch ocrmypdf/c03-29_scanned_page.pdf c2ff83af7d028c95209cc7eebdf80fd5bb4cd292973ed6601e4bab7d1929f201 "https://raw.githubusercontent.com/ocrmypdf/OCRmyPDF/main/tests/resources/c03-29.pdf" "Public domain (OCRmyPDF REUSE.toml)"
fetch ocrmypdf/multipage_scanned.pdf 07987c44650938fa8dcf08c0937691712fdd800669b4607c2c7e3fee21cb1f80 "https://raw.githubusercontent.com/ocrmypdf/OCRmyPDF/main/tests/resources/multipage.pdf" "Public domain (OCRmyPDF REUSE.toml)"
fetch qpdf/aes256_user-view_owner-master.pdf 96b9262bfacf1358c7a68ab46c11563677e858888950237fdac8f3a227210edf "https://raw.githubusercontent.com/qpdf/qpdf/main/qpdf/qtest/qpdf/enc-XI-R6%2CV5%2CU%3Dview%2CO%3Dmaster.pdf" "Apache-2.0, qpdf test data"
fetch qpdf/encrypted-40-bit-R3.pdf 221b17165d2c807500165c7890f6f8f355b6cf62ecdb430d9bae71cec17b8369 "https://raw.githubusercontent.com/qpdf/qpdf/main/qpdf/qtest/qpdf/encrypted-40-bit-R3.pdf" "Apache-2.0, qpdf test data"
P=https://raw.githubusercontent.com/apache/poi/trunk/test-data/document
fetch apache-poi/SampleDoc.docx ea2c517bd7be4628887eb97f630334b93b894f4522d2c0adae263e602d76df92 "$P/SampleDoc.docx" "Apache-2.0, Apache POI test data"
fetch apache-poi/heading123.docx dac67500b907811030ab2bdd5b1c65cda97a15651d6ec0d33592ef70d34a5550 "$P/heading123.docx" "Apache-2.0, Apache POI test data"
fetch apache-poi/VariousPictures.docx c1eecbca7de9f99e21c677e1d5b045eaa1d5a442eff4c82f0cbe9af93726a070 "$P/VariousPictures.docx" "Apache-2.0, Apache POI test data"

SINTEL="$SRC/blender/sintel_trailer-480p.mp4"
JEEP="$SRC/wikimedia/jeep_gps_samsung.jpg"
KSC="$SRC/nasa/ksc_sunrise_canon5d4.jpg"
ISS="$SRC/nasa/iss_earth_nikon_d3s.jpg"
CERNAN="$SRC/nasa/cernan_portrait_scan.jpg"
ALDRIN="$SRC/nasa/apollo11_aldrin.jpg"

# phone <out.jpg> <source image> <"YYYY:MM:DD HH:MM:SS"> <lat> <lon>: a 12 MP phone shot with camera EXIF.
phone() {
  ff -i "$2" -vf "scale=4032:3024:force_original_aspect_ratio=increase,crop=4032:3024" -q:v 3 "$1"
  tag -Make=Apple -Model="iPhone 13" -Software=17.5.1 -LensModel="iPhone 13 back camera 5.1mm f/1.6" \
    "-DateTimeOriginal=$3" "-CreateDate=$3" -GPSLatitude="${4#-}" -GPSLatitudeRef="$([[ $4 == -* ]] && echo S || echo N)" \
    -GPSLongitude="${5#-}" -GPSLongitudeRef="$([[ $5 == -* ]] && echo W || echo E)" "$1"
}

echo "== photos/formats"
D="$OUT/photos/formats"
mkdir -p "$D"
cp "$JEEP" "$D/jpeg_phone_samsung_gps.jpg"
note photos/formats/jpeg_phone_samsung_gps.jpg "Optimize, Privacy" "real Samsung phone JPEG with GPS: compresses smaller; Privacy finds and strips GPS"
cp "$KSC" "$D/jpeg_dslr_canon_30mp.jpg"
note photos/formats/jpeg_dslr_canon_30mp.jpg "Optimize" "real 30 MP Canon 5D IV JPEG (17.8 MB, portrait): compresses smaller, stays 4480x6720"
ff -i "$KSC" -vf scale=5600:8400:flags=lanczos -q:v 2 "$D/jpeg_huge_47mp.jpg"
note photos/formats/jpeg_huge_47mp.jpg "Optimize, Resize" "47 MP (5600x8400): processes without running out of memory; Resize scales it down"
ff -i "$JEEP" -vf scale=16:12 "$D/jpeg_tiny_16x12.jpg"
note photos/formats/jpeg_tiny_16x12.jpg "Optimize" "tiny 16x12: processes; output may not be smaller (no error, no upscale)"
sips -m "/System/Library/ColorSync/Profiles/Generic CMYK Profile.icc" "$SRC/wikimedia/jeep_neardup_1280.jpg" --out "$D/jpeg_cmyk.jpg" >/dev/null
note photos/formats/jpeg_cmyk.jpg "Optimize, Convert" "CMYK JPEG (4 components): decodes; output colours are not inverted"
jpegtran -progressive -copy all -outfile "$D/jpeg_progressive.jpg" "$SRC/wikimedia/jeep_neardup_1280.jpg"
note photos/formats/jpeg_progressive.jpg "Optimize" "progressive JPEG: decodes and compresses"
ff -i "$ALDRIN" -vf "scale=1600:-2,format=gray" -q:v 3 "$D/jpeg_grayscale.jpg"
note photos/formats/jpeg_grayscale.jpg "Optimize, Convert" "grayscale JPEG: decodes; output stays grayscale"
cp "$SRC/wikimedia/looters_scan_page.png" "$D/png_gray_scan.png"
note photos/formats/png_gray_scan.png "Optimize (oxipng), OCR image" "8-bit grayscale scanned page: lossless PNG output not larger; OCR reads its text"
ff -i "$ISS" -vf scale=1600:-2 "$D/png_rgb_photo.png"
note photos/formats/png_rgb_photo.png "Optimize, Convert" "photo saved as PNG (big): converting to JPEG/WebP saves a lot"
ff -f lavfi -i "gradients=s=1200x800:c0=0x10D87A@1:c1=0x1060ff@0:n=2:seed=7" -frames:v 1 -pix_fmt rgba "$D/png_alpha.png"
note photos/formats/png_alpha.png "Optimize, Convert" "PNG with an alpha gradient: transparency survives PNG/WebP output; JPEG output gets a flat background"
ff -i "$ISS" -vf scale=1200:-2,format=rgb48be "$D/png_16bit.png"
note photos/formats/png_16bit.png "Optimize, Convert" "16-bit-per-channel PNG: decodes; output is valid"
ff -i "$JEEP" -vf "scale=800:-2,split[a][b];[a]palettegen=max_colors=64[p];[b][p]paletteuse" "$D/png_palette_64.png"
note photos/formats/png_palette_64.png "Optimize" "8-bit palette PNG: stays valid, not larger"
cp "$SRC/wikimedia/altvater_1922.webp" "$D/webp_lossy_altvater.webp"
note photos/formats/webp_lossy_altvater.webp "Optimize, Convert" "real lossy WebP: decodes and converts"
cp "$SRC/wikimedia/niedecker.webp" "$D/webp_lossy_niedecker.webp"
note photos/formats/webp_lossy_niedecker.webp "Optimize, Convert" "real lossy WebP, second sample"
cwebp -quiet -lossless "$D/png_palette_64.png" -o "$D/webp_lossless.webp"
note photos/formats/webp_lossless.webp "Optimize, Convert" "lossless WebP: decodes"
cwebp -quiet -q 80 "$D/png_alpha.png" -o "$D/webp_alpha.webp"
note photos/formats/webp_alpha.webp "Optimize, Convert" "WebP with alpha: transparency survives WebP/PNG output"
ff -ss 24 -i "$SINTEL" -t 2 -vf "fps=8,scale=480:-2" "$WORK/anim_%02d.png"
img2webp -loop 0 -d 125 -lossy -q 70 "$WORK"/anim_*.png -o "$D/webp_animated.webp" >/dev/null 2>&1
note photos/formats/webp_animated.webp "Optimize, Convert, Duplicates" "animated WebP (16 frames): either kept animated or the first frame is used, never an error"
cp "$SRC/av1-avif/sdr_cosmos07296_yuv420.avif" "$D/avif_netflix_420.avif"
note photos/formats/avif_netflix_420.avif "Optimize, Convert" "real AVIF 4:2:0: decodes and converts"
cp "$SRC/av1-avif/tomsk_with_thumbnails.avif" "$D/avif_with_thumbnails.avif"
note photos/formats/avif_with_thumbnails.avif "Optimize, Convert" "AVIF with thumbnail items: the primary image is used"
sips -s format avif "$SRC/wikimedia/jeep_neardup_1280.jpg" --out "$D/avif_apple.avif" >/dev/null
note photos/formats/avif_apple.avif "Optimize, Convert" "AVIF written by macOS ImageIO: decodes"
cp "$SRC/libheif/example.heic" "$D/heic_libheif_example.heic"
note photos/formats/heic_libheif_example.heic "Optimize, Convert, Privacy" "multi-image HEIF: converts the primary image to JPEG"
cp "$SRC/libheif/with-alpha-512x512.heic" "$D/heic_alpha.heic"
note photos/formats/heic_alpha.heic "Convert" "HEIC with alpha: converts; PNG/WebP keep transparency"
sips -s format heic -s formatOptions 70 "$KSC" --resampleHeightWidthMax 4032 --out "$D/heic_iphone_like.heic" >/dev/null
note photos/formats/heic_iphone_like.heic "Optimize, Convert" "12 MP HEIC as an iPhone saves it: converts to JPEG"
ff -i "$ALDRIN" -vf "scale=640:-2,split[a][b];[a]palettegen[p];[b][p]paletteuse" "$D/gif_static.gif"
note photos/formats/gif_static.gif "Duplicates, Convert" "static GIF: scanned by Duplicates; the Optimize picker does not list .gif"
ff -ss 30 -i "$SINTEL" -t 2 -vf "fps=10,scale=320:-2,split[a][b];[a]palettegen[p];[b][p]paletteuse" -loop 0 "$D/gif_animated.gif"
note photos/formats/gif_animated.gif "Duplicates" "animated GIF (20 frames): scanned, never an error"
cp "$SRC/libjxl/bicycles.jxl" "$D/jxl_bicycles.jxl"
note photos/formats/jxl_bicycles.jxl "Convert, thumbnails" "JPEG XL: decodes for thumbnails and Convert (no JXL output)"
cp "$SRC/libjxl/lz77_flower.jxl" "$D/jxl_flower.jxl"
note photos/formats/jxl_flower.jxl "Convert, thumbnails" "JPEG XL, second sample"
cp "$SRC/libtiff/rgb-3c-8b.tiff" "$D/tiff_rgb_uncompressed.tiff"
note photos/formats/tiff_rgb_uncompressed.tiff "Optimize, Convert" "uncompressed RGB TIFF: converts to JPEG/WebP"
cp "$SRC/libtiff/quad-lzw-compat.tiff" "$D/tiff_lzw.tiff"
note photos/formats/tiff_lzw.tiff "Optimize, Convert" "LZW TIFF: decodes"
ff -i "$CERNAN" -vf scale=1200:-2,format=rgb48le "$D/tiff_16bit_scan.tif"
note photos/formats/tiff_16bit_scan.tif "Convert, Duplicates" "16-bit TIFF with the short .tif extension: decodes; must be selectable in the file picker"
ff -i "$JEEP" -vf scale=1024:-2 -pix_fmt bgr24 "$D/bmp_24bit.bmp"
note photos/formats/bmp_24bit.bmp "Optimize, Convert" "24-bit BMP: converts to JPEG/PNG much smaller"
cp "$SRC/raw-pixls/iphone8_16bit.dng" "$D/raw_iphone8.dng"
note photos/formats/raw_iphone8.dng "all image tools" "RAW (DNG) is not a supported format: not listed by scans, not offered by pickers, never an error"
cp "$SRC/raw-pixls/canon_eos7d_sraw2.cr2" "$D/raw_canon_7d.cr2"
note photos/formats/raw_canon_7d.cr2 "all image tools" "RAW (CR2): same as the DNG, ignored without an error"

echo "== photos/orientation"
D="$OUT/photos/orientation"
mkdir -p "$D"
# A landscape 640x480 frame: with tags 5-8 a correct viewer shows it as 480x640 portrait.
ff -i "$ALDRIN" -vf "scale=640:480" -q:v 3 "$WORK/orient.jpg"
for o in 1 2 3 4 5 6 7 8; do
  cp "$WORK/orient.jpg" "$D/orientation_$o.jpg"
  tag -Orientation#=$o "$D/orientation_$o.jpg"
  if ((o >= 5)); then shown=480x640; else shown=640x480; fi
  note "photos/orientation/orientation_$o.jpg" "Optimize, Convert, Resize" "EXIF Orientation=$o on 640x480 pixels; every output must still display as $shown"
done

echo "== photos/privacy"
D="$OUT/photos/privacy"
mkdir -p "$D"
ff -i "$KSC" -vf scale=-2:2000 -q:v 3 "$D/gps_device_date_author.jpg"
tag -Make=Apple -Model="iPhone 15 Pro" -SerialNumber=F2LXK0QJN72 -LensModel="iPhone 15 Pro back triple camera 6.765mm f/1.78" \
  "-DateTimeOriginal=2024:07:14 19:32:10" -OffsetTimeOriginal=+02:00 -GPSLatitude=40.416775 -GPSLatitudeRef=N \
  -GPSLongitude=3.703790 -GPSLongitudeRef=W -GPSAltitude=650 -Artist="Ana García" -Copyright="© Ana García" \
  -XMP-dc:Creator="Ana García" -IPTC:By-line="Ana García" -IPTC:City=Madrid "$D/gps_device_date_author.jpg"
note photos/privacy/gps_device_date_author.jpg "Privacy" "GPS (Madrid), device, serial, date and author in EXIF, XMP and IPTC: each category is found; stripping GPS leaves no GPS tag in any block"
sips -s format heic "$D/gps_device_date_author.jpg" --out "$D/gps_iphone.heic" >/dev/null
tag -Make=Apple -Model="iPhone 15 Pro" "-DateTimeOriginal=2024:08:02 11:05:43" -GPSLatitude=41.387 -GPSLatitudeRef=N -GPSLongitude=2.170 -GPSLongitudeRef=E "$D/gps_iphone.heic"
note photos/privacy/gps_iphone.heic "Privacy" "HEIC with GPS (Barcelona) and device: found and stripped"
ff -i "$SRC/wikimedia/jeep_neardup_960.jpg" "$D/gps_author.png"
tag -GPSLatitude=48.8584 -GPSLatitudeRef=N -GPSLongitude=2.2945 -GPSLongitudeRef=E -Artist="Luis Pérez" "$D/gps_author.png"
note photos/privacy/gps_author.png "Privacy" "PNG with an eXIf GPS and author: found and stripped"
cwebp -quiet -q 80 "$SRC/wikimedia/jeep_neardup_960.jpg" -o "$D/gps.webp"
tag -GPSLatitude=51.5007 -GPSLatitudeRef=N -GPSLongitude=0.1246 -GPSLongitudeRef=W "$D/gps.webp"
note photos/privacy/gps.webp "Privacy" "WebP with GPS: found and stripped"
cp "$SRC/libtiff/custom_dir_EXIF_GPS.tiff" "$D/gps_exif.tiff"
note photos/privacy/gps_exif.tiff "Privacy (picker)" "TIFF with EXIF+GPS IFDs: Privacy does not offer TIFF today, never an error"
ff -i "$JEEP" -vf scale=1600:-2 -q:v 3 -map_metadata -1 "$D/clean_no_metadata.jpg"
note photos/privacy/clean_no_metadata.jpg "Privacy" "no metadata at all: reported clean, nothing to strip"
ff -i "$JEEP" -vf scale=1600:-2 -q:v 3 -map_metadata -1 "$D/date_only.jpg"
tag "-DateTimeOriginal=2023:12:24 21:00:00" "$D/date_only.jpg"
note photos/privacy/date_only.jpg "Privacy" "only a capture date: date found, no GPS"
ff -i "$SINTEL" -t 4 -c:v libx264 -crf 26 -c:a aac -metadata location="+40.4168-003.7038/" "$D/video_gps_android.mp4"
note photos/privacy/video_gps_android.mp4 "Video privacy" "MP4 with a location (©xyz) atom: the Video privacy modes remove it"
ff -i "$SINTEL" -t 4 -c:v libx264 -crf 26 -c:a aac -movflags use_metadata_tags \
  -metadata "com.apple.quicktime.location.ISO6709=+40.4168-003.7038+650.000/" -metadata com.apple.quicktime.make=Apple \
  -metadata "com.apple.quicktime.model=iPhone 15 Pro" -metadata com.apple.quicktime.creationdate=2024-07-14T19:32:10+0200 "$D/video_gps_iphone.mov"
note photos/privacy/video_gps_iphone.mov "Video privacy" "MOV with Apple Keys location, make, model and date: the Video privacy modes remove the location"

echo "== photos/screenshots"
D="$OUT/photos/screenshots"
mkdir -p "$D"
# shot <out.png> <WxH>: a flat UI-like picture (window chrome, sidebar, cards), never the real screen.
shot() {
  local w="${2%x*}" h="${2#*x}"
  ff -f lavfi -i "color=c=0xf0f3f6:s=$2" -frames:v 1 -vf "drawbox=x=0:y=0:w=$w:h=$((h / 18)):c=0x1d1f21:t=fill,drawbox=x=0:y=$((h / 18)):w=$((w / 5)):h=$h:c=0x0c0f0e:t=fill,drawbox=x=$((w / 4)):y=$((h / 8)):w=$((w / 3)):h=$((h / 4)):c=white:t=fill,drawbox=x=$((w * 5 / 8)):y=$((h / 8)):w=$((w / 3)):h=$((h / 4)):c=white:t=fill,drawbox=x=$((w / 4)):y=$((h / 2)):w=$((w * 2 / 3)):h=$((h / 12)):c=0x10D87A:t=fill,drawgrid=x=$((w / 4)):y=$((h * 2 / 3)):w=$((w / 12)):h=$((h / 40)):c=0xd0d4d8" "$1"
}
shot "$D/Captura de pantalla 2024-03-01 a las 10.15.32.png" 2560x1600
note "photos/screenshots/Captura de pantalla 2024-03-01 a las 10.15.32.png" "Optimize" "macOS screenshot 2560x1600: compresses losslessly; JPEG output shows the screenshot warning"
shot "$D/Screenshot 2024-05-02 at 09.41.10.png" 1920x1080
note "photos/screenshots/Screenshot 2024-05-02 at 09.41.10.png" "Optimize" "1920x1080 screenshot: JPEG output warns it is a screenshot"
shot "$D/IMG_4821.PNG" 1170x2532
note photos/screenshots/IMG_4821.PNG "Optimize" "iPhone screenshot (upper-case .PNG): accepted, compresses"

echo "== photos/edge"
D="$OUT/photos/edge"
mkdir -p "$D"
: >"$D/empty_0_bytes.jpg"
note photos/edge/empty_0_bytes.jpg "all image tools" "0-byte file: a clear per-file error, the batch goes on"
head -c 60000 "$SRC/wikimedia/jeep_neardup_1280.jpg" >"$D/truncated.jpg"
note photos/edge/truncated.jpg "all image tools" "JPEG cut at 60 KB: a clear error or a partial decode, never a crash"
cp "$SRC/wikimedia/looters_scan_page.png" "$D/png_named_as.jpg"
note photos/edge/png_named_as.jpg "Optimize, Duplicates" "a PNG with a .jpg extension: handled by content, not by name"
printf 'this is not an image\n' >"$D/text_named_as.png"
note photos/edge/text_named_as.png "all image tools" "text with a .png extension: a clear error"
cp "$SRC/wikimedia/jeep_neardup_960.jpg" "$D/solo lectura.jpg"
chmod 444 "$D/solo lectura.jpg"
note "photos/edge/solo lectura.jpg" "Optimize, Privacy" "read-only file: outputs are new files beside it; the original is untouched"
cp "$SRC/wikimedia/jeep_neardup_960.jpg" "$D/Ñandú café 🌊 – año nuevo.jpg"
note "photos/edge/Ñandú café 🌊 – año nuevo.jpg" "all image tools" "accents, emoji, en dash and spaces in the name: processed; output name keeps them"

echo "== free-up-space (the family library Duplicates scans)"
F="$OUT/free-up-space"
mkdir -p "$F/Fotos 2023/Verano" "$F/Fotos 2019" "$F/Backup móvil/DCIM/100APPLE" "$F/Descargas" "$F/Viaje.2024" \
  "$F/WhatsApp Images" "$F/Escaneos" "$F/Ráfaga" "$F/Vídeos" \
  "$F/Fotos.photoslibrary/originals/0" "$F/Fotos.photoslibrary/resources/derivatives" "$F/Catálogo.lrlibrary/Previews"
phone "$F/Fotos 2023/Verano/IMG_0001.jpg" "$KSC" "2023:08:12 07:41:03" 28.5729 -80.6490
phone "$F/Viaje.2024/playa 🌊 atardecer.jpg" "$ISS" "2024:03:30 20:11:45" 36.7213 -4.4214
phone "$WORK/aldrin.jpg" "$ALDRIN" "2024:01:01 00:12:09" 43.2630 -2.9350
sips -s format heic "$WORK/aldrin.jpg" --out "$F/Viaje.2024/Ñandú año nuevo.heic" >/dev/null
ff -i "$CERNAN" -vf scale=1700:-2,format=gray "$F/Escaneos/abuelo 1964 (solo lectura).png"
# Exact copies, under other names and folders (4 groups, 9 files).
cp "$F/Fotos 2023/Verano/IMG_0001.jpg" "$F/Fotos 2023/Verano/IMG_0001 copia.jpg"
cp "$F/Fotos 2023/Verano/IMG_0001.jpg" "$F/Backup móvil/DCIM/100APPLE/IMG_0001.JPG"
cp "$F/Viaje.2024/playa 🌊 atardecer.jpg" "$F/Descargas/foto (1).jpg"
cp "$F/Viaje.2024/Ñandú año nuevo.heic" "$F/Backup móvil/DCIM/100APPLE/IMG_0002.HEIC"
cp "$F/Escaneos/abuelo 1964 (solo lectura).png" "$F/Descargas/escaneo abuelo.png"
chmod 444 "$F/Escaneos/abuelo 1964 (solo lectura).png"
note "free-up-space/Fotos 2023/Verano/IMG_0001.jpg" "Duplicates exact" "group of 3 with 'IMG_0001 copia.jpg' and 'Backup móvil/DCIM/100APPLE/IMG_0001.JPG'"
note "free-up-space/Viaje.2024/playa 🌊 atardecer.jpg" "Duplicates exact" "group of 2 with 'Descargas/foto (1).jpg' (emoji name, dotted folder)"
note "free-up-space/Viaje.2024/Ñandú año nuevo.heic" "Duplicates exact" "HEIC group of 2 with 'Backup móvil/DCIM/100APPLE/IMG_0002.HEIC'"
note "free-up-space/Escaneos/abuelo 1964 (solo lectura).png" "Duplicates exact, delete" "read-only, group of 2 with 'Descargas/escaneo abuelo.png'; moving it to the Trash works or fails with a clear message"
# Near duplicates (Similar mode only): the Samsung original, a WhatsApp re-encode, a thumbnail, a crop.
cp "$JEEP" "$F/Fotos 2019/IMG_20190612_103512.jpg"
ff -i "$JEEP" -vf scale=1600:-2 -q:v 9 -map_metadata -1 "$F/WhatsApp Images/IMG-20190612-WA0003.jpg"
cp "$SRC/wikimedia/jeep_neardup_960.jpg" "$F/Fotos 2019/miniatura.jpg"
ff -i "$JEEP" -vf "crop=iw*0.97:ih*0.97:iw*0.015:ih*0.015" -q:v 3 "$F/Fotos 2019/recorte.jpg"
note "free-up-space/Fotos 2019/IMG_20190612_103512.jpg" "Duplicates similar" "similar group of 4 with the WhatsApp re-encode, 'miniatura.jpg' and 'recorte.jpg'; not grouped in Exact mode"
# A burst: five frames a few pixels and a touch of exposure apart.
ff -ss 34 -i "$SINTEL" -frames:v 1 -vf scale=1920:-2:flags=lanczos "$WORK/burst.png"
for k in 0 1 2 3 4; do
  ff -i "$WORK/burst.png" -vf "crop=iw-40:ih-24:$((k * 8)):$((k * 5)),eq=brightness=$((k * 2))/100" -q:v 3 "$F/Ráfaga/IMG_010$k.jpg"
done
note "free-up-space/Ráfaga/IMG_0100.jpg" "Duplicates similar" "burst: IMG_0100..IMG_0104 form one similar group of 5"
# Distinct photos nobody should be offered to delete.
cp "$SRC/wikimedia/altvater_1922.webp" "$F/Fotos 2019/abuelo futbol 1922.webp"
cp "$SRC/av1-avif/sdr_cosmos07296_yuv420.avif" "$F/Descargas/fondo.avif"
cp "$SRC/libtiff/quad-lzw-compat.tiff" "$F/Escaneos/plano.tiff"
ff -i "$ISS" -vf scale=1024:-2 "$F/Descargas/mapa.gif"
# Traps: empty, truncated, wrong extension, macOS AppleDouble companions from a USB stick.
: >"$F/Descargas/descarga fallida.jpg"
: >"$F/Descargas/vacío.jpg"
head -c 40000 "$F/Fotos 2019/miniatura.jpg" >"$F/Descargas/roto.jpg"
cp "$SRC/wikimedia/looters_scan_page.png" "$F/Descargas/imagen.jpg"
for n in 0001 0002; do printf '\x00\x05\x16\x07\x00\x02\x00\x00Mac OS X        \x00\x02' >"$F/Backup móvil/DCIM/100APPLE/._IMG_$n.JPG"; done
note "free-up-space/Descargas/vacío.jpg" "Duplicates" "the two 0-byte .jpg files are not offered as duplicates of each other"
note "free-up-space/Backup móvil/DCIM/100APPLE/._IMG_0001.JPG" "Duplicates" "macOS AppleDouble companions (._*) are not photos: never grouped or offered for deletion"
note "free-up-space/Descargas/roto.jpg" "Duplicates" "truncated JPEG: scanned without stopping the scan"
# Libraries another app manages: their files must never be listed (the #128 guard).
cp "$F/Fotos 2023/Verano/IMG_0001.jpg" "$F/Fotos.photoslibrary/originals/0/0A1B2C3D-IMG_0001.jpg"
cp "$F/Viaje.2024/playa 🌊 atardecer.jpg" "$F/Fotos.photoslibrary/resources/derivatives/0A1B2C3D_1_105_c.jpeg"
cp "$F/Fotos 2023/Verano/IMG_0001.jpg" "$F/Catálogo.lrlibrary/Previews/IMG_0001-preview.jpg"
printf 'SQLite format 3\x00' >"$F/Fotos.photoslibrary/database.Photos.sqlite"
note "free-up-space/Fotos.photoslibrary/originals/0/0A1B2C3D-IMG_0001.jpg" "Duplicates, delete" "inside a Photos library: never listed, never trashed, bytes unchanged"
note "free-up-space/Catálogo.lrlibrary/Previews/IMG_0001-preview.jpg" "Duplicates, delete" "inside a Lightroom library: never listed, never trashed"
# Videos: the biggest space hog. Duplicates scans images only today.
ff -stream_loop 1 -i "$SINTEL" -t 60 -vf scale=1920:-2:flags=lanczos -c:v libx264 -crf 16 -preset fast -c:a aac -b:a 192k "$F/Vídeos/boda 2023.mp4"
cp "$F/Vídeos/boda 2023.mp4" "$F/Vídeos/boda 2023 (copia).mp4"
ff -i "$SINTEL" -t 6 -vf "crop=270:480,scale=1080:1920" -c:v libx265 -tag:v hvc1 -crf 28 -c:a aac "$F/Backup móvil/DCIM/100APPLE/IMG_0003.MOV"
note "free-up-space/Vídeos/boda 2023.mp4" "Duplicates (future: free up space)" "a 1080p video and its exact copy: Duplicates ignores videos today; a free-up-space feature would offer the copy"

echo "== videos"
D="$OUT/videos"
mkdir -p "$D"
cp "$SINTEL" "$D/real_sintel_trailer_480p.mp4"
note videos/real_sintel_trailer_480p.mp4 "Video compress, trim, audio, GIF" "real H.264+AAC 854x480 52 s: every mode works"
CLIP=(-i "$SINTEL" -ss 24 -t 6)
ff "${CLIP[@]}" -vf scale=1920:-2:flags=lanczos -c:v libx264 -crf 14 -c:a aac "$D/h264_1080p.mp4"
note videos/h264_1080p.mp4 "Video compress" "H.264 1080p: compresses smaller, plays"
ff "${CLIP[@]}" -vf scale=1920:-2 -c:v libx265 -tag:v hvc1 -crf 22 -c:a aac "$D/hevc_1080p.mp4"
note videos/hevc_1080p.mp4 "Video compress" "HEVC (hvc1) 1080p: compresses to H.264 or keeps the original when that is smaller"
ff "${CLIP[@]}" -c:v libx264 -crf 18 -c:a aac "$D/h264.mov"
note videos/h264.mov "Video compress, trim" "QuickTime H.264: works"
ff "${CLIP[@]}" -vf scale=640:-2 -c:v prores_ks -profile:v 0 -c:a pcm_s16le "$D/prores_proxy.mov"
note videos/prores_proxy.mov "Video compress" "ProRes 422 Proxy + PCM: compresses far smaller"
ff "${CLIP[@]}" -c:v libvpx-vp9 -b:v 0 -crf 34 -row-mt 1 -c:a libopus "$D/vp9_opus.webm"
note videos/vp9_opus.webm "Video compress, trim, audio" "WebM VP9 + Opus: works"
ff "${CLIP[@]}" -c:v libsvtav1 -crf 40 -c:a libopus "$D/av1_opus.webm"
note videos/av1_opus.webm "Video compress" "WebM AV1 + Opus: decodes and compresses"
ff "${CLIP[@]}" -c:v libx264 -crf 20 -c:a libopus "$D/h264_opus.mkv"
note videos/h264_opus.mkv "Video compress, trim" "Matroska: works"
ff "${CLIP[@]}" -c:v mpeg4 -q:v 4 -c:a libmp3lame "$D/mpeg4_mp3.avi"
note videos/mpeg4_mp3.avi "Video compress" "AVI MPEG-4 Part 2 + MP3: compresses to MP4"
ff "${CLIP[@]}" -c:v libx264 -crf 20 -c:a aac "$D/h264.m4v"
note videos/h264.m4v "Video compress" "M4V: works"
ff "${CLIP[@]}" -vf scale=176:144 -r 15 -c:v h263 -c:a aac -ar 16000 -ac 1 "$D/h263_old_phone.3gp"
note videos/h263_old_phone.3gp "Video compress" "3GP H.263 176x144 from an old phone: works"
ff -i "$SINTEL" -ss 26 -t 8 -vf "crop=270:480,scale=1080:1920:flags=lanczos" -c:v libx265 -tag:v hvc1 -crf 24 -c:a aac \
  -movflags use_metadata_tags -metadata "com.apple.quicktime.location.ISO6709=+41.3870+002.1700+012.000/" \
  -metadata com.apple.quicktime.make=Apple -metadata "com.apple.quicktime.model=iPhone 15 Pro" "$D/phone_vertical_hevc_gps.mov"
note videos/phone_vertical_hevc_gps.mov "Video compress, privacy" "vertical 1080x1920 iPhone-style HEVC with GPS: output stays vertical; privacy smart/full remove the location"
ff -i "$SINTEL" -ss 24 -t 3 -vf scale=3840:2160:flags=lanczos -c:v libx264 -crf 18 -preset fast -c:a aac "$D/uhd_4k_3s.mp4"
note videos/uhd_4k_3s.mp4 "Video compress" "3840x2160: compresses; resolution presets scale it down"
ff -i "$SINTEL" -ss 25 -t 6 -vf "scale=1280:-2,minterpolate=fps=60:mi_mode=dup" -c:v libx264 -crf 20 -c:a aac "$D/fps60_720p.mp4"
note videos/fps60_720p.mp4 "Video compress, GIF" "60 fps: duration kept; GIF export samples it down"
ff -i "$SINTEL" -ss 30 -t 6 -an -c:v libx264 -crf 20 "$D/no_audio.mp4"
note videos/no_audio.mp4 "Video compress, audio" "no audio track: compress works; Audio mode shows a clear 'no audio' error"
ff -i "$SINTEL" -ss 35 -t 8 -vf "select='not(between(t,2,3.5))*not(between(t,5,5.6))'" -fps_mode vfr -c:v libx264 -crf 22 -c:a aac "$D/vfr.mp4"
note videos/vfr.mp4 "Video compress, trim" "variable frame rate with gaps: audio stays in sync, duration about 8 s"
ff -stream_loop 2 -i "$SINTEL" -t 150 -vf scale=426:-2 -c:v libx264 -crf 28 -c:a aac -b:a 64k "$D/long_150s_240p.mp4"
note videos/long_150s_240p.mp4 "Video trim, audio" "2.5 min low-res: trim 60-90 s gives about 30 s"
head -c 400000 "$D/h264_1080p.mp4" >"$D/corrupt_truncated.mp4"
note videos/corrupt_truncated.mp4 "Video" "MP4 cut short (no moov): a clear error, no hang"
: >"$D/empty_0_bytes.mov"
note videos/empty_0_bytes.mov "Video" "0-byte video: a clear error"

echo "== audio"
D="$OUT/audio"
mkdir -p "$D"
A=(-i "$SINTEL" -ss 10 -t 20 -vn)
ff "${A[@]}" -c:a libmp3lame -b:a 192k "$D/sintel_20s.mp3"
ff "${A[@]}" -c:a aac -b:a 160k "$D/sintel_20s.m4a"
ff "${A[@]}" -c:a pcm_s16le "$D/sintel_20s.wav"
ff "${A[@]}" -c:a flac "$D/sintel_20s.flac"
for e in mp3 m4a wav flac; do note "audio/sintel_20s.$e" "future: audio convert" "20 s stereo $e from the Sintel trailer"; done

echo "== documents"
D="$OUT/documents/pdf"
mkdir -p "$D"
cp "$SRC/irs/fw4_text_form.pdf" "$D/irs_w4_form.pdf"
note documents/pdf/irs_w4_form.pdf "PDF optimize, merge, organize, sign, protect" "real 5-page text PDF with AcroForm fields: every mode gives a valid PDF; form fields survive optimize"
for i in $(seq 1 12); do
  printf 'Informe trimestral - pagina %d\n\nRV-PAGE-%d-MARKER\n\n' "$i" "$i"
  for _ in $(seq 1 30); do printf 'Linea de texto de relleno para la pagina %d del informe.\n' "$i"; done
  printf '\f'
done >"$WORK/report.txt"
cupsfilter -m application/pdf "$WORK/report.txt" >"$D/report_12_pages.pdf" 2>/dev/null
note documents/pdf/report_12_pages.pdf "PDF split, organize, merge" "12-page text PDF; page N holds RV-PAGE-N-MARKER: split 4-6 gives exactly markers 4, 5, 6"
cp "$SRC/ocrmypdf/c03-29_scanned_page.pdf" "$D/scanned_image_only_1p.pdf"
note documents/pdf/scanned_image_only_1p.pdf "OCR" "image-only scan, no text: OCR makes it searchable"
sips -s format pdf "$SRC/wikimedia/looters_scan_page.png" --out "$WORK/scan1.pdf" >/dev/null
sips -s format pdf "$OUT/photos/formats/jpeg_grayscale.jpg" --out "$WORK/scan2.pdf" >/dev/null
qpdf --empty --pages "$WORK/scan1.pdf" "$D/scanned_image_only_1p.pdf" "$WORK/scan2.pdf" -- "$D/scanned_image_only_3p.pdf"
note documents/pdf/scanned_image_only_3p.pdf "OCR, PDF to images" "3 image-only pages: OCR adds text to the two text pages; PDF to images gives 3 JPEGs"
cp "$SRC/ocrmypdf/multipage_scanned.pdf" "$D/scanned_with_ocr_layer_6p.pdf"
note documents/pdf/scanned_with_ocr_layer_6p.pdf "OCR, merge" "6 scanned pages that already have text: OCR skips or redoes them without duplicating text"
cp "$SRC/wikimedia/birds_insects_6p_scan.pdf" "$D/birds_6p_scan.pdf"
note documents/pdf/birds_6p_scan.pdf "PDF optimize, merge" "6-page Internet Archive scan: optimize keeps 6 pages"
for img in "$KSC" "$ISS" "$ALDRIN" "$CERNAN" "$JEEP"; do sips -s format pdf "$img" --out "$WORK/heavy_$(basename "$img" .jpg).pdf" >/dev/null; done
qpdf --empty --pages "$WORK"/heavy_*.pdf -- "$D/photo_album_image_heavy.pdf"
note documents/pdf/photo_album_image_heavy.pdf "PDF optimize" "5 full-resolution photos (17 MB): with Compress images on it gets much smaller and keeps 5 pages; streams alone barely change it"
cp "$SRC/qpdf/aes256_user-view_owner-master.pdf" "$D/encrypted_aes256_password-view.pdf"
note documents/pdf/encrypted_aes256_password-view.pdf "PDF password" "AES-256, user password 'view': unlock with 'view' works; a wrong password gives a clear error"
cp "$SRC/qpdf/encrypted-40-bit-R3.pdf" "$D/encrypted_rc4_40bit_legacy.pdf"
note documents/pdf/encrypted_rc4_40bit_legacy.pdf "PDF tools" "legacy RC4-40 encryption: a clear message, never a crash"
qpdf --encrypt revault revault-owner 256 -- "$D/report_12_pages.pdf" "$D/protected_password-revault.pdf"
note documents/pdf/protected_password-revault.pdf "PDF password" "AES-256, password 'revault': remove password gives an unencrypted 12-page PDF"
head -c 30000 "$D/irs_w4_form.pdf" >"$D/corrupt_truncated.pdf"
note documents/pdf/corrupt_truncated.pdf "PDF tools" "PDF cut short: a clear error"
cp "$JEEP" "$D/photo_named_as.pdf"
note documents/pdf/photo_named_as.pdf "PDF tools" "a JPEG with a .pdf extension: a clear error"

D="$OUT/documents/word"
mkdir -p "$D"
cp "$SRC/apache-poi/SampleDoc.docx" "$D/sample_simple.docx"
note documents/word/sample_simple.docx "Word to PDF" "simple document: a valid PDF with its text"
cp "$SRC/apache-poi/heading123.docx" "$D/headings.docx"
note documents/word/headings.docx "Word to PDF" "heading styles: a valid PDF"
cp "$SRC/apache-poi/VariousPictures.docx" "$D/with_pictures.docx"
note documents/word/with_pictures.docx "Word to PDF" "embedded pictures: a valid PDF with images"
{
  printf '<html><head><meta charset="utf-8"></head><body><h1>Memoria anual 2024</h1>'
  for s in $(seq 1 30); do
    printf '<h2>Sección %d</h2><p>Párrafo con acentos, eñes y símbolos € %% «» para la sección %d.</p>' "$s" "$s"
    printf '<table border="1"><tr><th>Concepto</th><th>Importe</th><th>Notas</th></tr>'
    for r in 1 2 3 4 5 6; do printf '<tr><td>Partida %d.%d</td><td>%d,50 €</td><td>Revisado</td></tr>' "$s" "$r" "$((s * 100 + r))"; done
    printf '</table><p style="page-break-after: always"></p>'
  done
  printf '</body></html>'
} >"$WORK/long.html"
textutil -convert docx "$WORK/long.html" -output "$D/long_tables_30_sections.docx"
note documents/word/long_tables_30_sections.docx "Word to PDF" "30 sections, 30 tables, accents and the euro sign: a multi-page PDF with the text intact"
printf 'PK\x03\x04 not really a docx\n' >"$D/corrupt.docx"
note documents/word/corrupt.docx "Word to PDF" "a broken .docx: a clear error"

if ((BIG)); then
  echo "== big-library (5,000+ photos)"
  B="$OUT/big-library"
  mkdir -p "$B/Copias de seguridad"
  for img in "$KSC" "$ISS" "$ALDRIN" "$CERNAN" "$JEEP" "$WORK/burst.png"; do
    ff -i "$img" -vf "scale=2400:1800:force_original_aspect_ratio=increase,crop=2400:1800" "$WORK/big_src_$(basename "$img").png"
  done
  srcs=("$WORK"/big_src_*.png)
  n=1
  m=0
  # 60 months x 84 frames: each frame a different zoom, pan and hue of a real photo.
  for year in 2019 2020 2021 2022 2023; do
    for month in 01 02 03 04 05 06 07 08 09 10 11 12; do
      mkdir -p "$B/$year/$month"
      ff -loop 1 -i "${srcs[$((m % ${#srcs[@]}))]}" -frames:v 84 -start_number "$n" -q:v 5 \
        -vf "zoompan=z='1.5+0.4*sin((on+$n)/9)':x='mod((on+$n)*137,iw-iw/zoom)':y='mod((on+$n)*71,ih-ih/zoom)':d=1:s=1024x768,hue=h='(n+$n)*37'" \
        "$B/$year/$month/IMG_%05d.jpg" &
      n=$((n + 84))
      m=$((m + 1))
    done
    wait # one year (12 encoders) at a time
  done
  # 100 planted exact copies: the only exact duplicates in the set.
  find "$B" -name 'IMG_*.jpg' | sort | awk 'NR % 50 == 0' | while read -r f; do cp "$f" "$B/Copias de seguridad/copia de $(basename "$f")"; done
  note big-library "Duplicates (speed)" "5,140 photos in 60 month folders: exact mode finds exactly 100 groups; record scan and similar times"
fi

echo "== self-check"
# exact_groups <dir>: byte-identical image groups the app should report (libraries, empty and ._ files excluded).
exact_groups() {
  find "$1" \( -name '*.photoslibrary' -o -name '*.lrlibrary' \) -prune -o -type f -size +0 ! -name '._*' -print0 |
    grep -zEi '\.(jpe?g|png|webp|heic|heif|tiff?|bmp|gif|avif|jxl)$' | xargs -0 shasum -a 256 | cut -d' ' -f1 | sort | uniq -d | wc -l | tr -d ' '
}
got="$(exact_groups "$OUT/free-up-space")"
[[ "$got" == 4 ]] || { echo "self-check: free-up-space has $got exact groups, want 4" >&2; exit 1; }
if ((BIG)); then
  got="$(find "$OUT/big-library" -name '*.jpg' | wc -l | tr -d ' ')"
  [[ "$got" == 5140 ]] || { echo "self-check: big-library has $got photos, want 5140" >&2; exit 1; }
  got="$(exact_groups "$OUT/big-library")"
  [[ "$got" == 100 ]] || { echo "self-check: big-library has $got exact groups, want 100" >&2; exit 1; }
fi
for f in "$OUT/photos/privacy/gps_device_date_author.jpg" "$OUT/photos/privacy/gps_iphone.heic" "$OUT/photos/privacy/gps_author.png" "$OUT/photos/privacy/gps.webp"; do
  [[ -n "$(exiftool -s -s -s -GPSLatitude "$f")" ]] || { echo "self-check: no GPS in $f" >&2; exit 1; }
done
[[ "$(exiftool -s -s -s -ColorComponents "$OUT/photos/formats/jpeg_cmyk.jpg")" == 4 ]] || { echo "self-check: jpeg_cmyk.jpg is not CMYK" >&2; exit 1; }
[[ "$(qpdf --show-npages "$OUT/documents/pdf/report_12_pages.pdf")" == 12 ]] || { echo "self-check: report is not 12 pages" >&2; exit 1; }

echo "== manifest"
big_images=0
((BIG)) && big_images="$(find "$OUT/big-library" -name '*.jpg' | wc -l | tr -d ' ')"
jq -n --argjson big "$BIG" --argjson bigImages "$big_images" '{
  duplicates: {
    folder: "free-up-space",
    exactGroups: 4, exactFiles: 9,
    similarGroups: 6,
    skippedLibraries: 2,
    neverListed: ["Fotos.photoslibrary", "Catálogo.lrlibrary", "/._", "vacío.jpg", "descarga fallida.jpg"],
    videosListed: 0
  },
  bigLibrary: (if $big == 1 then {folder: "big-library", images: $bigImages, exactGroups: 100} else null end)
}' >"$WORK/expect.json"
(cd "$OUT" && while IFS=$'\t' read -r path feature expect; do
  if [[ -f "$path" ]]; then
    printf '%s\t%s\t%s\t%s\t%s\n' "$path" "$(stat -f%z "$path")" "$(shasum -a 256 "$path" | cut -d' ' -f1)" "$feature" "$expect"
  else
    printf '%s\t%s\t%s\t%s\t%s\n' "$path" "$(($(du -sk "$path" | cut -f1) * 1024))" "" "$feature" "$expect"
  fi
done <"$WORK/files.tsv") >"$WORK/files_full.tsv"
jq -Rn --slurpfile expect "$WORK/expect.json" --arg generated "$(date -u +%Y-%m-%dT%H:%M:%SZ)" '{
  generated: $generated,
  expect: $expect[0],
  files: [inputs | split("\t") | {path: .[0], bytes: (.[1] | tonumber), sha256: .[2], feature: .[3], expect: .[4]}]
}' <"$WORK/files_full.tsv" >"$OUT/manifest.json"
{
  printf '# ReVault test corpus\n\nGenerated %s by `scripts/make-test-corpus.sh`. Local only, never committed.\n' "$(date -u +%Y-%m-%d)"
  printf 'Run the e2e suite on it: `REVAULT_TEST_MEDIA=%s pnpm e2e`.\n\n' "$OUT"
  printf '## Scenario expectations\n\n'
  printf -- '- **Duplicates on `free-up-space/`**: Exact finds 4 groups (9 files); Similar finds 6 groups (the 4 plus a 4-photo near-duplicate set and a 5-photo burst).\n'
  printf -- '- Nothing inside `Fotos.photoslibrary` or `Catálogo.lrlibrary` is ever listed or trashed (2 libraries skipped).\n'
  printf -- '- The two 0-byte `.jpg` files and the `._*` AppleDouble companions are never offered as duplicates.\n'
  printf -- '- Videos are not scanned by Duplicates today: the 1080p `boda 2023.mp4` and its copy are not listed.\n'
  ((BIG)) && printf -- '- **Big library**: %s photos; Exact finds exactly 100 groups (the planted copies in `Copias de seguridad`).\n' "$big_images"
  printf '\n## Files\n\n| File | Bytes | Tests | Expected |\n|---|---|---|---|\n'
  jq -r '.files[] | "| `\(.path)` | \(.bytes) | \(.feature) | \(.expect) |"' "$OUT/manifest.json"
} >"$OUT/MANIFEST.md"
{
  printf '# Sources and credits\n\nEvery download is pinned by SHA-256; the script aborts on a mismatch.\n'
  printf 'Generated files derive from these or from ffmpeg test sources. The Sintel frames and audio are CC BY 3.0, (c) Blender Foundation, durian.blender.org.\n\n'
  printf '| File | SHA-256 | Source | License / credit |\n|---|---|---|---|\n'
  awk -F'\t' '{ printf "| `sources/%s` | `%s` | %s | %s |\n", $1, $2, $3, $4 }' "$WORK/sources.tsv"
} >"$OUT/SOURCES.md"
rm -rf "$WORK"
echo "done: $OUT ($(du -sh "$OUT" | cut -f1)), $(jq '.files | length' "$OUT/manifest.json") manifest entries"
