use fast_image_resize::images::Image;
use fast_image_resize::{ResizeAlg, ResizeOptions, Resizer};
use image::DynamicImage;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tempfile::TempPath;

use crate::image::budget::{check_cancelled, par_map, reserve, tracked, weigh, AVIF_WEIGHT};
use crate::image::codec::{
    embed_icc, encode_avif_bytes, encode_jpeg_bytes, encode_webp_bytes, into_srgb, rgb_icc_profile,
};
use crate::image::compress::{detect_format, refuse_animated, OutputFormat, QualityPreset};
use crate::image::io::{
    checked_size, flatten_alpha_over_white, open_image, write_preserving_timestamps,
    MAX_DECODE_PIXELS, MAX_IMAGE_DIMENSION,
};
use crate::paths::{install_temp_output, temporary_output_path};
use crate::privacy;
use crate::Error;

fn encode_jpeg_mozjpeg(
    img: image::DynamicImage,
    quality: f32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let rgb = flatten_alpha_over_white(img);
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    encode_jpeg_bytes(w, h, rgb.as_raw(), quality)
}

#[derive(Clone, Serialize, Deserialize)]
pub enum ResizeMode {
    /// Inside the box, enlarged to reach it if smaller. The app warns before it enlarges.
    Fit,
    /// Inside the box, never enlarged.
    Shrink,
    Exact,
}

/// Per-format encode quality for an optional quality preset. `None` keeps the
/// historical default of 90.0.
fn resolve_quality(fmt: OutputFormat, preset: Option<QualityPreset>) -> f32 {
    let Some(p) = preset else { return 90.0 };
    match fmt {
        OutputFormat::Jpeg => p.jpeg_quality(),
        OutputFormat::Webp => p.webp_quality(),
        OutputFormat::Avif => p.avif_quality(),
        OutputFormat::Png => 90.0, // lossless — value is ignored downstream
    }
}

#[derive(Serialize)]
pub struct ResizeResult {
    pub input_path: String,
    pub output_path: String,
    pub original_width: u32,
    pub original_height: u32,
    pub new_width: u32,
    pub new_height: u32,
    pub original_size: u64,
    pub resized_size: u64,
    pub error: Option<String>,
}

impl ResizeResult {
    fn err(input: &str, msg: String) -> Self {
        Self {
            input_path: input.to_string(),
            output_path: String::new(),
            original_width: 0,
            original_height: 0,
            new_width: 0,
            new_height: 0,
            original_size: fs::metadata(input).map(|m| m.len()).unwrap_or(0),
            resized_size: 0,
            error: Some(msg),
        }
    }
}

fn fit_dimensions(src_w: u32, src_h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let ratio = (max_w as f64 / src_w as f64).min(max_h as f64 / src_h as f64);
    let w = ((src_w as f64 * ratio).round() as u32).max(1);
    let h = ((src_h as f64 * ratio).round() as u32).max(1);
    (w, h)
}

fn fast_resize(
    img: &DynamicImage,
    width: u32,
    height: u32,
) -> Result<DynamicImage, Box<dyn std::error::Error>> {
    let src = img.to_rgba8();
    let src_view = fast_image_resize::images::ImageRef::new(
        img.width(),
        img.height(),
        src.as_raw(),
        fast_image_resize::PixelType::U8x4,
    )?;
    let mut dst = Image::new(width, height, fast_image_resize::PixelType::U8x4);
    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(
        fast_image_resize::FilterType::Lanczos3,
    ));
    resizer.resize(&src_view, &mut dst, &options)?;

    let buf = image::RgbaImage::from_raw(width, height, dst.into_vec())
        .ok_or("failed to reconstruct image from resized buffer")?;
    Ok(DynamicImage::ImageRgba8(buf))
}

pub(crate) fn resize_image(
    input: &str,
    output: &str,
    width: u32,
    height: u32,
    mode: &ResizeMode,
    preset: Option<QualityPreset>,
    strip_gps: bool,
) -> Result<ResizeResult, Box<dyn std::error::Error>> {
    if width == 0 || height == 0 {
        return Err("target width and height must be greater than zero".into());
    }
    // Trust boundary: an IPC caller could ask for a 100000x100000 canvas.
    if width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(format!(
            "target size must be at most {MAX_IMAGE_DIMENSION}x{MAX_IMAGE_DIMENSION}"
        )
        .into());
    }
    crate::paths::validate_input_path(input, false)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    let original_size = checked_size(input)?;
    let fmt = detect_format(input, true);
    if matches!(fmt, OutputFormat::Avif) {
        weigh(AVIF_WEIGHT);
    }
    // Hold input + output before the decode, so an upscale (up to 67 MP of
    // output) waits for room. HEIC/JXL headers fall through to the decode.
    if let Ok((iw, ih)) = image::ImageReader::open(input)?
        .with_guessed_format()?
        .into_dimensions()
    {
        let pixels = iw as u64 * ih as u64;
        if pixels <= MAX_DECODE_PIXELS {
            reserve(pixels + width as u64 * height as u64);
        }
    }
    let img = open_image(input)?;
    check_cancelled()?;
    let (ow, oh) = (img.width(), img.height());

    let (dst_w, dst_h) = match mode {
        ResizeMode::Fit => fit_dimensions(img.width(), img.height(), width, height),
        ResizeMode::Shrink => fit_dimensions(ow, oh, width.min(ow), height.min(oh)),
        ResizeMode::Exact => (width, height),
    };

    let resized = fast_resize(&img, dst_w, dst_h)?;
    let (new_width, new_height) = (resized.width(), resized.height());

    let quality = resolve_quality(fmt, preset);

    let icc = rgb_icc_profile(input);
    let bytes = match fmt {
        OutputFormat::Jpeg => embed_icc(encode_jpeg_mozjpeg(resized, quality)?, icc.as_deref())?,
        OutputFormat::Png => {
            let mut buf = Cursor::new(Vec::new());
            resized.write_to(&mut buf, image::ImageFormat::Png)?;
            embed_icc(buf.into_inner(), icc.as_deref())?
        }
        OutputFormat::Webp => embed_icc(encode_webp_bytes(&resized, quality)?, icc.as_deref())?,
        OutputFormat::Avif => match icc {
            Some(icc) => encode_avif_bytes(&into_srgb(resized, &icc)?, quality)?,
            None => encode_avif_bytes(&resized, quality)?,
        },
    };

    let output_path = Path::new(output);
    let temp = temporary_output_path(output_path, "Output", "image", fmt.ext())?;
    // Deleted on drop, whatever fails below.
    let temp = TempPath::try_from_path(temp)?;
    let temp_path = temp.to_str().ok_or("Invalid output path")?;
    write_preserving_timestamps(input, temp_path, &bytes)?;
    if strip_gps {
        privacy::strip_gps_in_place(temp_path)
            .map_err(|e| format!("resize succeeded but GPS strip failed: {e}"))?;
    }
    let resized_size = fs::metadata(&temp)?.len();
    install_temp_output(&temp, output_path, "output")?;

    Ok(ResizeResult {
        input_path: input.to_string(),
        output_path: output.to_string(),
        original_width: ow,
        original_height: oh,
        new_width,
        new_height,
        original_size,
        resized_size,
        error: None,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn resize_batch(
    paths: &[String],
    width: u32,
    height: u32,
    mode: ResizeMode,
    preset: Option<QualityPreset>,
    output_dir: Option<&str>,
    strip_gps: bool,
    suffix: Option<&str>,
) -> Vec<ResizeResult> {
    resize_batch_with_progress_and_cancel(
        paths,
        width,
        height,
        mode,
        preset,
        output_dir,
        strip_gps,
        suffix,
        |_, _| {},
        &Arc::default(),
    )
}

/// Reports and stops as `compress_batch_with_progress_and_cancel` does.
#[allow(clippy::too_many_arguments)]
pub fn resize_batch_with_progress_and_cancel(
    paths: &[String],
    width: u32,
    height: u32,
    mode: ResizeMode,
    preset: Option<QualityPreset>,
    output_dir: Option<&str>,
    strip_gps: bool,
    suffix: Option<&str>,
    on_progress: impl FnMut(usize, usize) + Send,
    cancel: &Arc<AtomicBool>,
) -> Vec<ResizeResult> {
    let suffix = suffix.unwrap_or("_resized");
    if let Err(e) = crate::paths::validate_output_suffix(suffix) {
        return paths
            .iter()
            .map(|p| ResizeResult::err(p, e.clone()))
            .collect();
    }
    // Canonicalize once outside the parallel loop — fails fast for the whole
    // batch instead of per-file, and prevents path traversal via "../..".
    let canonical_output_dir = match output_dir.map(crate::paths::validate_output_dir) {
        Some(Ok(canon)) => Some(canon),
        Some(Err(e)) => {
            return paths
                .iter()
                .map(|p| ResizeResult::err(p, e.clone()))
                .collect()
        }
        None => None,
    };

    let outputs = build_output_paths(paths, canonical_output_dir.as_deref(), suffix);
    let work: Vec<_> = paths.iter().zip(outputs).collect();
    let run = tracked(
        work.len(),
        on_progress,
        cancel,
        |(path, output): (&String, _)| {
            let output: String = match output {
                Ok(output) => output,
                Err(e) => return Some(ResizeResult::err(path, e)),
            };
            match resize_image(path, &output, width, height, &mode, preset, strip_gps) {
                Ok(r) => Some(r),
                Err(e) if matches!(e.downcast_ref(), Some(Error::Cancelled)) => None,
                Err(e) => Some(ResizeResult::err(path, e.to_string())),
            }
        },
    );
    par_map(work, run).into_iter().flatten().collect()
}

/// The format Resize writes, always the file's own. Refuses an animation, which would come out
/// as a still, before it takes a name.
pub fn output_format(path: &str) -> Result<OutputFormat, String> {
    refuse_animated(path)?;
    Ok(detect_format(path, true))
}

fn build_output_paths(
    paths: &[String],
    output_dir: Option<&Path>,
    suffix: &str,
) -> Vec<Result<String, String>> {
    let mut reserved = HashSet::new();
    paths
        .iter()
        .map(|path| build_output_path(path, output_dir, suffix, &mut reserved))
        .collect()
}

fn build_output_path(
    path: &str,
    output_dir: Option<&Path>,
    suffix: &str,
    reserved: &mut HashSet<PathBuf>,
) -> Result<String, String> {
    let input = Path::new(path);
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("invalid filename: {path}"))?;
    // Must match the encoder resize_image picks, not the input's extension.
    let ext = output_format(path)?.ext();
    let parent = input
        .parent()
        .ok_or_else(|| format!("invalid path: {path}"))?;
    let out_base = output_dir.unwrap_or(parent);
    crate::paths::first_available_path(&out_base.join(format!("{stem}{suffix}.{ext}")), reserved)
        .to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Invalid output path".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_png(path: &str, width: u32, height: u32) {
        let img = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
        });
        img.save(path).unwrap();
    }

    fn create_test_jpeg(path: &str, width: u32, height: u32) {
        let img = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
        });
        img.save(path).unwrap();
    }

    #[test]
    fn quality_defaults_to_90_without_preset() {
        for fmt in [
            OutputFormat::Jpeg,
            OutputFormat::Png,
            OutputFormat::Webp,
            OutputFormat::Avif,
        ] {
            assert_eq!(resolve_quality(fmt, None), 90.0);
        }
    }

    #[test]
    fn quality_maps_preset_per_format() {
        // Must match image/compress.rs exactly so both tools stay tuned identically.
        let cases = [
            (QualityPreset::Smallest, 45.0, 40.0, 50.0),
            (QualityPreset::Balanced, 75.0, 72.0, 72.0),
            (QualityPreset::HighQuality, 88.0, 85.0, 88.0),
        ];
        for (preset, jpeg, webp, avif) in cases {
            assert_eq!(resolve_quality(OutputFormat::Jpeg, Some(preset)), jpeg);
            assert_eq!(resolve_quality(OutputFormat::Webp, Some(preset)), webp);
            assert_eq!(resolve_quality(OutputFormat::Avif, Some(preset)), avif);
            // PNG is lossless: a placeholder the encoder ignores.
            assert_eq!(resolve_quality(OutputFormat::Png, Some(preset)), 90.0);
        }
    }

    #[test]
    fn resize_applies_preset_quality_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        let out_small = dir.path().join("photo_small.jpg");
        let out_high = dir.path().join("photo_high.jpg");
        create_test_jpeg(input.to_str().unwrap(), 400, 300);

        let small = resize_image(
            input.to_str().unwrap(),
            out_small.to_str().unwrap(),
            200,
            150,
            &ResizeMode::Exact,
            Some(QualityPreset::Smallest),
            false,
        )
        .unwrap();
        let high = resize_image(
            input.to_str().unwrap(),
            out_high.to_str().unwrap(),
            200,
            150,
            &ResizeMode::Exact,
            Some(QualityPreset::HighQuality),
            false,
        )
        .unwrap();

        // The preset must actually reach the encoder: lower quality → fewer bytes.
        assert!(small.resized_size < high.resized_size);
    }

    #[test]
    fn upscale_holds_input_and_output_before_decoding() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("small.png");
        let output = dir.path().join("small_big.png");
        create_test_png(input.to_str().unwrap(), 40, 30);
        let held = crate::image::budget::with_decode_budget(|| {
            let (i, o) = (input.to_str().unwrap(), output.to_str().unwrap());
            resize_image(i, o, 400, 300, &ResizeMode::Exact, None, false).unwrap();
            crate::image::budget::held()
        });
        assert_eq!(held, Some(40 * 30 + 400 * 300));
    }

    #[test]
    fn resize_reduces_dimensions() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        let output = dir.path().join("test_resized.png");

        create_test_png(input.to_str().unwrap(), 400, 300);
        let result = resize_image(
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            200,
            150,
            &ResizeMode::Exact,
            None,
            false,
        )
        .unwrap();

        assert_eq!(result.new_width, 200);
        assert_eq!(result.new_height, 150);
        assert_eq!(result.original_width, 400);
        assert_eq!(result.original_height, 300);
        assert!(output.exists());
    }

    #[test]
    fn resize_rejects_oversized_target() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        let output = dir.path().join("test_resized.png");
        create_test_png(input.to_str().unwrap(), 40, 30);

        let Err(err) = resize_image(
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            MAX_IMAGE_DIMENSION + 1,
            100,
            &ResizeMode::Exact,
            None,
            false,
        ) else {
            panic!("oversized target must be rejected");
        };

        assert!(err.to_string().contains("at most"));
        assert!(!output.exists());
    }

    #[test]
    fn resize_invalid_path_returns_error() {
        let result = resize_image(
            "/nonexistent/img.png",
            "/tmp/out.png",
            100,
            100,
            &ResizeMode::Fit,
            None,
            false,
        );
        assert!(result.is_err());
    }

    #[test]
    fn resize_batch_handles_mixed_results() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        create_test_png(input.to_str().unwrap(), 400, 300);

        let paths = vec![
            input.to_string_lossy().to_string(),
            "/nonexistent/fake.png".to_string(),
        ];
        let results = resize_batch(&paths, 200, 150, ResizeMode::Fit, None, None, false, None);

        assert_eq!(results.len(), 2);
        assert!(results[0].error.is_none());
        assert!(results[0].new_width > 0);
        assert!(results[1].error.is_some());
    }

    #[test]
    fn resize_batch_does_not_clobber_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.png");
        let existing = dir.path().join("photo_resized.png");
        let expected = dir.path().join("photo_resized_2.png");
        create_test_png(input.to_str().unwrap(), 400, 300);
        fs::write(&existing, b"existing").unwrap();

        let paths = vec![input.to_string_lossy().to_string()];
        let results = resize_batch(&paths, 200, 150, ResizeMode::Fit, None, None, false, None);

        assert_eq!(results.len(), 1);
        assert!(results[0].error.is_none());
        assert_eq!(Path::new(&results[0].output_path), expected);
        assert_eq!(fs::read(&existing).unwrap(), b"existing");
        assert!(expected.exists());
    }

    #[test]
    fn resize_batch_avoids_output_collisions_within_batch() {
        let dir = tempfile::tempdir().unwrap();
        let input_a = dir.path().join("a").join("photo.png");
        let input_b = dir.path().join("b").join("photo.png");
        std::fs::create_dir_all(input_a.parent().unwrap()).unwrap();
        std::fs::create_dir_all(input_b.parent().unwrap()).unwrap();
        create_test_png(input_a.to_str().unwrap(), 400, 300);
        create_test_png(input_b.to_str().unwrap(), 400, 300);

        let paths = vec![
            input_a.to_string_lossy().to_string(),
            input_b.to_string_lossy().to_string(),
        ];
        let results = resize_batch(
            &paths,
            200,
            150,
            ResizeMode::Fit,
            None,
            Some(dir.path().to_str().unwrap()),
            false,
            None,
        );

        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.error.is_none()));
        assert_ne!(results[0].output_path, results[1].output_path);
        assert!(results[0].output_path.ends_with("photo_resized.png"));
        assert!(results[1].output_path.ends_with("photo_resized_2.png"));
        assert!(Path::new(&results[0].output_path).exists());
        assert!(Path::new(&results[1].output_path).exists());
    }

    #[test]
    fn resize_output_extension_matches_encoded_format() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("scan.bmp");
        image::RgbImage::new(40, 30).save(&input).unwrap();

        let paths = vec![input.to_string_lossy().to_string()];
        let results = resize_batch(&paths, 20, 15, ResizeMode::Fit, None, None, false, None);

        assert!(results[0].error.is_none(), "{:?}", results[0].error);
        assert!(results[0].output_path.ends_with("scan_resized.jpg"));
        let bytes = fs::read(&results[0].output_path).unwrap();
        assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]));
    }

    /// Saves the 40x30 `img` as `ext` and resizes it to 20x15; returns the output's path.
    fn resize_to_half(img: &DynamicImage, ext: &str) -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("in.{ext}"));
        img.save(&input).unwrap();
        let paths = [input.to_str().unwrap().to_string()];
        let r = resize_batch(&paths, 20, 15, ResizeMode::Fit, None, None, false, None).remove(0);
        assert_eq!(r.error, None, "{ext}");
        assert_eq!((r.new_width, r.new_height), (20, 15), "{ext}");
        (dir, r.output_path)
    }

    #[test]
    fn resize_keeps_transparency() {
        let img = image::RgbaImage::from_fn(40, 30, |x, _| {
            image::Rgba([200, 100, 50, if x < 20 { 0 } else { 255 }])
        });
        for (ext, out_ext) in [("png", "png"), ("webp", "webp"), ("tiff", "webp")] {
            let (_dir, output) = resize_to_half(&img.clone().into(), ext);
            assert!(output.ends_with(&format!("_resized.{out_ext}")), "{output}");
            let out = open_image(&output).unwrap().to_rgba8();
            let alpha = |x| out.get_pixel(x, 7).0[3];
            assert_eq!((alpha(3), alpha(16)), (0, 255), "{ext}");
        }
    }

    /// Wider than a WebP can be, but the output is not.
    #[test]
    fn resize_keeps_the_transparency_of_a_very_wide_tiff() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("panorama.tiff");
        image::RgbaImage::new(16384, 1).save(&input).unwrap();
        let paths = [input.to_str().unwrap().to_string()];
        let r = resize_batch(&paths, 2000, 2000, ResizeMode::Fit, None, None, false, None);
        assert_eq!(r[0].error, None);
        assert!(r[0].output_path.ends_with(".webp"), "{}", r[0].output_path);
        let out = open_image(&r[0].output_path).unwrap().to_rgba8();
        assert_eq!((out.width(), out.get_pixel(1000, 0).0[3]), (2000, 0));
    }

    #[test]
    fn resize_handles_every_format() {
        let img = DynamicImage::from(image::RgbImage::from_pixel(
            40,
            30,
            image::Rgb([9, 99, 199]),
        ));
        for (ext, out_ext) in [
            ("jpg", "jpg"),
            ("png", "png"),
            ("webp", "webp"),
            ("tiff", "jpg"),
            ("bmp", "jpg"),
        ] {
            let (_dir, output) = resize_to_half(&img, ext);
            assert!(output.ends_with(&format!("_resized.{out_ext}")), "{output}");
            let out = open_image(&output).unwrap();
            assert_eq!((out.width(), out.height()), (20, 15), "{ext}");
        }
    }

    #[test]
    fn resize_batch_rejects_unsafe_suffix() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        create_test_png(input.to_str().unwrap(), 400, 300);

        let paths = vec![input.to_string_lossy().to_string()];
        let results = resize_batch(
            &paths,
            200,
            150,
            ResizeMode::Fit,
            None,
            None,
            false,
            Some("/../../test"),
        );

        assert_eq!(results.len(), 1);
        assert!(results[0]
            .error
            .as_deref()
            .unwrap_or("")
            .contains("output suffix"));
        assert!(!dir.path().join("test.jpg").exists());
    }

    /// The name was free when the batch chose it and taken when the file was ready.
    #[test]
    fn resize_image_keeps_a_file_that_took_the_output_name() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        let output = dir.path().join("photo_resized.jpg");
        let (i, o) = (input.to_str().unwrap(), output.to_str().unwrap());
        create_test_jpeg(i, 40, 30);
        for strip_gps in [false, true] {
            let resize = || resize_image(i, o, 20, 15, &ResizeMode::Exact, None, strip_gps);

            assert_eq!(resize().unwrap().output_path, o);
            let modified = |p: &Path| fs::metadata(p).unwrap().modified().unwrap();
            assert_eq!(modified(&output), modified(&input));

            fs::write(&output, b"mine").unwrap();
            assert!(resize().is_err(), "strip_gps: {strip_gps}");
            assert_eq!(
                fs::read(&output).unwrap(),
                b"mine",
                "strip_gps: {strip_gps}"
            );
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "temp left");
            fs::remove_file(&output).unwrap();
        }
    }
}
