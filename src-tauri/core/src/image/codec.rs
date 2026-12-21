use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder};
use img_parts::ImageICC;
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use std::borrow::Cow;
use std::io::Cursor;

use crate::image::io::{
    check_decode_budget, decode_limits, decode_rgb, exif_orientation, ext_lowercase,
    read_file_mmap_or_default,
};

/// Read JPEG bytes using memory-mapped I/O for large files (>10MB).
/// For smaller files, uses regular read.
fn read_jpeg_bytes(path: &str) -> Result<Vec<u8>, std::io::Error> {
    read_file_mmap_or_default(path)
}

/// Extract a human-readable message from a caught panic payload.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_string())
}

/// Decode input to RGB pixels, preferring mozjpeg for JPEG quality preservation.
pub(crate) fn decode_input_rgb(
    input_path: &str,
) -> Result<(usize, usize, Vec<u8>), Box<dyn std::error::Error>> {
    let is_heic = matches!(
        ext_lowercase(input_path).as_deref(),
        Some("heic") | Some("heif")
    );
    if is_heic {
        return decode_rgb(input_path);
    }

    // Try mozjpeg direct decode (better quality) — falls back to image crate
    let jpeg_result = read_jpeg_bytes(input_path).ok().and_then(|input| {
        // mozjpeg ignores EXIF orientation; rotated photos take the open_image
        // path, which applies it.
        if !input.starts_with(&[0xFF, 0xD8, 0xFF])
            || exif_orientation(input_path) != Orientation::NoTransforms
        {
            return None;
        }
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let dinfo = mozjpeg::Decompress::with_markers(mozjpeg::ALL_MARKERS).from_mem(&input)?;
            check_decode_budget(dinfo.width() as u32, dinfo.height() as u32)?;
            let mut rgb = dinfo.rgb()?;
            let w = rgb.width();
            let h = rgb.height();
            let p: Vec<u8> = rgb.read_scanlines()?;
            rgb.finish()?;
            Ok::<_, Box<dyn std::error::Error + Send + Sync>>((w, h, p))
        })) {
            Ok(Ok(decoded)) => Some(decoded),
            Ok(Err(e)) => {
                eprintln!(
                    "mozjpeg decode failed for {input_path}, falling back to image crate: {e}"
                );
                None
            }
            Err(panic) => {
                eprintln!(
                    "mozjpeg decode panicked for {input_path}, falling back to image crate: {}",
                    panic_message(&panic)
                );
                None
            }
        }
    });

    jpeg_result.map_or_else(|| decode_rgb(input_path), Ok)
}

/// A JPEG decoded by mozjpeg at the smallest DCT scale (1/8 to 1) whose long side
/// still reaches `min_long_side`, upright: no full-size buffer to hold or shrink.
/// `None` for anything else (not a JPEG, CMYK, any decoder error), so the caller
/// decodes it in full with `open_image` instead.
pub(crate) fn decode_jpeg_scaled(path: &str, min_long_side: u32) -> Option<DynamicImage> {
    if !matches!(ext_lowercase(path).as_deref(), Some("jpg" | "jpeg")) {
        return None;
    }
    let data = read_jpeg_bytes(path).ok()?;
    if !data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return None;
    }
    let decoded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut dinfo = mozjpeg::Decompress::new_mem(&data)?;
        // CMYK has to go through its profile (decode_cmyk_jpeg).
        if !matches!(
            dinfo.color_space(),
            mozjpeg::ColorSpace::JCS_YCbCr
                | mozjpeg::ColorSpace::JCS_GRAYSCALE
                | mozjpeg::ColorSpace::JCS_RGB
        ) {
            return Err("not an RGB or gray JPEG".into());
        }
        let (w, h) = (dinfo.width() as u32, dinfo.height() as u32);
        // Full size: a progressive JPEG keeps every coefficient whatever the scale.
        check_decode_budget(w, h)?;
        let long = w.max(h);
        let eighths = (1..8).find(|n| long * n / 8 >= min_long_side).unwrap_or(8);
        dinfo.scale(eighths as u8);
        let mut rgb = dinfo.rgb()?;
        let (sw, sh) = (rgb.width() as u32, rgb.height() as u32);
        let px: Vec<u8> = rgb.read_scanlines()?;
        rgb.finish()?;
        image::RgbImage::from_raw(sw, sh, px).ok_or_else(|| "JPEG size mismatch".into())
    }));
    let decoded: Result<_, Box<dyn std::error::Error + Send + Sync>> = decoded.ok()?;
    let mut img = DynamicImage::ImageRgb8(decoded.ok()?);
    img.apply_orientation(exif_orientation(path));
    Some(img)
}

/// The source's ICC profile, if it is a valid RGB one: a CMYK or gray profile does
/// not describe the RGB pixels we encode (open_image already turned CMYK into sRGB).
/// HEIC and AVIF have none here: their native decoder already draws them in sRGB.
pub(crate) fn rgb_icc_profile(path: &str) -> Option<Vec<u8>> {
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    reader.limits(decode_limits()); // the PNG iCCP chunk is compressed
    let mut decoder = reader.into_decoder().ok()?;
    let icc = decoder.icc_profile().ok()??;
    let profile = ColorProfile::new_from_slice(&icc).ok()?;
    (profile.color_space == DataColorSpace::Rgb).then_some(icc)
}

/// Writes `icc` into encoded JPEG, PNG or WebP bytes, so colours look the same as the source's.
pub(crate) fn embed_icc(
    encoded: Vec<u8>,
    icc: Option<&[u8]>,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let Some(icc) = icc else { return Ok(encoded) };
    let mut image = img_parts::DynImage::from_bytes(encoded.into())?
        .ok_or("cannot add a colour profile to this format")?;
    image.set_icc_profile(Some(img_parts::Bytes::copy_from_slice(icc)));
    Ok(image.encoder().bytes().to_vec())
}

fn pixels_to_srgb(
    icc: &[u8],
    src: &[u8],
    src_layout: Layout,
    dst_layout: Layout,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let transform = ColorProfile::new_from_slice(icc)?.create_transform_8bit(
        src_layout,
        &ColorProfile::new_srgb(),
        dst_layout,
        TransformOptions::default(),
    )?;
    let mut dst = vec![0; src.len() / src_layout.channels() * dst_layout.channels()];
    transform.transform(src, &mut dst)?;
    Ok(dst)
}

/// For encoders that cannot carry a profile (ravif): convert the pixels to sRGB instead.
pub(crate) fn into_srgb(
    img: DynamicImage,
    icc: &[u8],
) -> Result<DynamicImage, Box<dyn std::error::Error>> {
    let (w, h) = (img.width(), img.height());
    let converted = if img.color().has_alpha() {
        let px = pixels_to_srgb(icc, img.into_rgba8().as_raw(), Layout::Rgba, Layout::Rgba)?;
        image::RgbaImage::from_raw(w, h, px).map(DynamicImage::ImageRgba8)
    } else {
        let px = pixels_to_srgb(icc, img.into_rgb8().as_raw(), Layout::Rgb, Layout::Rgb)?;
        image::RgbImage::from_raw(w, h, px).map(DynamicImage::ImageRgb8)
    };
    Ok(converted.ok_or("colour conversion changed the pixel count")?)
}

/// Decodes a CMYK JPEG through its embedded profile to sRGB. The image crate's
/// own CMYK conversion ignores the profile and shifts every colour.
pub(crate) fn decode_cmyk_jpeg(
    path: &str,
    icc: &[u8],
) -> Result<DynamicImage, Box<dyn std::error::Error>> {
    let data = read_jpeg_bytes(path)?;
    let (w, h, mut cmyk, adobe) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let dinfo =
            mozjpeg::Decompress::with_markers(&[mozjpeg::Marker::APP(14)]).from_mem(&data)?;
        let adobe = dinfo.markers().any(|m| m.data.starts_with(b"Adobe"));
        let mut dinfo = dinfo.to_colorspace(mozjpeg::ColorSpace::JCS_CMYK)?;
        let (w, h) = (dinfo.width() as u32, dinfo.height() as u32);
        let px: Vec<u8> = dinfo.read_scanlines()?;
        dinfo.finish()?;
        Ok::<_, Box<dyn std::error::Error>>((w, h, px, adobe))
    }))
    .map_err(|payload| format!("mozjpeg decoder panicked: {}", panic_message(&payload)))??;
    // Photoshop and Apple ImageIO store Adobe CMYK inverted.
    if adobe {
        cmyk.iter_mut().for_each(|v| *v = 255 - *v);
    }
    let rgb = pixels_to_srgb(icc, &cmyk, Layout::Rgba, Layout::Rgb)?;
    let img = image::RgbImage::from_raw(w, h, rgb).ok_or("CMYK JPEG size mismatch")?;
    Ok(DynamicImage::ImageRgb8(img))
}

pub(crate) fn encode_jpeg_bytes(
    width: usize,
    height: usize,
    pixels: &[u8],
    quality: f32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    encode_jpeg_bytes_inner(width, height, pixels, quality, true)
}

fn encode_jpeg_bytes_inner(
    width: usize,
    height: usize,
    pixels: &[u8],
    quality: f32,
    progressive: bool,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    // mozjpeg's C code can panic on invalid state — catch_unwind is required.
    // pixels is an immutable borrow valid for the closure's lifetime.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut cinfo = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
        cinfo.set_size(width, height);
        cinfo.set_quality(quality);
        cinfo.set_optimize_coding(true);
        cinfo.set_use_scans_in_trellis(true);
        if progressive {
            cinfo.set_progressive_mode();
            cinfo.set_optimize_scans(true);
        }
        let mut cinfo = cinfo.start_compress(Vec::new())?;
        cinfo.write_scanlines(pixels)?;
        Ok::<_, Box<dyn std::error::Error>>(cinfo.finish()?)
    }))
    .map_err(|payload| format!("mozjpeg encoder panicked: {}", panic_message(&payload)))?
}

pub(crate) fn encode_webp_bytes(
    img: &image::DynamicImage,
    quality: f32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    // The webp crate reads 8-bit RGB and RGBA only: gray and 16-bit sources are converted.
    let img = match img {
        DynamicImage::ImageRgb8(_) | DynamicImage::ImageRgba8(_) => Cow::Borrowed(img),
        _ if img.color().has_alpha() => Cow::Owned(img.to_rgba8().into()),
        _ => Cow::Owned(img.to_rgb8().into()),
    };
    let encoder = webp::Encoder::from_image(&img)?;
    // webp::WebPConfig::new() returns Result<Self, ()> — libwebp's WebPInitConfig gives no
    // detail beyond pass/fail (it fails on header/lib ABI version mismatch), so there's no
    // payload to surface beyond naming the likely cause.
    let mut config = webp::WebPConfig::new()
        .map_err(|_| "failed to create WebP config (libwebp ABI mismatch?)")?;
    config.quality = quality;
    config.method = 6;
    config.thread_level = 1;
    config.sns_strength = match quality {
        40.0 => 80, // Smallest
        72.0 => 60, // Balanced
        85.0 => 40, // HighQuality
        _ => 60,
    };
    let memory = encoder
        .encode_advanced(&config)
        .map_err(|e| format!("webp encoding failed: {e:?}"))?;
    Ok(memory.to_vec())
}

pub(crate) fn encode_avif_bytes(
    img: &image::DynamicImage,
    quality: f32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    // Speed 6 for every preset: on real photos the slower speeds (2-4) took 1.4-10x
    // longer for the same size (within 3%) and the same SSIM (within 0.003).
    let encoder = ravif::Encoder::new().with_quality(quality).with_speed(6);
    // Use RGB path for opaque images (5-10% smaller — avoids alpha processing overhead).
    // Only use RGBA when the source actually has transparency.
    let encoded = if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let pixels: Vec<ravif::RGBA8> = rgba
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[r, g, b, a]| ravif::RGBA8::new(r, g, b, a))
            .collect();
        encoder
            .with_alpha_quality(100.0)
            .encode_rgba(ravif::Img::new(&pixels, w, h))?
    } else {
        let rgb = img.to_rgb8();
        let pixels: Vec<ravif::RGB8> = rgb
            .as_raw()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[r, g, b]| ravif::RGB8::new(r, g, b))
            .collect();
        encoder.encode_rgb(ravif::Img::new(&pixels, w, h))?
    };
    Ok(encoded.avif_file)
}

/// Re-encodes a PDF-embedded JPEG and returns `(bytes, width, height)`; the
/// caller must update /Width and /Height since large images are downsampled.
/// The component count is preserved (gray stays gray) so the stream still
/// matches its /ColorSpace; CMYK or 16-bit JPEGs are refused.
pub(crate) fn compress_jpeg_data(
    data: &[u8],
    quality: f32,
) -> Result<(Vec<u8>, u32, u32), Box<dyn std::error::Error>> {
    let mut reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    reader.limits(decode_limits());
    let decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    check_decode_budget(w, h)?;
    let gray = match decoder.original_color_type() {
        image::ExtendedColorType::L8 => true,
        image::ExtendedColorType::Rgb8 => false,
        other => return Err(format!("cannot safely re-encode {other:?} JPEG").into()),
    };
    let img = image::DynamicImage::from_decoder(decoder)?;

    // Downsample if largest dimension exceeds 1920px (covers 300 DPI scans)
    let img = {
        let w = img.width();
        let h = img.height();
        if w > 1920 || h > 1920 {
            let scale = 1920.0 / w.max(h) as f32;
            // max(1): a panorama-thin strip must not round to a zero-height image.
            let nw = ((w as f32 * scale) as u32).max(1);
            let nh = ((h as f32 * scale) as u32).max(1);
            use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer};
            let mut small = DynamicImage::new(nw, nh, img.color());
            let lanczos = ResizeAlg::Convolution(FilterType::Lanczos3);
            Resizer::new().resize(&img, &mut small, &ResizeOptions::new().resize_alg(lanczos))?;
            small
        } else {
            img
        }
    };

    let (w, h) = (img.width(), img.height());
    let pixels = if gray {
        img.into_luma8().into_raw()
    } else {
        img.into_rgb8().into_raw()
    };

    // Use mozjpeg on non-Windows, image crate on Windows
    #[cfg(not(target_os = "windows"))]
    let encoded = {
        use std::panic::catch_unwind;
        catch_unwind(|| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
            let mut comp = mozjpeg::Compress::new(if gray {
                mozjpeg::ColorSpace::JCS_GRAYSCALE
            } else {
                mozjpeg::ColorSpace::JCS_RGB
            });
            comp.set_size(w as usize, h as usize);
            comp.set_quality(quality);
            comp.set_optimize_coding(true);
            let mut comp = comp.start_compress(Vec::new())?;
            comp.write_scanlines(&pixels)?;
            Ok(comp.finish()?)
        })
        .map_err(|payload| format!("mozjpeg panicked: {}", panic_message(&payload)))??
    };

    #[cfg(target_os = "windows")]
    let encoded = {
        use image::codecs::jpeg::JpegEncoder;
        let color = if gray {
            image::ExtendedColorType::L8
        } else {
            image::ExtendedColorType::Rgb8
        };
        let mut buf = Vec::new();
        JpegEncoder::new_with_quality(&mut buf, quality as u8).encode(&pixels, w, h, color)?;
        buf
    };

    if encoded.len() < data.len() {
        Ok((encoded, w, h))
    } else {
        Err("re-encoded is not smaller".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;

    fn create_test_jpeg(path: &str, width: usize, height: usize, quality: f32) {
        let mut pixels = vec![0u8; width * height * 3];
        for y in 0..height {
            for x in 0..width {
                let i = (y * width + x) * 3;
                pixels[i] = (x % 256) as u8;
                pixels[i + 1] = (y % 256) as u8;
                pixels[i + 2] = ((x + y) % 256) as u8;
            }
        }
        let mut cinfo = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
        cinfo.set_size(width, height);
        cinfo.set_quality(quality);
        let mut cinfo = cinfo.start_compress(Vec::new()).unwrap();
        cinfo.write_scanlines(&pixels).unwrap();
        let data = cinfo.finish().unwrap();
        let mut file = fs::File::create(path).unwrap();
        file.write_all(&data).unwrap();
    }

    #[test]
    fn scaled_jpeg_decode_picks_the_smallest_scale_and_stays_upright() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rotated.jpg");
        let p = path.to_str().unwrap();
        create_test_jpeg(p, 400, 200, 90.0);
        // 400 * 1/8 = 50 covers 40; 400 * 2/8 = 100 is the first to cover 60.
        assert_eq!(decode_jpeg_scaled(p, 40).unwrap().width(), 50);
        assert_eq!(decode_jpeg_scaled(p, 60).unwrap().width(), 100);
        // Smaller than asked: decoded at full size.
        assert_eq!(decode_jpeg_scaled(p, 1000).unwrap().width(), 400);

        let mut md = little_exif::metadata::Metadata::new();
        md.set_tag(little_exif::exif_tag::ExifTag::Orientation(vec![6u16]));
        md.write_to_file(&path).unwrap();
        let img = decode_jpeg_scaled(p, 40).unwrap();
        assert_eq!((img.width(), img.height()), (25, 50));
    }

    #[test]
    fn scaled_jpeg_decode_leaves_other_files_to_the_full_decode() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        image::RgbImage::new(64, 64).save(&png).unwrap();
        let corrupt = dir.path().join("corrupt.jpg");
        fs::write(
            &corrupt,
            [0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', 0, 0, 0xFF],
        )
        .unwrap();
        let cmyk = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/cmyk_generic.jpg"
        );
        for path in [png.to_str().unwrap(), corrupt.to_str().unwrap(), cmyk] {
            assert!(decode_jpeg_scaled(path, 16).is_none(), "{path}");
        }
        assert!(crate::image::io::open_image(cmyk).is_ok());
    }

    #[test]
    fn encode_webp_bytes_takes_gray_and_16_bit_sources_and_keeps_alpha() {
        let half = image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 200, 200, 128]));
        let src = DynamicImage::ImageRgba8(half);
        for img in [
            DynamicImage::ImageLuma8(src.to_luma8()),
            DynamicImage::ImageLumaA8(src.to_luma_alpha8()),
            DynamicImage::ImageLuma16(src.to_luma16()),
            DynamicImage::ImageLumaA16(src.to_luma_alpha16()),
            DynamicImage::ImageRgb16(src.to_rgb16()),
            DynamicImage::ImageRgba16(src.to_rgba16()),
        ] {
            let kind = img.color();
            let webp = encode_webp_bytes(&img, 85.0).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
            let out = image::load_from_memory(&webp).unwrap();
            assert_eq!(out.color().has_alpha(), kind.has_alpha(), "{kind:?}");
            let [r, _, _, a] = out.to_rgba8().get_pixel(4, 4).0;
            assert!(r.abs_diff(200) <= 3, "{kind:?}: {r}");
            assert_eq!(a, if kind.has_alpha() { 128 } else { 255 }, "{kind:?}");
        }
    }

    #[test]
    fn into_srgb_converts_display_p3_pixels() {
        // sRGB #ff0000 is (234, 51, 35) in Display P3.
        let icc = moxcms::ColorProfile::new_display_p3().encode().unwrap();
        let p3 = image::RgbImage::from_pixel(2, 2, image::Rgb([234, 51, 35]));
        let srgb = into_srgb(DynamicImage::ImageRgb8(p3), &icc)
            .unwrap()
            .to_rgb8();
        let got = srgb.get_pixel(1, 1).0;
        let off = got
            .iter()
            .zip([255u8, 0, 0])
            .map(|(g, w)| g.abs_diff(w))
            .max();
        assert!(off <= Some(3), "{got:?}");
    }

    #[test]
    fn compress_jpeg_data_rejects_decompression_bomb_header() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bomb.jpg");
        create_test_jpeg(path.to_str().unwrap(), 16, 16, 90.0);
        let mut data = fs::read(&path).unwrap();
        let sof = data
            .windows(2)
            .position(|w| w[0] == 0xFF && matches!(w[1], 0xC0 | 0xC2))
            .unwrap();
        data[sof + 5..sof + 9].copy_from_slice(&[0xEA, 0x60, 0xEA, 0x60]);

        let err = compress_jpeg_data(&data, 78.0).unwrap_err();
        assert!(err.to_string().contains("decode limit"), "got: {err}");
    }

    #[test]
    fn compress_jpeg_data_downsamples_sides_over_8192_px() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.jpg");
        create_test_jpeg(path.to_str().unwrap(), 9000, 4, 90.0);
        let data = fs::read(&path).unwrap();

        let (_, w, h) = compress_jpeg_data(&data, 78.0).unwrap();
        assert_eq!((w, h), (1920, 1));

        let gray = dir.path().join("gray.jpg");
        image::GrayImage::from_fn(4000, 3000, |x, y| image::Luma([((x + y) / 32 % 256) as u8]))
            .save(&gray)
            .unwrap();
        let (out, w, h) = compress_jpeg_data(&fs::read(&gray).unwrap(), 78.0).unwrap();
        assert_eq!((w, h), (1920, 1440));
        let decoded = image::load_from_memory(&out).unwrap();
        assert_eq!(decoded.color(), image::ColorType::L8, "gray must stay gray");
    }
}
