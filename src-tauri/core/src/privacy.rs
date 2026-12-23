use crate::image::io::{checked_size, copy_unlocked, ext_lowercase, write_preserving_timestamps};
use crate::paths::{install_temp_output, temporary_output_path};
use exif::{In, Reader, Tag, Value};
use little_exif::filetype::FileExtension;
use little_exif::metadata::Metadata;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use tempfile::TempPath;

#[derive(Debug, Clone, Serialize)]
pub struct GpsInfo {
    pub latitude: f64,
    pub longitude: f64,
    pub altitude: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetadataResult {
    pub path: String,
    pub gps: Option<GpsInfo>,
    pub device: Option<String>,
    pub datetime: Option<String>,
    pub author: Option<String>,
    pub technical: Option<String>,
    pub has_metadata: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct StripResult {
    pub input_path: String,
    pub output_path: String,
    pub original_size: u64,
    pub stripped_size: u64,
    pub error: Option<String>,
}

impl StripResult {
    fn ok(input: &str, output: &str, original_size: u64, stripped_size: u64) -> Self {
        Self {
            input_path: input.to_string(),
            output_path: output.to_string(),
            original_size,
            stripped_size,
            error: None,
        }
    }

    fn err(input: &str, msg: String) -> Self {
        Self {
            input_path: input.to_string(),
            output_path: String::new(),
            original_size: 0,
            stripped_size: 0,
            error: Some(msg),
        }
    }
}

fn dms_to_decimal(dms: &[exif::Rational], ref_tag: Option<&str>) -> Option<f64> {
    // Phones write an empty GPS block as 0/0 rationals: no location, not NaN.
    if dms.len() < 3 || dms.iter().any(|r| r.denom == 0) {
        return None;
    }
    let deg = dms[0].to_f64();
    let min = dms[1].to_f64();
    let sec = dms[2].to_f64();
    let decimal = deg + min / 60.0 + sec / 3600.0;
    match ref_tag {
        Some("S") | Some("W") => Some(-decimal),
        _ => Some(decimal),
    }
}

fn field_as_string(exif: &exif::Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let s = field.display_value().to_string();
    let s = s.trim().trim_matches('"').to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// XPAuthor (0x9c9d), which Windows Explorer writes from file Properties as
/// NUL-terminated UTF-16LE bytes in IFD0.
fn xp_author(exif: &exif::Exif) -> Option<String> {
    let field = exif.get_field(Tag(exif::Context::Tiff, 0x9c9d), In::PRIMARY)?;
    let (Value::Byte(bytes) | Value::Undefined(bytes, _)) = &field.value else {
        return None;
    };
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    let s = String::from_utf16_lossy(&units).trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn extract_gps(exif: &exif::Exif) -> Option<GpsInfo> {
    let lat_field = exif.get_field(Tag::GPSLatitude, In::PRIMARY)?;
    let lon_field = exif.get_field(Tag::GPSLongitude, In::PRIMARY)?;

    let lat_ref = field_as_string(exif, Tag::GPSLatitudeRef);
    let lon_ref = field_as_string(exif, Tag::GPSLongitudeRef);

    let lat = match &lat_field.value {
        Value::Rational(v) => dms_to_decimal(v, lat_ref.as_deref()),
        _ => None,
    }?;
    let lon = match &lon_field.value {
        Value::Rational(v) => dms_to_decimal(v, lon_ref.as_deref()),
        _ => None,
    }?;

    let altitude = exif
        .get_field(Tag::GPSAltitude, In::PRIMARY)
        .and_then(|f| match &f.value {
            Value::Rational(v) if !v.is_empty() => {
                let alt = v[0].to_f64();
                let below = exif
                    .get_field(Tag::GPSAltitudeRef, In::PRIMARY)
                    .and_then(|r| r.value.get_uint(0))
                    .unwrap_or(0);
                Some(if below == 1 { -alt } else { alt })
            }
            _ => None,
        });

    Some(GpsInfo {
        latitude: lat,
        longitude: lon,
        altitude,
    })
}

fn extract_device(exif: &exif::Exif) -> Option<String> {
    let make = field_as_string(exif, Tag::Make);
    let model = field_as_string(exif, Tag::Model);
    match (make, model) {
        (Some(m), Some(d)) => {
            if d.starts_with(&m) {
                Some(d)
            } else {
                Some(format!("{m} {d}"))
            }
        }
        (Some(m), None) => Some(m),
        (None, Some(d)) => Some(d),
        (None, None) => None,
    }
}

fn extract_technical(exif: &exif::Exif) -> Option<String> {
    let mut parts = Vec::new();

    if let Some(f) = exif.get_field(Tag::PhotographicSensitivity, In::PRIMARY) {
        if let Some(iso) = f.value.get_uint(0) {
            parts.push(format!("ISO {iso}"));
        }
    }
    if let Some(f) = exif.get_field(Tag::FNumber, In::PRIMARY) {
        if let Value::Rational(ref v) = f.value {
            if !v.is_empty() {
                parts.push(format!("f/{:.1}", v[0].to_f64()));
            }
        }
    }
    if let Some(f) = exif.get_field(Tag::ExposureTime, In::PRIMARY) {
        if let Value::Rational(ref v) = f.value {
            if !v.is_empty() {
                let r = &v[0];
                if r.num < r.denom {
                    parts.push(format!("{}/{}s", r.num, r.denom));
                } else {
                    parts.push(format!("{}s", r.to_f64()));
                }
            }
        }
    }
    if let Some(f) = exif.get_field(Tag::FocalLength, In::PRIMARY) {
        if let Value::Rational(ref v) = f.value {
            if !v.is_empty() {
                parts.push(format!("{}mm", v[0].to_f64()));
            }
        }
    }

    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" \u{b7} "))
    }
}

fn is_gps(field: &exif::Field) -> bool {
    field.tag.context() == exif::Context::Gps
}

/// Exif read past broken IFD links (some Samsung phones end the GPS IFD with a
/// stray next-IFD offset), but only when the GPS IFD was still reached: a
/// broken pointer (e.g. IFD-typed, as in some PNG eXIf) may hide it.
fn read_exif(path: &str) -> Result<exif::Exif, exif::Error> {
    let file = fs::File::open(path)?;
    match Reader::new()
        .continue_on_error(true)
        .read_from_container(&mut BufReader::new(file))
    {
        Err(exif::Error::PartialResult(partial)) => {
            let (exif, errors) = partial.into_inner();
            match errors.into_iter().next() {
                Some(e) if !exif.fields().any(is_gps) => Err(e),
                _ => Ok(exif),
            }
        }
        result => result,
    }
}

pub fn read_metadata(path: &str) -> Result<MetadataResult, Box<dyn Error>> {
    crate::paths::validate_input_path(path, false).map_err(|e| -> Box<dyn Error> { e.into() })?;
    checked_size(path)?;

    let exif = match read_exif(path) {
        Ok(e) => Some(e),
        // Any other error means Exif may be there but unreadable; reporting
        // "no metadata" would be a false all-clear, so surface it instead.
        Err(e) if !matches!(e, exif::Error::NotFound(_)) => {
            return Err(format!("metadata could not be read, file may not be clean: {e}").into())
        }
        Err(_) if ext_lowercase(path).as_deref() == Some("png") => png_raw_profile_exif(path),
        Err(_) => None,
    };
    let exif = exif.as_ref();

    // Editors and phones may store the location only in XMP.
    let gps = match exif.and_then(extract_gps) {
        Some(gps) => Some(gps),
        None => xmp_gps(&fs::read(path)?),
    };
    let device = exif.and_then(extract_device);
    let datetime = exif.and_then(|e| field_as_string(e, Tag::DateTimeOriginal));
    let author = exif.and_then(|e| {
        field_as_string(e, Tag::Artist)
            .or_else(|| xp_author(e))
            .or_else(|| field_as_string(e, Tag::Copyright))
    });
    let technical = exif.and_then(extract_technical);
    let has_metadata = gps.is_some()
        || device.is_some()
        || datetime.is_some()
        || author.is_some()
        || technical.is_some();

    Ok(MetadataResult {
        path: path.to_string(),
        gps,
        device,
        datetime,
        author,
        technical,
        has_metadata,
    })
}

// little_exif (our selective strip) and ImageMagick store PNG Exif in a zTXt
// "Raw profile type exif" chunk, which kamadak-exif only reads from eXIf.
fn png_raw_profile_exif(path: &str) -> Option<exif::Exif> {
    let tiff = Metadata::new_from_path(Path::new(path))
        .ok()?
        .encode()
        .ok()?;
    Reader::new().read_raw(tiff).ok()
}

/// XMP GPS coordinate "DDD,MM.mmk" or "DDD,MM,SSk" (k = N/S/E/W) to degrees.
fn xmp_coord(value: &str) -> Option<f64> {
    let value = value.trim();
    let dir = value.chars().last()?;
    let parts: Vec<f64> = value[..value.len() - dir.len_utf8()]
        .split(',')
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    let deg = match parts[..] {
        [d, m] => d + m / 60.0,
        [d, m, s] => d + m / 60.0 + s / 3600.0,
        _ => return None,
    };
    match dir {
        'N' | 'E' => Some(deg),
        'S' | 'W' => Some(-deg),
        _ => None,
    }
}

/// Value of an XMP property in attribute (`tag="v"`) or element (`<tag>v<`) form.
fn xmp_value<'a>(xmp: &'a str, tag: &str) -> Option<&'a str> {
    let rest = &xmp[xmp.find(tag)? + tag.len()..];
    let rest = rest.strip_prefix('>').or_else(|| {
        rest.trim_start()
            .strip_prefix('=')
            .map(|r| r.trim_start().trim_start_matches(['"', '\'']))
    })?;
    rest.split(['"', '\'', '<']).next()
}

fn xmp_gps(data: &[u8]) -> Option<GpsInfo> {
    let start = find(data, b"<x:xmpmeta")?;
    let end = start + find(&data[start..], b"</x:xmpmeta>")?;
    let xmp = String::from_utf8_lossy(&data[start..end]);
    Some(GpsInfo {
        latitude: xmp_coord(xmp_value(&xmp, "exif:GPSLatitude")?)?,
        longitude: xmp_coord(xmp_value(&xmp, "exif:GPSLongitude")?)?,
        altitude: None,
    })
}

/// PNG ancillary chunks needed to render correctly; every other ancillary
/// chunk (tEXt/iTXt/zTXt/eXIf/tIME/private) is metadata and gets dropped.
const PNG_RENDER_CHUNKS: [[u8; 4]; 14] = [
    *b"tRNS", *b"gAMA", *b"cHRM", *b"sRGB", *b"iCCP", *b"cICP", *b"mDCv", *b"cLLI", *b"sBIT",
    *b"bKGD", *b"pHYs", *b"acTL", *b"fcTL", *b"fdAT",
];
const WEBP_RENDER_CHUNKS: [[u8; 4]; 7] = [
    *b"VP8X", *b"VP8 ", *b"VP8L", *b"ALPH", *b"ANIM", *b"ANMF", *b"ICCP",
];

fn png_render_chunk(kind: [u8; 4]) -> bool {
    kind[0].is_ascii_uppercase() || PNG_RENDER_CHUNKS.contains(&kind)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Byte length of a JPEG up to and including the main image's EOI, walking
/// marker segments so progressive scans and their DHT/SOS headers are skipped.
fn jpeg_end(b: &[u8]) -> Option<usize> {
    let mut i = 2;
    while i + 1 < b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        match b[i + 1] {
            0x00 | 0xFF | 0xD0..=0xD7 => i += 1,
            0xD9 => return Some(i + 2),
            _ => i += 2 + u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize,
        }
    }
    None
}

/// Keeps only what decoding needs: JFIF, ICC (APP2) and Adobe (APP14, CMYK
/// transform). Drops Exif + XMP (APP1), MPF, IPTC (APP13), COM and vendor
/// APP3-APP15 (Ducky, FLIR, maker blobs with serials and comments).
fn jpeg_render_segment(s: &img_parts::jpeg::JpegSegment) -> bool {
    use img_parts::jpeg::markers;
    match s.marker() {
        markers::APP0 => s.contents().starts_with(b"JFIF\0"),
        markers::APP2 => s.contents().starts_with(b"ICC_PROFILE\0"),
        markers::APP14 => true,
        m => !(markers::APP1..=markers::APP15).contains(&m) && m != markers::COM,
    }
}

fn strip_jpeg(data: Vec<u8>) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut jpeg = img_parts::jpeg::Jpeg::from_bytes(data.into())?;
    jpeg.segments_mut().retain(jpeg_render_segment);
    let mut out = jpeg.encoder().bytes().to_vec();
    truncate_at_eoi(&mut out);
    Ok(out)
}

/// Data after EOI (MPF secondary images, HDR gain maps, motion-photo video,
/// vendor trailers) carries its own Exif/GPS.
fn truncate_at_eoi(jpeg: &mut Vec<u8>) {
    if let Some(end) = jpeg_end(jpeg) {
        jpeg.truncate(end);
    }
}

fn filter_webp(
    data: &[u8],
    keep: impl Fn(&[u8; 4]) -> bool,
    clear_flags: u8,
) -> Result<Vec<u8>, Box<dyn Error>> {
    use img_parts::riff::{RiffChunk, RiffContent};
    let mut webp = img_parts::webp::WebP::from_bytes(img_parts::Bytes::copy_from_slice(data))?;
    webp.chunks_mut().retain(|c| keep(&c.id()));
    for chunk in webp.chunks_mut().iter_mut().filter(|c| &c.id() == b"VP8X") {
        if let Some(mut flags) = chunk.content().data().map(|d| d.to_vec()) {
            if let Some(f) = flags.first_mut() {
                *f &= !clear_flags; // VP8X presence bits: EXIF 0x08, XMP 0x04
            }
            *chunk = RiffChunk::new(*b"VP8X", RiffContent::Data(flags.into()));
        }
    }
    Ok(webp.encoder().bytes().to_vec())
}

/// Drops XMP packets whole: they can carry GPS, device, date and author
/// fields, and editing the XML in place is not safe. With `free_text`, also
/// drops what Exif tag edits cannot reach: every JPEG segment but the Exif
/// APP1 and the full strip's render keep-list (IPTC, comments, vendor APPn),
/// and every PNG ancillary chunk that is neither Exif nor needed to render.
/// JPEGs are always cut at the main image's EOI, with the MPF index that
/// pointed past it. Exif and ICC are left alone.
fn drop_xmp(data: &[u8], ext: &str, free_text: bool) -> Result<Vec<u8>, Box<dyn Error>> {
    use img_parts::jpeg::markers;
    let bytes = || img_parts::Bytes::copy_from_slice(data);
    Ok(match ext {
        "jpg" | "jpeg" => {
            let mut jpeg = img_parts::jpeg::Jpeg::from_bytes(bytes())?;
            let before = jpeg.segments().len();
            jpeg.segments_mut().retain(|s| {
                if free_text {
                    jpeg_render_segment(s)
                        || (s.marker() == markers::APP1 && s.contents().starts_with(b"Exif\0\0"))
                } else {
                    // Standard ("xap/1.0/") and Extended ("xmp/extension/") XMP.
                    !(s.marker() == markers::APP1
                        && s.contents().starts_with(b"http://ns.adobe.com/x"))
                        && !(s.marker() == markers::APP2 && s.contents().starts_with(b"MPF\0"))
                }
            });
            // Untouched headers are kept as-is rather than re-serialized.
            let mut out = if jpeg.segments().len() == before {
                data.to_vec()
            } else {
                jpeg.encoder().bytes().to_vec()
            };
            truncate_at_eoi(&mut out);
            out
        }
        "png" => {
            let mut png = img_parts::png::Png::from_bytes(bytes())?;
            // iTXt "XML:com.adobe.xmp" and tEXt/zTXt "Raw profile type xmp".
            png.chunks_mut().retain(|c| {
                let keyword = c.contents().split(|&b| b == 0).next().unwrap_or_default();
                if free_text {
                    // little_exif keeps the Exif it edits in zTXt "Raw profile type exif".
                    png_render_chunk(c.kind())
                        || &c.kind() == b"eXIf"
                        || (&c.kind() == b"zTXt"
                            && keyword.eq_ignore_ascii_case(b"raw profile type exif"))
                } else {
                    !(matches!(&c.kind(), b"iTXt" | b"tEXt" | b"zTXt")
                        && find(&keyword.to_ascii_lowercase(), b"xmp").is_some())
                }
            });
            png.encoder().bytes().to_vec()
        }
        "webp" => filter_webp(data, |id| id != b"XMP ", 0x04)?,
        "heic" | "heif" => {
            let mut data = data.to_vec();
            blank_xmp(&mut data);
            data
        }
        _ => data.to_vec(),
    })
}

fn drop_xmp_in_place(path: &str, free_text: bool) -> Result<(), Box<dyn Error>> {
    let data = fs::read(path)?;
    let out = drop_xmp(&data, &ext_lowercase(path).unwrap_or_default(), free_text)?;
    if out != data {
        fs::write(path, out)?;
    }
    Ok(())
}

// shortcut: HEIF XMP is blanked in place (same length, so iloc offsets stay
// valid) instead of removing the item; upgrade if we get a HEIF box writer.
fn blank_xmp(buf: &mut [u8]) {
    let mut from = 0;
    while let Some(start) = find(&buf[from..], b"<x:xmpmeta").map(|i| from + i) {
        let Some(end) = find(&buf[start..], b"</x:xmpmeta>").map(|i| start + i + 12) else {
            break;
        };
        buf[start..end].fill(b' ');
        from = end;
    }
}

/// Replaces the file's Exif with `tiff` (raw TIFF) through img-parts: JPEG
/// APP1, PNG eXIf, WebP EXIF chunk + VP8X flag. Pixels and every other
/// segment or chunk are copied as-is.
fn with_exif(data: Vec<u8>, tiff: Vec<u8>) -> Result<Vec<u8>, Box<dyn Error>> {
    use img_parts::ImageEXIF;
    let mut img = img_parts::DynImage::from_bytes(data.into())?.ok_or("not a JPEG, PNG or WebP")?;
    img.set_exif(Some(tiff.into()));
    Ok(img.encoder().bytes().to_vec())
}

/// Big-endian TIFF with one IFD0 entry, Orientation (0x0112, SHORT, count 1).
fn orientation_only_exif(orientation: u8) -> Vec<u8> {
    let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
    tiff.extend([0, orientation, 0, 0, 0, 0, 0, 0]); // value + padding, no next IFD
    tiff
}

pub fn strip_metadata(input: &str, output: &str) -> Result<StripResult, Box<dyn Error>> {
    crate::paths::validate_input_path(input, false)?;
    install_stripped(output, |temp| write_stripped(input, temp))
}

/// Runs `strip` on a temporary file that takes the name `output` only when it is finished
/// and nothing else took that name meanwhile.
fn install_stripped(
    output: &str,
    strip: impl FnOnce(&str) -> Result<StripResult, Box<dyn Error>>,
) -> Result<StripResult, Box<dyn Error>> {
    let output_path = Path::new(output);
    let temp = temporary_output_path(output_path, "Output", "photo", "jpg")?;
    // Deleted on drop, whatever fails below.
    let temp = TempPath::try_from_path(temp)?;
    let result = strip(temp.to_str().ok_or("Invalid output path")?)?;
    install_temp_output(&temp, output_path, "output")?;
    Ok(StripResult {
        output_path: output.to_string(),
        ..result
    })
}

/// Writes `input` without metadata to `output`, which may be `input` itself.
fn write_stripped(input: &str, output: &str) -> Result<StripResult, Box<dyn Error>> {
    let original_size = checked_size(input)?;
    let data = fs::read(input)?;
    let ext = ext_lowercase(input);

    let stripped = match ext.as_deref() {
        Some("jpg" | "jpeg") => strip_jpeg(data)?,
        Some("png") => {
            let mut png = img_parts::png::Png::from_bytes(data.into())?;
            png.chunks_mut().retain(|c| png_render_chunk(c.kind()));
            png.encoder().bytes().to_vec()
        }
        Some("webp") => filter_webp(&data, |id| WEBP_RENDER_CHUNKS.contains(id), 0x0C)?,
        Some("heic" | "heif") => {
            let mut data = data;
            Metadata::clear_metadata(&mut data, FileExtension::HEIF)?;
            blank_xmp(&mut data);
            data
        }
        Some(ext) => return Err(format!("metadata stripping not supported for .{ext}").into()),
        None => return Err("file has no extension".into()),
    };
    // Rotated photos must still display upright, and rotating the pixels
    // would re-encode them: write back an Exif block holding only the
    // Orientation. HEIF keeps its irot/imir boxes and little_exif's clear
    // keeps Orientation, so it needs nothing here.
    let orientation = crate::image::io::exif_orientation(input).to_exif();
    let stripped = if orientation == 1 || matches!(ext.as_deref(), Some("heic" | "heif")) {
        stripped
    } else {
        with_exif(stripped, orientation_only_exif(orientation))?
    };

    write_preserving_timestamps(input, output, &stripped)?;
    let stripped_size = fs::metadata(output)?.len();

    Ok(StripResult::ok(input, output, original_size, stripped_size))
}

fn supported_strip_extension(input: &str) -> Result<(), Box<dyn Error>> {
    match ext_lowercase(input).as_deref() {
        Some("jpg" | "jpeg" | "png" | "webp" | "heic" | "heif") => Ok(()),
        Some(ext) => Err(format!("metadata stripping not supported for .{ext}").into()),
        None => Err("file has no extension".into()),
    }
}

fn build_output_path(
    input: &str,
    output_dir: Option<&str>,
    reserved: &mut HashSet<PathBuf>,
) -> Result<String, String> {
    let p = Path::new(input);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
    let output = crate::paths::output_path(p, output_dir, "_stripped", ext, reserved)?;
    output
        .to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Invalid output path".to_string())
}

fn build_output_paths(paths: &[String], output_dir: Option<&str>) -> Vec<Result<String, String>> {
    let mut reserved = HashSet::new();
    paths
        .iter()
        .map(|input| build_output_path(input, output_dir, &mut reserved))
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct StripOptions {
    pub gps: bool,
    pub device: bool,
    pub datetime: bool,
    pub author: bool,
}

impl StripOptions {
    fn any_selected(&self) -> bool {
        self.gps || self.device || self.datetime || self.author
    }
}

/// GPS tag hex IDs (all in GPS IFD group)
const GPS_TAG_IDS: &[u16] = &[
    0x0000, 0x0001, 0x0002, 0x0003, 0x0004, 0x0005, 0x0006, 0x0007, 0x0008, 0x0009, 0x000a, 0x000b,
    0x000c, 0x000d, 0x000e, 0x000f, 0x0010, 0x0011, 0x0012, 0x0013, 0x0014, 0x0015, 0x0016, 0x0017,
    0x0018, 0x0019, 0x001a, 0x001b, 0x001c, 0x001d, 0x001e, 0x001f,
];

/// Device tag hex IDs: Make, Model in GENERIC; LensMake, LensModel, SerialNumber, LensSerialNumber in EXIF
const DEVICE_GENERIC_TAG_IDS: &[u16] = &[0x010f, 0x0110];
const DEVICE_EXIF_TAG_IDS: &[u16] = &[0xa430, 0xa431, 0xa433, 0xa434, 0xa435];

/// DateTime tag hex IDs: ModifyDate in GENERIC; DateTimeOriginal, CreateDate, OffsetTime* SubSec* in EXIF
const DATETIME_GENERIC_TAG_IDS: &[u16] = &[0x0132];
const DATETIME_EXIF_TAG_IDS: &[u16] = &[
    0x9003, 0x9004, 0x9010, 0x9011, 0x9012, 0x9290, 0x9291, 0x9292,
];

/// Author and personal free text: ImageDescription, Artist, Copyright and the
/// UTF-16 XPTitle/XPComment/XPAuthor/XPKeywords/XPSubject that Windows
/// Explorer writes in GENERIC; UserComment in EXIF.
const AUTHOR_GENERIC_TAG_IDS: &[u16] = &[
    0x010e, 0x013b, 0x8298, 0x9c9b, 0x9c9c, 0x9c9d, 0x9c9e, 0x9c9f,
];
const AUTHOR_EXIF_TAG_IDS: &[u16] = &[0x9286];

fn remove_tags_by_group(
    metadata: &mut little_exif::metadata::Metadata,
    tag_ids: &[u16],
    group: little_exif::ifd::ExifTagGroup,
) {
    for &tag_id in tag_ids {
        metadata.remove_tag_by_hex_group(tag_id, group);
    }
}

pub fn strip_metadata_selective(
    input: &str,
    output: &str,
    opts: StripOptions,
) -> Result<StripResult, Box<dyn Error>> {
    if !opts.any_selected() {
        return Err("no metadata categories selected for stripping".into());
    }

    crate::paths::validate_input_path(input, false)?;
    supported_strip_extension(input)?;
    install_stripped(output, |temp| write_selective(input, temp, opts))
}

fn write_selective(
    input: &str,
    output: &str,
    opts: StripOptions,
) -> Result<StripResult, Box<dyn Error>> {
    let original_size = checked_size(input)?;
    let mtime = fs::metadata(input)?.modified()?;

    copy_unlocked(input, output)?;

    // XMP mirrors every category (exif:GPS*, tiff:Make, xmp:CreateDate,
    // dc:creator), and IPTC, comments and PNG text are free-form; none is
    // needed to render, so any selection drops them all.
    drop_xmp_in_place(output, true)
        .map_err(|e| format!("failed to remove XMP, IPTC and text metadata: {e}"))?;

    let output_path = Path::new(output);
    // Fall back to full strip (img-parts) if selective parsing fails — safer to over-strip
    let mut metadata = match Metadata::new_from_path(output_path) {
        Ok(m) => m,
        Err(_) => return write_stripped(input, output),
    };

    use little_exif::ifd::ExifTagGroup;

    if opts.gps {
        remove_tags_by_group(&mut metadata, GPS_TAG_IDS, ExifTagGroup::GPS);
        metadata.remove_tag_by_hex_group(0x8825, ExifTagGroup::GENERIC);
    }

    if opts.device {
        remove_tags_by_group(&mut metadata, DEVICE_GENERIC_TAG_IDS, ExifTagGroup::GENERIC);
        remove_tags_by_group(&mut metadata, DEVICE_EXIF_TAG_IDS, ExifTagGroup::EXIF);
    }

    if opts.datetime {
        remove_tags_by_group(
            &mut metadata,
            DATETIME_GENERIC_TAG_IDS,
            ExifTagGroup::GENERIC,
        );
        remove_tags_by_group(&mut metadata, DATETIME_EXIF_TAG_IDS, ExifTagGroup::EXIF);
    }

    if opts.author {
        remove_tags_by_group(&mut metadata, AUTHOR_GENERIC_TAG_IDS, ExifTagGroup::GENERIC);
        remove_tags_by_group(&mut metadata, AUTHOR_EXIF_TAG_IDS, ExifTagGroup::EXIF);
    }

    // little_exif mis-sizes a WebP whose raw-TIFF EXIF chunk is followed by
    // an XMP chunk (cwebp/webpmux layout) and fails the write, so WebP gets
    // the edited TIFF through img-parts instead.
    let written: Result<(), Box<dyn Error>> = if ext_lowercase(output).as_deref() == Some("webp") {
        (|| {
            Ok(fs::write(
                output,
                with_exif(fs::read(output)?, metadata.encode()?)?,
            )?)
        })()
    } else {
        metadata.write_to_file(output_path).map_err(Into::into)
    };
    written.map_err(|e| format!("failed to write metadata: {e}"))?;
    if opts.gps && may_have_gps(output) {
        return Err("GPS could not be verified as removed".into());
    }

    crate::image::io::set_mtime(output, mtime)?;
    let stripped_size = fs::metadata(output)?.len();

    Ok(StripResult::ok(input, output, original_size, stripped_size))
}

pub fn strip_selective_batch(
    paths: &[String],
    opts: StripOptions,
    output_dir: Option<&str>,
) -> Vec<StripResult> {
    let outputs = build_output_paths(paths, output_dir);
    paths
        .par_iter()
        .zip(outputs.into_par_iter())
        .map(|(input, output)| match output {
            Ok(output) => match strip_metadata_selective(input, &output, opts) {
                Ok(r) => r,
                Err(e) => StripResult::err(input, e.to_string()),
            },
            Err(e) => StripResult::err(input, e),
        })
        .collect()
}

/// True when the Exif has GPS or is there but cannot be read.
fn may_have_gps(path: &str) -> bool {
    match read_exif(path) {
        Ok(exif) => exif.fields().any(is_gps),
        Err(e) => !matches!(e, exif::Error::NotFound(_)),
    }
}

/// Strip only GPS metadata from a file in-place (used by compression flow).
pub fn strip_gps_in_place(path: &str) -> Result<(), Box<dyn Error>> {
    crate::paths::validate_input_path(path, false).map_err(|e| -> Box<dyn Error> { e.into() })?;
    let file_path = Path::new(path);

    let mtime = fs::metadata(file_path)?.modified()?;

    // XMP can carry the location too, with or without an Exif block
    // (e.g. oxipng keeps PNG iTXt XMP on PNG->PNG compression).
    // Before little_exif, which fails to write a WebP EXIF chunk followed by XMP.
    drop_xmp_in_place(path, false)?;

    match Metadata::new_from_path(file_path) {
        Ok(mut metadata) => {
            use little_exif::ifd::ExifTagGroup;
            remove_tags_by_group(&mut metadata, GPS_TAG_IDS, ExifTagGroup::GPS);
            metadata.remove_tag_by_hex_group(0x8825, ExifTagGroup::GENERIC);
            metadata
                .write_to_file(file_path)
                .map_err(|e| format!("failed to write metadata: {e}"))?;
        }
        // little_exif also errors when there is no Exif at all.
        Err(_) if !may_have_gps(path) => {}
        // little_exif rejects some real Exif outright (ExifVersion as ASCII from
        // a Samsung S20, IFD-typed pointers in a PNG eXIf), so drop it all, as
        // strip_metadata_selective does.
        // shortcut: such files lose every Exif tag but Orientation, not just GPS;
        // upgrade to a raw GPS-IFD remover if users miss the rest.
        Err(e) => {
            write_stripped(path, path)
                .map_err(|e2| format!("GPS found but could not be removed: {e}; {e2}"))?;
        }
    }
    if may_have_gps(path) {
        return Err("GPS could not be verified as removed".into());
    }

    crate::image::io::set_mtime(path, mtime)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dms_to_decimal_north() {
        let dms = [
            exif::Rational { num: 40, denom: 1 },
            exif::Rational { num: 26, denom: 1 },
            exif::Rational {
                num: 46,
                denom: 100,
            },
        ];
        let val = dms_to_decimal(&dms, Some("N")).unwrap();
        assert!((val - 40.43346).abs() < 0.001);
    }

    #[test]
    fn dms_to_decimal_south() {
        let dms = [
            exif::Rational { num: 33, denom: 1 },
            exif::Rational { num: 51, denom: 1 },
            exif::Rational { num: 54, denom: 1 },
        ];
        let val = dms_to_decimal(&dms, Some("S")).unwrap();
        assert!((val - -33.865).abs() < 0.001);
    }

    #[test]
    fn dms_to_decimal_too_short() {
        let dms = [exif::Rational { num: 40, denom: 1 }];
        assert!(dms_to_decimal(&dms, Some("N")).is_none());
    }

    #[test]
    fn read_metadata_no_exif() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.jpg");
        fs::write(&path, [0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        let result = read_metadata(path.to_str().unwrap()).unwrap();
        assert!(!result.has_metadata);
        assert!(result.gps.is_none());
    }

    #[test]
    fn read_metadata_reports_unreadable_exif_instead_of_clean() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.jpg");
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x0C];
        data.extend(b"Exif\0\0XXXX");
        data.extend([0xFF, 0xD9]);
        fs::write(&path, data).unwrap();

        let err = read_metadata(path.to_str().unwrap()).unwrap_err();

        assert!(err.to_string().contains("could not be read"));
    }

    #[test]
    fn read_metadata_finds_gps_stored_only_in_xmp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("xmp_gps.jpg");
        let clean = encode(image::ImageFormat::Jpeg);
        let xmp = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta><rdf:Description \
            exif:GPSLatitude=\"40,26.7766N\"><exif:GPSLongitude>3,42.5W</exif:GPSLongitude>\
            </rdf:Description></x:xmpmeta>";
        let mut data = clean[..2].to_vec();
        data.extend([0xFF, 0xE1]);
        data.extend(((xmp.len() + 2) as u16).to_be_bytes());
        data.extend(xmp);
        data.extend(&clean[2..]);
        fs::write(&path, data).unwrap();

        let result = read_metadata(path.to_str().unwrap()).unwrap();

        let gps = result.gps.expect("XMP-only GPS must be reported");
        assert!((gps.latitude - 40.44628).abs() < 1e-4);
        assert!((gps.longitude - -3.70833).abs() < 1e-4);
        assert!(result.has_metadata);
    }

    #[test]
    fn xmp_coord_parses_both_spec_forms() {
        assert!((xmp_coord("33,51,54S").unwrap() - -33.865).abs() < 1e-9);
        assert!((xmp_coord("40,30.0E").unwrap() - 40.5).abs() < 1e-9);
        assert!(xmp_coord("40,30.0").is_none());
        assert!(xmp_coord("").is_none());
    }

    #[test]
    fn strip_metadata_unsupported_format() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.avif");
        fs::write(&input, b"fake avif data").unwrap();
        let output = dir.path().join("test_stripped.avif");
        let result = strip_metadata(input.to_str().unwrap(), output.to_str().unwrap());
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("not supported"));
    }

    #[test]
    fn strip_selective_unsupported_format_leaves_no_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.avif");
        fs::write(&input, b"fake avif data").unwrap();
        let output = dir.path().join("test_stripped.avif");
        let opts = StripOptions {
            gps: true,
            device: false,
            datetime: false,
            author: false,
        };

        let result =
            strip_metadata_selective(input.to_str().unwrap(), output.to_str().unwrap(), opts);

        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("not supported"));
        assert!(!output.exists());
    }

    #[test]
    fn strip_selective_no_options_returns_error() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.jpg");
        fs::write(&input, [0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        let output = dir.path().join("test_stripped.jpg");
        let opts = StripOptions {
            gps: false,
            device: false,
            datetime: false,
            author: false,
        };
        let result =
            strip_metadata_selective(input.to_str().unwrap(), output.to_str().unwrap(), opts);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("no metadata"));
    }

    #[test]
    fn strip_selective_gps_produces_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.jpg");
        fs::write(&input, [0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        let output = dir.path().join("test_stripped.jpg");
        let opts = StripOptions {
            gps: true,
            device: false,
            datetime: false,
            author: false,
        };
        let result =
            strip_metadata_selective(input.to_str().unwrap(), output.to_str().unwrap(), opts)
                .unwrap();
        assert!(result.error.is_none());
        assert!(output.exists());
    }

    #[test]
    fn strip_selective_batch_mixed_results() {
        let dir = tempfile::tempdir().unwrap();
        let valid = dir.path().join("valid.jpg");
        fs::write(&valid, [0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        let missing = dir.path().join("missing.jpg");

        let paths = vec![
            valid.to_str().unwrap().to_string(),
            missing.to_str().unwrap().to_string(),
        ];
        let opts = StripOptions {
            gps: true,
            device: true,
            datetime: false,
            author: false,
        };
        let results = strip_selective_batch(&paths, opts, None);
        assert_eq!(results.len(), 2);
        assert!(results[0].error.is_none());
        assert!(results[1].error.is_some());
    }

    #[test]
    fn strip_gps_in_place_minimal_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.jpg");
        fs::write(&path, [0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        // Should succeed even on a minimal JPEG with no metadata
        let result = strip_gps_in_place(path.to_str().unwrap());
        assert!(result.is_ok());
    }

    /// Builds a synthetic JPEG whose Exif APP1 segment has GPS in *two*
    /// places: IFD0 (the "normal" spot) and IFD1 (the thumbnail IFD), the
    /// latter linked via its own GPSInfo (0x8825) pointer to a private GPS
    /// sub-IFD. This mirrors the real-world leak where a naive "strip EXIF"
    /// only clears IFD0 and leaves the embedded thumbnail's own GPS-tagged
    /// metadata intact. See TIFF 6.0 + Exif 2.3 IFD-linking spec.
    fn jpeg_with_gps_in_thumbnail_ifd() -> Vec<u8> {
        let mut tiff = Vec::new();
        tiff.extend([0x49, 0x49, 0x2A, 0x00]); // "II" + TIFF magic number (LE)
        tiff.extend(8u32.to_le_bytes()); // offset to IFD0

        // IFD0 @8: no tags of its own, links straight to IFD1 @14
        tiff.extend(0u16.to_le_bytes());
        tiff.extend(14u32.to_le_bytes());

        // IFD1 @14: GPSInfo pointer (-> GPS sub-IFD @56) + thumbnail data ptr
        tiff.extend(3u16.to_le_bytes());
        tiff.extend(0x8825u16.to_le_bytes());
        tiff.extend(0x0004u16.to_le_bytes()); // INT32U
        tiff.extend(1u32.to_le_bytes());
        tiff.extend(56u32.to_le_bytes()); // -> GPS sub-IFD offset
        tiff.extend(0x0201u16.to_le_bytes()); // ThumbnailOffset
        tiff.extend(0x0004u16.to_le_bytes());
        tiff.extend(1u32.to_le_bytes());
        tiff.extend(74u32.to_le_bytes()); // -> thumbnail JPEG bytes offset
        tiff.extend(0x0202u16.to_le_bytes()); // ThumbnailLength
        tiff.extend(0x0004u16.to_le_bytes());
        tiff.extend(1u32.to_le_bytes());
        tiff.extend(4u32.to_le_bytes()); // thumbnail length
        tiff.extend(0u32.to_le_bytes()); // no more generic IFDs

        // GPS sub-IFD @56, owned by IFD1: GPSLatitudeRef = "N"
        tiff.extend(1u16.to_le_bytes());
        tiff.extend(0x0001u16.to_le_bytes());
        tiff.extend(0x0002u16.to_le_bytes()); // STRING
        tiff.extend(2u32.to_le_bytes()); // "N\0"
        tiff.extend([b'N', 0x00, 0x00, 0x00]);
        tiff.extend(0u32.to_le_bytes());

        // Thumbnail data @74: minimal valid JPEG (SOI+EOI)
        tiff.extend([0xFF, 0xD8, 0xFF, 0xD9]);
        assert_eq!(tiff.len(), 78);
        jpeg_with_exif(&tiff)
    }

    fn jpeg_with_exif(tiff: &[u8]) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpeg.extend(((tiff.len() + 8) as u16).to_be_bytes());
        jpeg.extend(*b"Exif\0\0");
        jpeg.extend(tiff);
        jpeg.extend([0xFF, 0xD9]);
        jpeg
    }

    /// Little-endian IFD: entries of (tag, type, count, value or offset).
    fn ifd(entries: &[(u16, u16, u32, u32)], next: u32) -> Vec<u8> {
        let mut out = (entries.len() as u16).to_le_bytes().to_vec();
        for &(tag, typ, count, value) in entries {
            out.extend(tag.to_le_bytes());
            out.extend(typ.to_le_bytes());
            out.extend(count.to_le_bytes());
            out.extend(value.to_le_bytes());
        }
        out.extend(next.to_le_bytes());
        out
    }

    #[test]
    fn strip_gps_in_place_handles_exif_little_exif_rejects() {
        // Shape of a real Samsung Galaxy S20 export: ExifVersion stored as
        // ASCII "0220\0" instead of UNDEFINED[4], which little_exif refuses.
        let mut tiff = b"II\x2a\0\x08\0\0\0".to_vec();
        tiff.extend(ifd(&[(0x8769, 4, 1, 38), (0x8825, 4, 1, 62)], 0)); // IFD0 @8
        tiff.extend(ifd(&[(0x9000, 2, 5, 56)], 0)); // Exif IFD @38
        tiff.extend(b"0220\0\0"); // @56, padded to @62
        tiff.extend(ifd(&[(0x0001, 2, 2, u32::from_le_bytes(*b"N\0\0\0"))], 0)); // GPS IFD @62
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s20.jpg");
        fs::write(&path, jpeg_with_exif(&tiff)).unwrap();
        let path = path.to_str().unwrap();
        assert!(Metadata::new_from_path(Path::new(path)).is_err());
        assert!(may_have_gps(path));

        strip_gps_in_place(path).unwrap();

        assert!(!may_have_gps(path));
    }

    #[test]
    fn empty_gps_block_is_read_and_stripped_not_reported_as_location() {
        // Shape of a real Samsung export: a GPS IFD holding 0/0 coordinates
        // with a stray next-IFD link, which strict kamadak-exif rejects.
        let mut tiff = b"II\x2a\0\x08\0\0\0".to_vec();
        tiff.extend(ifd(&[(0x8825, 4, 1, 26)], 0)); // IFD0 @8
        tiff.extend(ifd(&[(0x0002, 5, 3, 44)], 1)); // GPS IFD @26, bogus next
        tiff.extend([0; 24]); // GPSLatitude @44: 0/0, 0/0, 0/0
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty_gps.jpg");
        fs::write(&path, jpeg_with_exif(&tiff)).unwrap();
        let path = path.to_str().unwrap();

        assert!(read_metadata(path).unwrap().gps.is_none());
        assert!(may_have_gps(path));
        strip_gps_in_place(path).unwrap();
        assert!(!may_have_gps(path));
    }

    #[test]
    fn strip_gps_in_place_clears_gps_behind_an_ifd_typed_pointer() {
        // Shape of a real PNG eXIf: GPSInfo typed IFD (13), not LONG. Neither
        // library follows it, so it used to pass as GPS-free and stay put.
        let mut tiff = b"II\x2a\0\x08\0\0\0".to_vec();
        tiff.extend(ifd(&[(0x8825, 13, 1, 26)], 0)); // IFD0 @8
        tiff.extend(ifd(&[(0x0001, 2, 2, u32::from_le_bytes(*b"N\0\0\0"))], 0)); // GPS IFD @26
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ifd_typed.png");
        let png = with_exif(encode(image::ImageFormat::Png), tiff).unwrap();
        fs::write(&path, png).unwrap();
        let path = path.to_str().unwrap();
        assert!(read_metadata(path).is_err(), "unread GPS reported as clean");

        strip_gps_in_place(path).unwrap();

        assert!(!may_have_gps(path));
        assert!(find(&fs::read(path).unwrap(), b"eXIf").is_none());
    }

    #[test]
    fn strip_metadata_full_strip_removes_thumbnail_ifd_entirely() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("gps_thumb.jpg");
        fs::write(&input, jpeg_with_gps_in_thumbnail_ifd()).unwrap();
        let output = dir.path().join("gps_thumb_stripped.jpg");

        strip_metadata(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();

        // The full-strip path (img-parts) drops the entire APP1/Exif segment
        // as one opaque blob, so there is no Exif container left to parse at
        // all — IFD0, IFD1/thumbnail wrapper and its GPS sub-IFD are all gone.
        let after = fs::read(&output).unwrap();
        let result = Reader::new().read_from_container(&mut std::io::Cursor::new(after.as_slice()));
        assert!(result.is_err());
    }

    #[test]
    fn strip_gps_in_place_clears_gps_from_thumbnail_ifd_too() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gps_thumb.jpg");
        fs::write(&path, jpeg_with_gps_in_thumbnail_ifd()).unwrap();

        // Sanity check: the thumbnail IFD really does carry its own GPS tag
        // before stripping (otherwise this test would prove nothing).
        let before = fs::read(&path).unwrap();
        let exif_before = Reader::new()
            .read_from_container(&mut std::io::Cursor::new(before.as_slice()))
            .unwrap();
        assert!(exif_before
            .get_field(Tag::GPSLatitudeRef, In::THUMBNAIL)
            .is_some());

        strip_gps_in_place(path.to_str().unwrap()).unwrap();

        let after = fs::read(&path).unwrap();
        let exif_after = Reader::new()
            .read_from_container(&mut std::io::Cursor::new(after.as_slice()))
            .unwrap();
        assert!(exif_after
            .get_field(Tag::GPSLatitudeRef, In::THUMBNAIL)
            .is_none());
        assert!(exif_after
            .get_field(Tag::GPSLatitudeRef, In::PRIMARY)
            .is_none());
    }

    #[test]
    fn strip_gps_in_place_errors_when_gps_is_unreachable() {
        let dir = tempfile::tempdir().unwrap();
        // little_exif refuses the extension, kamadak-exif still finds the GPS.
        let path = dir.path().join("gps_thumb.bmp");
        fs::write(&path, jpeg_with_gps_in_thumbnail_ifd()).unwrap();

        let err = strip_gps_in_place(path.to_str().unwrap()).unwrap_err();

        assert!(err.to_string().contains("GPS"));
    }

    #[test]
    fn strip_metadata_selective_gps_clears_thumbnail_ifd_too() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("gps_thumb.jpg");
        fs::write(&input, jpeg_with_gps_in_thumbnail_ifd()).unwrap();
        let output = dir.path().join("gps_thumb_stripped.jpg");
        let opts = StripOptions {
            gps: true,
            device: false,
            datetime: false,
            author: false,
        };

        strip_metadata_selective(input.to_str().unwrap(), output.to_str().unwrap(), opts).unwrap();

        let after = fs::read(&output).unwrap();
        let exif_after = Reader::new()
            .read_from_container(&mut std::io::Cursor::new(after.as_slice()))
            .unwrap();
        assert!(exif_after
            .get_field(Tag::GPSLatitudeRef, In::THUMBNAIL)
            .is_none());
    }

    fn strip_bytes(name: &str, data: &[u8]) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(name);
        let output = dir.path().join(format!("stripped_{name}"));
        fs::write(&input, data).unwrap();
        strip_metadata(input.to_str().unwrap(), output.to_str().unwrap()).unwrap();
        fs::read(output).unwrap()
    }

    fn encode(format: image::ImageFormat) -> Vec<u8> {
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(16, 16))
            .write_to(&mut std::io::Cursor::new(&mut buf), format)
            .unwrap();
        buf
    }

    fn assert_no_leaks(out: &[u8], leaks: &[&[u8]]) {
        for leak in leaks {
            assert!(
                find(out, leak).is_none(),
                "{} survived the strip",
                String::from_utf8_lossy(leak)
            );
        }
        image::load_from_memory(out).expect("stripped file must still decode");
    }

    fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
        let mut seg = vec![0xFF, marker];
        seg.extend(((payload.len() + 2) as u16).to_be_bytes());
        seg.extend(payload);
        seg
    }

    #[test]
    fn full_strip_jpeg_removes_xmp_iptc_comment_and_trailer() {
        let clean = encode(image::ImageFormat::Jpeg);
        let mut data = clean[..2].to_vec();
        data.extend(segment(
            0xE1,
            b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta>XMP-GPS</x:xmpmeta>",
        ));
        data.extend(segment(0xED, b"Photoshop 3.0\0IPTC-CITY"));
        data.extend(segment(0xFE, b"COMMENT-SECRET"));
        data.extend(segment(0xE2, b"ICC_PROFILE\0\x01\x01"));
        data.extend(&clean[2..]);
        data.extend(b"TRAILER-GPS");

        let out = strip_bytes("photo.jpg", &data);

        assert_no_leaks(
            &out,
            &[b"XMP-GPS", b"IPTC-CITY", b"COMMENT-SECRET", b"TRAILER-GPS"],
        );
        assert!(find(&out, b"ICC_PROFILE").is_some(), "ICC must be kept");
        assert!(out.ends_with(&[0xFF, 0xD9]));
    }

    #[test]
    fn selective_strip_drops_vendor_app_segments_but_keeps_exif() {
        let mut meta = Metadata::new();
        meta.set_tag(little_exif::exif_tag::ExifTag::Make("TestCam".into()));
        let jpeg = with_exif(encode(image::ImageFormat::Jpeg), meta.encode().unwrap()).unwrap();
        let mut data = jpeg[..2].to_vec();
        data.extend(segment(0xEC, b"Ducky\0SerialNumber 123"));
        data.extend(segment(0xEA, b"VENDOR-APP10"));
        data.extend(segment(0xEB, b"FLIR\0APP11"));
        data.extend(&jpeg[2..]);

        let dir = tempfile::tempdir().unwrap();
        let (input, output) = (dir.path().join("in.jpg"), dir.path().join("out.jpg"));
        fs::write(&input, &data).unwrap();
        let opts = StripOptions {
            gps: true,
            device: false,
            datetime: false,
            author: false,
        };
        strip_metadata_selective(input.to_str().unwrap(), output.to_str().unwrap(), opts).unwrap();

        let out = fs::read(&output).unwrap();
        assert_no_leaks(&out, &[b"SerialNumber 123", b"VENDOR-APP10", b"FLIR"]);
        // Make survives, so this went through the selective path, not the full-strip fallback.
        assert!(find(&out, b"TestCam").is_some());
    }

    #[test]
    fn full_strip_png_removes_text_xmp_and_exif_chunks() {
        let mut png =
            img_parts::png::Png::from_bytes(encode(image::ImageFormat::Png).into()).unwrap();
        let chunks: [(&[u8; 4], &[u8]); 5] = [
            (b"tEXt", b"Comment\0PNG-TEXT"),
            (
                b"iTXt",
                b"XML:com.adobe.xmp\0\0\0\0\0<x:xmpmeta>PNG-XMP</x:xmpmeta>",
            ),
            (b"zTXt", b"Raw profile type exif\0\0PNG-ZTXT"),
            (b"eXIf", b"MM\0*PNG-EXIF"),
            (b"tIME", b"\x07\xea\x0c\x10\x00\x00\x00"),
        ];
        for (kind, body) in chunks {
            png.chunks_mut().insert(
                1,
                img_parts::png::PngChunk::new(*kind, img_parts::Bytes::copy_from_slice(body)),
            );
        }

        let out = strip_bytes("shot.png", &png.encoder().bytes());

        assert_no_leaks(&out, &[b"PNG-TEXT", b"PNG-XMP", b"PNG-ZTXT", b"PNG-EXIF"]);
        let kinds: Vec<[u8; 4]> = img_parts::png::Png::from_bytes(out.into())
            .unwrap()
            .chunks()
            .iter()
            .map(|c| c.kind())
            .collect();
        assert!(!kinds.contains(b"tIME"));
    }

    #[test]
    fn full_strip_webp_removes_exif_and_xmp_chunks() {
        use img_parts::riff::{RiffChunk, RiffContent};
        use img_parts::ImageEXIF;
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::new(16, 16));
        let lossy = webp::Encoder::from_image(&img)
            .unwrap()
            .encode(80.0)
            .to_vec();
        let mut webp = img_parts::webp::WebP::from_bytes(lossy.into()).unwrap();
        webp.set_exif(Some(img_parts::Bytes::from_static(b"MM\0*WEBP-EXIF")));
        webp.chunks_mut().push(RiffChunk::new(
            *b"XMP ",
            RiffContent::Data(img_parts::Bytes::from_static(
                b"<x:xmpmeta>WEBP-XMP</x:xmpmeta>",
            )),
        ));

        let out = strip_bytes("pic.webp", &webp.encoder().bytes());

        assert_no_leaks(&out, &[b"WEBP-EXIF", b"WEBP-XMP"]);
        let stripped = img_parts::webp::WebP::from_bytes(out.into()).unwrap();
        let vp8x = stripped.chunk_by_id(*b"VP8X").unwrap();
        assert_eq!(vp8x.content().data().unwrap()[0] & 0x0C, 0);
    }

    #[test]
    fn blank_xmp_wipes_packet_without_changing_length() {
        let mut buf =
            b"mime<x:xmpmeta><exif:GPSLatitude>40,26N</exif:GPSLatitude></x:xmpmeta>mdat".to_vec();
        let len = buf.len();
        blank_xmp(&mut buf);
        assert_eq!(buf.len(), len);
        assert!(find(&buf, b"GPS").is_none());
        assert!(buf.starts_with(b"mime") && buf.ends_with(b"mdat"));
    }

    #[test]
    fn selective_gps_strip_drops_xmp_gps_but_keeps_device() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("phone.jpg");
        let clean = encode(image::ImageFormat::Jpeg);
        let xmp = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta><exif:GPSLatitude>40,26N</exif:GPSLatitude></x:xmpmeta>";
        let mut data = clean[..2].to_vec();
        data.extend([0xFF, 0xE1]);
        data.extend(((xmp.len() + 2) as u16).to_be_bytes());
        data.extend(xmp);
        data.extend(&clean[2..]);
        fs::write(&input, data).unwrap();
        let mut md = Metadata::new();
        md.set_tag(little_exif::exif_tag::ExifTag::Make("ACME".to_string()));
        md.write_to_file(&input).unwrap();
        let output = dir.path().join("phone_stripped.jpg");
        let opts = StripOptions {
            gps: true,
            device: false,
            datetime: false,
            author: false,
        };

        strip_metadata_selective(input.to_str().unwrap(), output.to_str().unwrap(), opts).unwrap();

        let out = fs::read(&output).unwrap();
        assert_no_leaks(&out, &[b"GPSLatitude"]);
        assert!(find(&out, b"ACME").is_some(), "non-GPS Exif must survive");
    }

    #[test]
    fn build_output_path_same_dir() {
        let mut reserved = HashSet::new();
        let out = build_output_path("/photos/vacation.jpg", None, &mut reserved).unwrap();
        assert_eq!(Path::new(&out), Path::new("/photos/vacation_stripped.jpg"));
    }

    #[test]
    fn build_output_path_custom_dir() {
        let dir = tempfile::tempdir().unwrap();
        let mut reserved = HashSet::new();
        let out = build_output_path(
            "/photos/vacation.jpg",
            Some(dir.path().to_str().unwrap()),
            &mut reserved,
        )
        .unwrap();
        let expected = std::fs::canonicalize(dir.path())
            .unwrap()
            .join("vacation_stripped.jpg");
        assert_eq!(Path::new(&out), expected);
    }

    #[test]
    fn build_output_paths_avoids_existing_and_batch_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let input_a = dir.path().join("a").join("photo.jpg");
        let input_b = dir.path().join("b").join("photo.jpg");
        std::fs::create_dir_all(input_a.parent().unwrap()).unwrap();
        std::fs::create_dir_all(input_b.parent().unwrap()).unwrap();
        fs::write(&input_a, b"a").unwrap();
        fs::write(&input_b, b"b").unwrap();
        fs::write(dir.path().join("photo_stripped.jpg"), b"existing").unwrap();

        let paths = vec![
            input_a.to_str().unwrap().to_string(),
            input_b.to_str().unwrap().to_string(),
        ];
        let outputs = build_output_paths(&paths, Some(dir.path().to_str().unwrap()));
        let first = outputs[0].as_ref().unwrap();
        let second = outputs[1].as_ref().unwrap();

        assert!(first.ends_with("photo_stripped_2.jpg"));
        assert!(second.ends_with("photo_stripped_3.jpg"));
        assert_ne!(first, second);
    }

    const GPS_ONLY: StripOptions = StripOptions {
        gps: true,
        device: false,
        datetime: false,
        author: false,
    };

    /// The name was free when the batch chose it and taken when the file was ready.
    #[test]
    fn stripping_keeps_a_file_that_took_the_output_name() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        let output = dir.path().join("photo_stripped.jpg");
        let (i, o) = (input.to_str().unwrap(), output.to_str().unwrap());
        // Without Exif, selective falls back to the full strip.
        for data in [
            jpeg_with_gps_in_thumbnail_ifd(),
            vec![0xFF, 0xD8, 0xFF, 0xD9],
        ] {
            fs::write(&input, data).unwrap();
            let strips: [&dyn Fn() -> Result<StripResult, Box<dyn Error>>; 2] =
                [&|| strip_metadata(i, o), &|| {
                    strip_metadata_selective(i, o, GPS_ONLY)
                }];
            for (n, strip) in strips.iter().enumerate() {
                assert_eq!(strip().unwrap().output_path, o);

                fs::write(&output, b"mine").unwrap();
                assert!(strip().is_err(), "strip {n}");
                assert_eq!(fs::read(&output).unwrap(), b"mine", "strip {n}");
                assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "temp left");
                fs::remove_file(&output).unwrap();
            }
        }
    }

    /// A step that fails after the copy deletes its own file only.
    #[test]
    fn a_failed_selective_strip_leaves_the_folder_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("broken.png");
        let output = dir.path().join("broken_stripped.png");
        fs::write(&input, b"not a png").unwrap();
        for taken in [false, true] {
            if taken {
                fs::write(&output, b"mine").unwrap();
            }
            let (i, o) = (input.to_str().unwrap(), output.to_str().unwrap());
            assert!(strip_metadata_selective(i, o, GPS_ONLY).is_err());
            assert_eq!(fs::read(&output).ok(), taken.then(|| b"mine".to_vec()));
            let files = fs::read_dir(dir.path()).unwrap().count();
            assert_eq!(files, 1 + usize::from(taken), "temp left");
        }
    }

    /// Strips `photo.jpg` and optimizes `small.png`, both locked by `lock`. `fs::copy` copies a
    /// lock too, and the locked temporary file stayed behind with the location in it.
    fn locked_photos_are_done_without_leftovers(lock: fn(&Path, bool)) {
        use crate::image::compress::{compress_batch, QualityPreset};
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.jpg");
        fs::write(&photo, jpeg_with_gps_in_thumbnail_ifd()).unwrap();
        // Any re-encode is larger than this 1x1 picture, so Optimize copies it.
        let small = dir.path().join("small.png");
        image::RgbImage::new(1, 1).save(&small).unwrap();
        let list = |p: &Path| [p.to_str().unwrap().to_string()];
        let optimize = |gps| {
            let preset = QualityPreset::Balanced;
            compress_batch(&list(&small), preset, None, None, "_c", gps).remove(0)
        };
        fs::rename(optimize(false).output_path, &small).unwrap();
        let past = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        for path in [&photo, &small] {
            crate::image::io::set_mtime(path, past).unwrap();
            lock(path, true);
        }

        let stripped = strip_selective_batch(&list(&photo), GPS_ONLY, None).remove(0);
        let optimized = optimize(true);
        let still_locked = [&photo, &small].map(|p| fs::File::options().write(true).open(p));
        let files = fs::read_dir(dir.path()).unwrap().count();
        for path in [&photo, &small] {
            lock(path, false); // or the folder cannot be deleted
        }

        assert_eq!((stripped.error, optimized.error), (None, None));
        assert!(!may_have_gps(&stripped.output_path));
        assert!(optimized.already_optimal);
        assert_eq!(files, 4, "temp left");
        assert!(still_locked.iter().all(|open| open.is_err()));
        assert_eq!(fs::read(&photo).unwrap(), jpeg_with_gps_in_thumbnail_ifd());
        for output in [stripped.output_path, optimized.output_path] {
            let meta = fs::metadata(&output).unwrap();
            assert_eq!(meta.modified().unwrap(), past);
            assert!(!meta.permissions().readonly(), "{output}");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let others = meta.permissions().mode() & 0o077;
                assert_eq!(others, 0, "{output}: a private photo became readable");
            }
        }
    }

    #[test]
    fn read_only_photos_are_done_without_leftovers() {
        locked_photos_are_done_without_leftovers(|path, on| {
            #[cfg(unix)]
            let permissions = {
                use std::os::unix::fs::PermissionsExt;
                fs::Permissions::from_mode(if on { 0o400 } else { 0o600 })
            };
            #[cfg(windows)]
            let permissions = {
                let mut permissions = fs::metadata(path).unwrap().permissions();
                permissions.set_readonly(on);
                permissions
            };
            fs::set_permissions(path, permissions).unwrap();
        });
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn photos_locked_in_finder_are_done_without_leftovers() {
        locked_photos_are_done_without_leftovers(|path, on| {
            use std::os::unix::fs::PermissionsExt;
            if on {
                fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
            }
            let flag = if on { "uchg" } else { "nouchg" };
            let mut chflags = std::process::Command::new("chflags");
            assert!(chflags.arg(flag).arg(path).status().unwrap().success());
        });
    }
}
