use base64::Engine;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use memmap2::Mmap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;
use std::time::SystemTime;

pub(crate) const MAX_FILE_SIZE: u64 = 100 * 1024 * 1024;

pub(crate) const IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "heic", "heif", "tiff", "tif", "bmp", "gif", "avif", "jxl",
];

/// Largest output side for resize targets and PDF page renders (mirrored as
/// MAX_DIMENSION in src/lib/features/optimize/resize.ts). Not a decode limit.
pub(crate) const MAX_IMAGE_DIMENSION: u32 = 8192;

/// Pixel budget for every decode path (mozjpeg, image crate, HEIC, JXL):
/// fits a 102 MP Fuji GFX100 photo, refuses a crafted 60000x60000 header
/// before any pixel buffer is allocated.
pub(crate) const MAX_DECODE_PIXELS: u64 = 120_000_000;

/// Also counts the image against the global in-flight budget (may block)
/// when called inside `budget::with_decode_budget`.
pub(crate) fn check_decode_budget(width: u32, height: u32) -> Result<(), String> {
    let pixels = width as u64 * height as u64;
    if pixels > MAX_DECODE_PIXELS {
        return Err(format!(
            "image {width}x{height} exceeds the {} MP decode limit",
            MAX_DECODE_PIXELS / 1_000_000
        ));
    }
    crate::image::budget::reserve(pixels);
    Ok(())
}

pub(crate) fn decode_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    // 8 bytes/pixel: a 16-bit RGBA PNG/TIFF at the full pixel budget.
    limits.max_alloc = Some(MAX_DECODE_PIXELS * 8);
    limits
}

/// Threshold for using memory-mapped I/O instead of reading into RAM.
/// 10MB+ files benefit from mmap as OS handles caching better.
const MMAP_THRESHOLD: u64 = 10 * 1024 * 1024;

/// Read file contents via memory mapping for large files (>10MB).
/// Falls back to regular read for smaller files or if mmap fails.
pub(crate) fn read_file_mmap_or_default(path: &str) -> Result<Vec<u8>, std::io::Error> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    if size >= MMAP_THRESHOLD {
        // Safety: we immediately copy the mmap contents to owned memory
        // and the Mmap is dropped after. This is safe.
        unsafe {
            let mmap = Mmap::map(&file)?;
            return Ok(mmap.to_vec());
        }
    }
    fs::read(path)
}

pub(crate) fn ext_lowercase(path: &str) -> Option<String> {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
}

fn decode_jxl(path: &str) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
    let data = read_file_mmap_or_default(path)?;
    let image = jxl_oxide::JxlImage::builder()
        .read(std::io::Cursor::new(&data))
        .map_err(|e| e.to_string())?;
    check_decode_budget(image.width(), image.height())?;
    let render = image.render_frame(0).map_err(|e| e.to_string())?;
    let fb = render.image_all_channels();
    let (w, h, ch) = (fb.width(), fb.height(), fb.channels());
    let buf = fb.buf();

    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;

    match ch {
        1 => {
            let pixels: Vec<u8> = buf.iter().map(|&v| to_u8(v)).collect();
            Ok(image::DynamicImage::ImageLuma8(
                image::GrayImage::from_raw(w as u32, h as u32, pixels)
                    .ok_or("failed to create grayscale image")?,
            ))
        }
        3 => {
            let pixels: Vec<u8> = buf.iter().map(|&v| to_u8(v)).collect();
            Ok(image::DynamicImage::ImageRgb8(
                image::RgbImage::from_raw(w as u32, h as u32, pixels)
                    .ok_or("failed to create RGB image")?,
            ))
        }
        4 => {
            let pixels: Vec<u8> = buf.iter().map(|&v| to_u8(v)).collect();
            Ok(image::DynamicImage::ImageRgba8(
                image::RgbaImage::from_raw(w as u32, h as u32, pixels)
                    .ok_or("failed to create RGBA image")?,
            ))
        }
        _ => Err(format!("unsupported JXL channel count: {ch}").into()),
    }
}

pub(crate) fn exif_orientation(path: &str) -> Orientation {
    fn inner(path: &str) -> Option<Orientation> {
        let file = fs::File::open(path).ok()?;
        let exif = exif::Reader::new()
            .read_from_container(&mut BufReader::new(file))
            .ok()?;
        let field = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?;
        Orientation::from_exif(field.value.get_uint(0)? as u8)
    }
    inner(path).unwrap_or(Orientation::NoTransforms)
}

/// Whether the first page of a TIFF says its colours are already multiplied by the alpha
/// (ExtraSamples 1, "associated alpha"), which the tiff crate does not report.
/// shortcut: BigTIFF and files over 100 MB count as not multiplied (the exif crate reads the
/// whole file, classic TIFF only); read the tag here if one turns up. Every tool that writes
/// an image refuses files that large.
fn is_premultiplied_tiff(path: &str) -> bool {
    fn inner(path: &str) -> Option<u32> {
        checked_size(path).ok()?;
        let file = File::open(path).ok()?;
        // A broken tag or a ninth page must not hide the first page's tags.
        let exif = exif::Reader::new()
            .continue_on_error(true)
            .read_from_container(&mut BufReader::new(file))
            .or_else(|e| e.distill_partial_result(|_| ()))
            .ok()?;
        let extra_samples = exif::Tag(exif::Context::Tiff, 338);
        let field = exif.get_field(extra_samples, exif::In::PRIMARY)?;
        field.value.get_uint(0)
    }
    inner(path) == Some(1)
}

/// Divides the colours of RGBA samples by their alpha. Clear pixels stay as they are.
pub(crate) fn unpremultiply<T: Copy + Into<f64>>(rgba: &mut [T], max: f64, to: fn(f64) -> T) {
    for [r, g, b, a] in rgba.as_chunks_mut::<4>().0 {
        let a: f64 = (*a).into();
        if a > 0.0 && a < max {
            for c in [r, g, b] {
                *c = to(((*c).into() * max / a).min(max));
            }
        }
    }
}

/// `DynamicImage::from_decoder` with an error people can act on for the bit order
/// TIFF files used before 1992, which the tiff crate cannot read. The crate gives
/// the same error for damaged data, and as a plain I/O error without the format.
fn decode_image(
    decoder: impl ImageDecoder,
    format: Option<ImageFormat>,
) -> Result<DynamicImage, Box<dyn std::error::Error>> {
    DynamicImage::from_decoder(decoder).map_err(|e| {
        if format == Some(ImageFormat::Tiff) && e.to_string().contains("LZW") {
            "this TIFF uses an old or damaged LZW compression that ReVault cannot read. \
             Open it in another app and save it again as PNG or TIFF"
                .into()
        } else {
            e.into()
        }
    })
}

/// Decodes and applies EXIF orientation, so every consumer (compress,
/// convert, resize, thumbnails, dedupe) sees the image upright: encoders
/// never copy the Exif tag that would otherwise rotate it on display.
pub fn open_image(path: &str) -> Result<DynamicImage, Box<dyn std::error::Error>> {
    match ext_lowercase(path).as_deref() {
        // The image crate has no AVIF decoder (`avif` is encode only); the OS one
        // that reads HEIC reads AVIF too.
        Some("heic") | Some("heif") | Some("avif") => {
            // Native decoders return raw pixels; orientation lives in the Exif.
            let mut img = crate::image::heic::decode_heic(path)?;
            img.apply_orientation(exif_orientation(path));
            Ok(img)
        }
        // jxl-oxide applies container orientation during render.
        Some("jxl") => decode_jxl(path),
        _ => {
            let file = fs::File::open(path)?;
            let mut reader = ImageReader::new(BufReader::new(file)).with_guessed_format()?;
            reader.limits(decode_limits());
            let format = reader.format();
            let is_jpeg = format == Some(ImageFormat::Jpeg);
            let is_bmp = format == Some(ImageFormat::Bmp);
            let is_tiff = format == Some(ImageFormat::Tiff);
            let mut decoder = reader.into_decoder()?;
            // from_decoder does not enforce max_alloc, so check the header here.
            let (w, h) = decoder.dimensions();
            check_decode_budget(w, h)?;
            let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
            // The image crate reports CMYK JPEGs as RGB (it converts them, ignoring
            // the profile), so a CMYK ICC profile is the sign to look for.
            let cmyk_icc = is_jpeg
                .then(|| decoder.icc_profile().ok().flatten())
                .flatten()
                .filter(|icc| icc.get(16..20) == Some(b"CMYK"));
            // Before the decode, so the file and the pixels are never in memory together.
            let premultiplied =
                is_tiff && decoder.color_type().has_alpha() && is_premultiplied_tiff(path);
            let mut img = match cmyk_icc {
                Some(icc) => crate::image::codec::decode_cmyk_jpeg(path, &icc)?,
                None => decode_image(decoder, format)?,
            };
            if premultiplied {
                match &mut img {
                    DynamicImage::ImageRgba8(i) => unpremultiply(i, 255.0, |v| v.round() as u8),
                    DynamicImage::ImageRgba16(i) => unpremultiply(i, 65535.0, |v| v.round() as u16),
                    DynamicImage::ImageRgba32F(i) => unpremultiply(i, 1.0, |v| v as f32),
                    _ => {} // The tiff crate reads no other layout with alpha.
                }
            }
            // Some programs declare an alpha channel in a BMP and never fill it in.
            if is_bmp
                && img
                    .as_rgba8()
                    .is_some_and(|i| i.pixels().all(|p| p[3] == 0))
            {
                img = img.into_rgb8().into();
            }
            img.apply_orientation(orientation);
            Ok(img)
        }
    }
}

pub(crate) fn write_preserving_timestamps(
    input_path: &str,
    output_path: &str,
    data: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let mtime = fs::metadata(input_path)?.modified()?;
    fs::write(output_path, data)?;
    set_mtime(output_path, mtime)?;
    Ok(())
}

/// `fs::copy`, except that a read-only file, or one locked in Finder, comes out writable:
/// the copy keeps the lock, and then it cannot be edited or, on some systems, deleted.
pub(crate) fn copy_unlocked(input_path: &str, output_path: &str) -> std::io::Result<()> {
    let meta = fs::metadata(input_path)?;
    let locked = meta.permissions().readonly();
    #[cfg(target_os = "macos")]
    let locked = {
        const UF_IMMUTABLE: u32 = 0x2; // <sys/stat.h>
        locked || std::os::macos::fs::MetadataExt::st_flags(&meta) & UF_IMMUTABLE != 0
    };
    if !locked {
        fs::copy(input_path, output_path)?;
        return Ok(());
    }
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    // A private photo stays private.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(meta.permissions().mode() | 0o200);
    }
    let mut output = options.open(output_path)?;
    std::io::copy(&mut File::open(input_path)?, &mut output)?;
    output.set_modified(meta.modified()?)
}

/// Sets only the modification time; the access time is left untouched.
pub(crate) fn set_mtime(path: impl AsRef<Path>, mtime: SystemTime) -> std::io::Result<()> {
    File::options().write(true).open(path)?.set_modified(mtime)
}

pub(crate) fn checked_size(path: &str) -> Result<u64, Box<dyn std::error::Error>> {
    let size = fs::metadata(path)?.len();
    if size > MAX_FILE_SIZE {
        return Err("file exceeds 100 MB limit".into());
    }
    Ok(size)
}

/// Plain RGB for whatever has no alpha (JPEG, PDF pages): into_rgb8 alone would drop
/// the alpha and show the colours hidden under clear pixels, with hard edges.
pub(crate) fn flatten_alpha_over_white(img: DynamicImage) -> image::RgbImage {
    if !img.color().has_alpha() {
        return img.into_rgb8();
    }
    flatten_alpha_over(&img.into_rgba8(), 255)
}

/// `background` is a shade of gray, 0 black to 255 white.
pub(crate) fn flatten_alpha_over(rgba: &image::RgbaImage, background: u8) -> image::RgbImage {
    let (w, h) = rgba.dimensions();
    let mut out = image::RgbImage::new(w, h);
    for (dst, src) in out.pixels_mut().zip(rgba.pixels()) {
        let a = src[3] as u32;
        for c in 0..3 {
            dst[c] = ((src[c] as u32 * a + background as u32 * (255 - a) + 127) / 255) as u8;
        }
    }
    out
}

pub(crate) fn decode_rgb(
    path: &str,
) -> Result<(usize, usize, Vec<u8>), Box<dyn std::error::Error>> {
    let rgb = flatten_alpha_over_white(open_image(path)?);
    Ok((rgb.width() as usize, rgb.height() as usize, rgb.into_raw()))
}

/// The most a thumbnail measures on its longest side, whatever the page asks for.
const MAX_THUMBNAIL: u32 = 512;

pub fn generate_thumbnail(path: &str, max_size: u32) -> Result<String, Box<dyn std::error::Error>> {
    crate::paths::validate_input_path(path, false)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    let max_size = max_size.clamp(1, MAX_THUMBNAIL);
    // Thumbnail IPC calls arrive concurrently; hold the decode until encoded.
    crate::image::budget::with_interactive_budget(|| {
        let img = crate::image::codec::decode_jpeg_scaled(path, max_size)
            .map_or_else(|| open_image(path), Ok)?;
        // Blend first: shrinking mixes the colours under clear pixels into the edges.
        let img = if img.color().has_alpha() {
            flatten_alpha_over_white(img).into()
        } else {
            img
        };
        let thumb = img.thumbnail(max_size, max_size).into_rgb8();
        let (w, h) = (thumb.width() as usize, thumb.height() as usize);
        let jpeg_bytes = crate::image::codec::encode_jpeg_bytes(w, h, thumb.as_raw(), 60.0)?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&jpeg_bytes);
        Ok(format!("data:image/jpeg;base64,{b64}"))
    })
}

pub fn read_dimensions(path: &str) -> Result<(u32, u32), Box<dyn std::error::Error>> {
    crate::paths::validate_input_path(path, false)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    let ext = ext_lowercase(path).unwrap_or_default();
    if matches!(ext.as_str(), "heic" | "heif" | "avif") {
        let img = crate::image::budget::with_interactive_budget(|| open_image(path))?;
        return Ok((img.width(), img.height()));
    }
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let (w, h) = decoder.dimensions();
    // Report the upright size open_image will produce.
    let swapped = matches!(
        decoder.orientation().unwrap_or(Orientation::NoTransforms),
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    Ok(if swapped { (h, w) } else { (w, h) })
}

/// 8x8 little-endian TIFF with one strip: `tags` adds the kind of pixels to the common ones.
#[cfg(test)]
fn tiff_8x8(tags: &[(u16, u16)], data: &[u8]) -> Vec<u8> {
    // Width, height, rows per strip, strip length and offset.
    let mut tags = [
        tags,
        &[(256, 8), (257, 8), (278, 8), (279, data.len() as u16)],
    ]
    .concat();
    tags.push((273, 8 + 2 + (tags.len() as u16 + 1) * 12 + 4));
    tags.sort();
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    tiff.extend((tags.len() as u16).to_le_bytes());
    for (tag, value) in tags {
        tiff.extend(tag.to_le_bytes());
        tiff.extend([3, 0, 1, 0, 0, 0]); // one SHORT
        tiff.extend(value.to_le_bytes());
        tiff.extend([0; 2]);
    }
    tiff.extend([0; 4]);
    tiff.extend(data);
    tiff
}

/// 8x8 gray TIFF packed the pre-TIFF 6.0 way: LZW codes lowest bit first.
#[cfg(test)]
pub(crate) fn old_style_lzw_tiff() -> Vec<u8> {
    let mut data = vec![0u8; 75];
    let codes = std::iter::once(256).chain([255; 64]).chain([257]);
    for (i, code) in codes.enumerate() {
        for bit in (0..9).filter(|b| code >> b & 1 == 1) {
            data[(i * 9 + bit) / 8] |= 1 << ((i * 9 + bit) % 8);
        }
    }
    // Bits, LZW, min-is-black.
    tiff_8x8(&[(258, 8), (259, 5), (262, 1)], &data)
}

/// 8x8 uncompressed RGBA TIFF of one pixel's little-endian bytes; 32 bits are floats.
/// `extra_samples` 1 says the colours are premultiplied, 2 that they are not.
#[cfg(test)]
pub(crate) fn rgba_tiff(extra_samples: u16, bits: u16, pixel: &[u8]) -> Vec<u8> {
    let format = if bits == 32 { 3 } else { 1 };
    let tags = [
        (258, bits),
        (259, 1),
        (262, 2),
        (277, 4),
        (338, extra_samples),
        (339, format),
    ];
    tiff_8x8(&tags, &pixel.repeat(64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_style_lzw_tiff_says_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scan.tif");
        let tiff = old_style_lzw_tiff();
        assert_eq!(tiff[110..114], [0x00, 0xff, 0xfd, 0xfb]);
        fs::write(&path, tiff).unwrap();

        let err = open_image(path.to_str().unwrap()).unwrap_err();
        assert_eq!(
            err.to_string(),
            "this TIFF uses an old or damaged LZW compression that ReVault cannot read. \
             Open it in another app and save it again as PNG or TIFF"
        );
    }

    #[test]
    fn uncompressed_tiff_opens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scan.tif");
        let img = image::GrayImage::from_fn(8, 8, |x, y| image::Luma([(x * 8 + y) as u8]));
        img.save(&path).unwrap();
        let opened = open_image(path.to_str().unwrap()).unwrap();
        assert_eq!(opened.into_luma8(), img);
    }

    fn open_bytes(tiff: Vec<u8>) -> DynamicImage {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logo.tif");
        fs::write(&path, tiff).unwrap();
        open_image(path.to_str().unwrap()).unwrap()
    }

    #[test]
    fn premultiplied_tiff_keeps_its_colours() {
        let first = |extra, pixel: [u8; 4]| {
            let img = open_bytes(rgba_tiff(extra, 8, &pixel));
            img.as_rgba8().expect("8-bit RGBA").get_pixel(0, 0).0
        };
        assert_eq!(first(1, [100, 50, 25, 128]), [199, 100, 50, 128]);
        // A colour above its alpha is invalid: full, not wrapped round.
        assert_eq!(first(1, [200, 50, 25, 128]), [255, 100, 50, 128]);
        for (extra, pixel) in [
            (1, [100, 50, 25, 0]),
            (1, [200, 100, 50, 255]),
            (2, [200, 100, 50, 128]),
        ] {
            assert_eq!(first(extra, pixel), pixel, "ExtraSamples {extra}");
        }
    }

    #[test]
    fn premultiplied_tiff_keeps_its_depth() {
        let pixel = [25_700u16, 12_850, 6_425, 32_896].map(u16::to_le_bytes);
        let img = open_bytes(rgba_tiff(1, 16, pixel.as_flattened()));
        let first = img.as_rgba16().expect("16-bit RGBA").get_pixel(0, 0).0;
        assert_eq!(first, [51_199, 25_600, 12_800, 32_896]);

        let pixel = [0.25f32, 0.125, 0.0, 0.5].map(f32::to_le_bytes);
        let img = open_bytes(rgba_tiff(1, 32, pixel.as_flattened()));
        let first = img.as_rgba32f().expect("float RGBA").get_pixel(0, 0).0;
        assert_eq!(first, [0.5, 0.25, 0.0, 0.5]);
    }

    /// The exif crate stops at a broken directory or after 8 pages; the first page still counts.
    #[test]
    fn premultiplied_tiff_with_a_broken_second_page_keeps_its_colours() {
        let mut tiff = rgba_tiff(1, 8, &[100, 50, 25, 128]);
        let next_page = 8 + 2 + 12 * tiff[8] as usize;
        tiff[next_page..next_page + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(open_bytes(tiff).into_rgba8()[(0, 0)].0, [199, 100, 50, 128]);
    }

    #[test]
    fn write_preserving_timestamps_copies_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("input.bin");
        let output = dir.path().join("output.bin");

        fs::write(&input, b"hello").unwrap();

        let past = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        set_mtime(&input, past).unwrap();

        write_preserving_timestamps(input.to_str().unwrap(), output.to_str().unwrap(), b"world")
            .unwrap();

        assert_eq!(fs::metadata(&output).unwrap().modified().unwrap(), past);
    }

    #[test]
    fn generate_thumbnail_returns_data_uri() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.jpg");

        let img = image::RgbImage::from_fn(200, 200, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
        });
        img.save(&path).unwrap();

        let result = generate_thumbnail(path.to_str().unwrap(), 80).unwrap();
        assert!(result.starts_with("data:image/jpeg;base64,"));
        assert!(result.len() > 30);
    }

    #[test]
    fn a_thumbnail_measures_what_is_asked_up_to_a_cap() {
        let dir = tempfile::tempdir().unwrap();
        // PNG decodes whole; JPEG takes the scaled path.
        for name in ["big.png", "big.jpg"] {
            let path = dir.path().join(name);
            image::RgbImage::new(1200, 600).save(&path).unwrap();
            for (asked, want) in [(0, 1), (80, 80), (400, 400), (u32::MAX, MAX_THUMBNAIL)] {
                let url = generate_thumbnail(path.to_str().unwrap(), asked).unwrap();
                let jpeg = base64::engine::general_purpose::STANDARD
                    .decode(url.strip_prefix("data:image/jpeg;base64,").unwrap())
                    .unwrap();
                assert_eq!(image::load_from_memory(&jpeg).unwrap().width(), want);
            }
        }
    }

    #[test]
    fn dimensions_jpeg_returns_correct_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.jpg");
        image::RgbImage::new(320, 240).save(&path).unwrap();
        let (w, h) = read_dimensions(path.to_str().unwrap()).unwrap();
        assert_eq!((w, h), (320, 240));
    }

    #[test]
    fn dimensions_png_returns_correct_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.png");
        image::RgbaImage::new(100, 200).save(&path).unwrap();
        let (w, h) = read_dimensions(path.to_str().unwrap()).unwrap();
        assert_eq!((w, h), (100, 200));
    }

    #[test]
    fn exif_rotated_jpeg_decodes_and_compresses_upright() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rotated.jpg");
        image::RgbImage::new(40, 20).save(&path).unwrap();
        let mut md = little_exif::metadata::Metadata::new();
        md.set_tag(little_exif::exif_tag::ExifTag::Orientation(vec![6u16]));
        md.write_to_file(&path).unwrap();
        let p = path.to_str().unwrap();

        // Orientation 6 = Rotate90: 40x20 stored, 20x40 displayed.
        let img = open_image(p).unwrap();
        assert_eq!((img.width(), img.height()), (20, 40));
        assert_eq!(read_dimensions(p).unwrap(), (20, 40));

        let out = dir.path().join("out.jpg");
        crate::image::compress::compress_jpeg(p, out.to_str().unwrap(), 10.0).unwrap();
        assert_eq!(image::image_dimensions(&out).unwrap(), (20, 40));
    }

    #[test]
    fn dimensions_invalid_path_returns_err() {
        assert!(read_dimensions("/nonexistent/x.jpg").is_err());
    }

    #[test]
    fn decode_budget_accepts_100mp_photos_and_refuses_bomb_headers() {
        assert!(check_decode_budget(12_288, 8_192).is_ok()); // Fuji GFX100, 102 MP
        assert!(check_decode_budget(9000, 2).is_ok());
        assert!(check_decode_budget(60_000, 60_000).is_err());
        assert!(check_decode_budget(u32::MAX, u32::MAX).is_err());
    }

    #[test]
    fn png_wider_than_8192_px_decodes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.png");
        image::RgbImage::new(9000, 2).save(&path).unwrap();
        let img = open_image(path.to_str().unwrap()).unwrap();
        assert_eq!((img.width(), img.height()), (9000, 2));
    }

    #[test]
    fn png_bomb_header_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bomb.png");
        image::RgbImage::new(16, 16).save(&path).unwrap();
        // Rewrite IHDR to 60000x60000 and fix its CRC so only the budget refuses it.
        let mut data = fs::read(&path).unwrap();
        data[16..24].copy_from_slice(&[0, 0, 0xEA, 0x60, 0, 0, 0xEA, 0x60]);
        let crc = !data[12..29].iter().fold(!0u32, |mut c, &b| {
            c ^= b as u32;
            for _ in 0..8 {
                c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
            }
            c
        });
        data[29..33].copy_from_slice(&crc.to_be_bytes());
        fs::write(&path, data).unwrap();
        let err = open_image(path.to_str().unwrap()).unwrap_err();
        assert!(err.to_string().contains("decode limit"), "got: {err}");
    }

    #[test]
    fn exif_rotated_jpeg_taller_than_8192_px_decodes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("portrait.jpg");
        image::RgbImage::new(9000, 2).save(&path).unwrap();
        let mut md = little_exif::metadata::Metadata::new();
        md.set_tag(little_exif::exif_tag::ExifTag::Orientation(vec![6u16]));
        md.write_to_file(&path).unwrap();
        let img = open_image(path.to_str().unwrap()).unwrap();
        assert_eq!((img.width(), img.height()), (2, 9000));
    }
}
