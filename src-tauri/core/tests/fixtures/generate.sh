#!/usr/bin/env bash
# Regenerates every fixture in this folder. macOS only (ImageIO via swift).
# Needs: ffmpeg (with libsvtav1), swift, python3, wrjpgcom (libjpeg-turbo), cwebp + webpmux (libwebp), qpdf, cargo.
# All metadata is fake: TestCam / Test Author / 40.4462,-3.7083.
set -euo pipefail
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Pixels: 64x48, blue with a red 16x12 block in the stored top-left corner.
ffmpeg -v error -y -f lavfi -i "color=c=0x3060a0:s=64x48,drawbox=x=0:y=0:w=16:h=12:color=red:t=fill" \
  -frames:v 1 "$tmp/base.png"
ffmpeg -v error -y -f lavfi -i "color=c=0x3060a0@0.5:s=64x48,format=rgba,drawbox=x=0:y=0:w=16:h=12:color=red:t=fill" \
  -frames:v 1 -pix_fmt rgba "$tmp/alpha.png"

# AVIF from a non-Apple encoder (SVT-AV1 through ffmpeg's avif muxer): the OS
# decoder must read files it did not write. SVT_LOG=1 keeps only its errors.
SVT_LOG=1 ffmpeg -v error -y -i "$tmp/base.png" -frames:v 1 -c:v libsvtav1 -pix_fmt yuv420p photo_svtav1.avif

# CMYK JPEG as Photoshop and ImageIO write it: inverted Adobe CMYK + a CMYK ICC profile.
sips -s format jpeg -m "/System/Library/ColorSync/Profiles/Generic CMYK Profile.icc" "$tmp/base.png" --out cmyk_generic.jpg >/dev/null

# Exif/GPS/IPTC/XMP as ImageIO (iPhone, Photos) writes them.
swift imageio.swift "$tmp/base.png" .

# What ImageIO will not write: it folds exif:GPS* from XMP into the Exif GPS IFD
# for JPEG, and puts PNG comments in XMP. Lightroom and DJI drones keep GPS in
# XMP; plenty of tools write PNG tEXt. Patch those in, and pull the Exif/XMP
# blobs for the WebP.
python3 - "$tmp" <<'EOF'
import struct, sys, zlib
tmp = sys.argv[1]
XMP_NS = b"http://ns.adobe.com/xap/1.0/\x00"
RDF = '<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">%s</rdf:RDF></x:xmpmeta>'
PACKET = '<?xpacket begin="﻿" id="W5M0MpCehiHzreSzNTczkc9d"?>%s<?xpacket end="w"?>'
LIGHTROOM = PACKET % (RDF % (
    '<rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/"'
    ' xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" xmlns:xmp="http://ns.adobe.com/xap/1.0/"'
    ' xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:tiff="http://ns.adobe.com/tiff/1.0/">'
    '<exif:GPSLatitude>40,26.772N</exif:GPSLatitude><exif:GPSLongitude>3,42.498W</exif:GPSLongitude>'
    '<photoshop:City>Fakeville</photoshop:City><xmp:CreatorTool>TestEditor 1.0</xmp:CreatorTool>'
    '<tiff:Make>TestCam</tiff:Make><tiff:Model>TestCam One</tiff:Model><exif:LensModel>TestLens 50mm</exif:LensModel>'
    '<xmp:CreateDate>2024-05-01T12:00:00</xmp:CreateDate><photoshop:DateCreated>2024-05-01T12:00:00</photoshop:DateCreated>'
    '<exif:DateTimeOriginal>2024-05-01T12:00:00</exif:DateTimeOriginal>'
    '<dc:creator><rdf:Seq><rdf:li>Test Author</rdf:li></rdf:Seq></dc:creator></rdf:Description>'))
DRONE = PACKET % (RDF % (
    '<rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/"'
    ' xmlns:drone-dji="http://www.dji.com/drone-dji/1.0/"'
    ' exif:GPSLatitude="40,26.772N" exif:GPSLongitude="3,42.498W"'
    ' drone-dji:GpsLatitude="40.4462" drone-dji:GpsLongitude="-3.7083" drone-dji:AbsoluteAltitude="+650.00"/>'))

def set_jpeg_xmp(path, xmp):
    b = open(path, "rb").read()
    i, segs = 2, []
    while b[i + 1] != 0xDA:  # walk header segments up to SOS
        n = struct.unpack(">H", b[i + 2:i + 4])[0]
        segs.append(b[i:i + 2 + n]); i += 2 + n
    segs = [s for s in segs if not (s[1] == 0xE1 and s[4:].startswith(XMP_NS))]
    at = max(k for k, s in enumerate(segs) if s[1] in (0xE0, 0xE1)) + 1
    payload = XMP_NS + xmp.encode()
    segs.insert(at, b"\xff\xe1" + struct.pack(">H", len(payload) + 2) + payload)
    open(path, "wb").write(b[:2] + b"".join(segs) + b[i:])

def png_chunks(b):
    i = 8
    while i < len(b):
        n = struct.unpack(">I", b[i:i + 4])[0]
        yield i, b[i + 4:i + 8], b[i + 8:i + 8 + n]; i += 12 + n

set_jpeg_xmp("photo_gps_iptc.jpg", LIGHTROOM)
set_jpeg_xmp("drone_xmp_gps.jpg", DRONE)

b = open("exif_xmp_text.png", "rb").read()
idat = next(i for i, kind, _ in png_chunks(b) if kind == b"IDAT")
text = b"tEXt" + b"Comment\x00Fake comment written by TestCam"
chunk = struct.pack(">I", len(text) - 4) + text + struct.pack(">I", zlib.crc32(text))
open("exif_xmp_text.png", "wb").write(b[:idat] + chunk + b[idat:])
for _, kind, data in png_chunks(b):
    if kind == b"eXIf":
        open(tmp + "/exif.tiff", "wb").write(data)
for _, kind, data in png_chunks(open("portrait_orientation6.png", "rb").read()):
    if kind == b"eXIf":
        open(tmp + "/portrait_exif.tiff", "wb").write(data)
open(tmp + "/xmp.xml", "w").write(LIGHTROOM)
EOF

wrjpgcom -comment "Fake comment written by TestCam" photo_gps_iptc.jpg > "$tmp/com.jpg"
mv "$tmp/com.jpg" photo_gps_iptc.jpg

# Lossy WebP with alpha (VP8X + ALPH + VP8), then EXIF and XMP chunks.
cwebp -quiet -q 80 "$tmp/alpha.png" -o "$tmp/a.webp"
webpmux -set exif "$tmp/exif.tiff" "$tmp/a.webp" -o "$tmp/b.webp"
webpmux -set xmp "$tmp/xmp.xml" "$tmp/b.webp" -o alpha_exif_xmp.webp
# Lossy WebP with only an EXIF chunk carrying Orientation 6 (and Make/Model).
cwebp -quiet -q 80 "$tmp/base.png" -o "$tmp/p.webp"
webpmux -set exif "$tmp/portrait_exif.tiff" "$tmp/p.webp" -o portrait_orientation6.webp

cargo run -q -p revault-core --example make_pdf_fixture -- three_pages.pdf

# Password-protected copies of three_pages.pdf, written by qpdf (the reference
# implementation) so Unlock is tested against another tool's encryption.
# User password "user-pw", owner password "owner-pw".
qpdf --allow-weak-crypto --encrypt --user-password=user-pw --owner-password=owner-pw \
  --bits=128 --use-aes=n -- three_pages.pdf enc_rc4_128.pdf
qpdf --encrypt --user-password=user-pw --owner-password=owner-pw \
  --bits=128 --use-aes=y -- three_pages.pdf enc_aes_128.pdf
qpdf --encrypt --user-password=user-pw --owner-password=owner-pw \
  --bits=256 -- --object-streams=generate three_pages.pdf enc_aes_256_objstm.pdf
# Restrictions only: empty user password, so any reader opens it.
qpdf --allow-weak-crypto --encrypt --user-password= --owner-password=owner-pw \
  --bits=128 --use-aes=n --print=none -- three_pages.pdf enc_owner_only_rc4.pdf
# Minimal two-page Word document: one paragraph, a page break, one paragraph.
# Fixed zip timestamps, so a rerun writes the same bytes.
python3 - <<'EOF'
import zipfile
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
def para(text):
    return f"<w:p><w:r><w:t>{text}</w:t></w:r></w:p>"
parts = {
    "[Content_Types].xml": '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>',
    "_rels/.rels": '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>',
    "word/document.xml": f'<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{W}"><w:body>'
    + para("Copper lantern on page one")
    + '<w:p><w:r><w:br w:type="page"/></w:r></w:p>'
    + para("Quiet harbour on page two")
    + '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>',
}
with zipfile.ZipFile("two_pages.docx", "w", zipfile.ZIP_DEFLATED) as z:
    for name, data in parts.items():
        z.writestr(zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0)), data, zipfile.ZIP_DEFLATED)
EOF
ls -l
