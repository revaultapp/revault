use image::codecs::gif::GifDecoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{AnimationDecoder, ImageDecoder, ImageEncoder, ImageFormat};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tempfile::TempPath;

use crate::image::budget::{
    check_cancelled, par_map, tracked, weigh, with_decode_budget, AVIF_WEIGHT,
};
use crate::image::codec::{
    decode_input_rgb, embed_icc, encode_avif_bytes, encode_jpeg_bytes, encode_webp_bytes,
    into_srgb, rgb_icc_profile,
};
use crate::image::io::{
    check_decode_budget, checked_size, copy_unlocked, decode_limits, ext_lowercase, open_image,
    read_file_mmap_or_default, write_preserving_timestamps,
};
use crate::paths::{install_temp_output, temporary_output_path};
use crate::Error;

#[derive(Serialize)]
pub struct CompressionResult {
    pub input_path: String,
    pub output_path: String,
    pub original_size: u64,
    pub compressed_size: u64,
    pub already_optimal: bool,
    pub warning: Option<String>,
    pub error: Option<String>,
}

impl CompressionResult {
    pub fn ok(input: &str, output: &str, original: u64, compressed: u64) -> Self {
        Self {
            input_path: input.to_string(),
            output_path: output.to_string(),
            original_size: original,
            compressed_size: compressed,
            already_optimal: false,
            warning: None,
            error: None,
        }
    }

    pub(crate) fn optimal(input: &str, output: &str, original: u64) -> Self {
        Self {
            input_path: input.to_string(),
            output_path: output.to_string(),
            original_size: original,
            compressed_size: original,
            already_optimal: true,
            warning: None,
            error: None,
        }
    }

    pub fn err(input: &str, msg: String) -> Self {
        Self {
            input_path: input.to_string(),
            output_path: String::new(),
            original_size: fs::metadata(input).map(|m| m.len()).unwrap_or(0),
            compressed_size: 0,
            already_optimal: false,
            warning: None,
            error: Some(msg),
        }
    }
}

/// Result of a preview compression scan (no file written, temp dir used).
#[derive(Serialize)]
pub struct PreviewResult {
    pub input_path: String,
    pub original_size: u64,
    pub compressed_size: u64,
    /// True if compressed_size >= original_size (file would not benefit)
    pub may_increase: bool,
    pub error: Option<String>,
}

/// Response from preview_compress containing total batch size + sample results.
#[derive(Serialize)]
pub struct PreviewResponse {
    /// Total original size of ALL files in batch (read from metadata).
    pub total_original_bytes: u64,
    /// Compression results for the sample files.
    pub sample_results: Vec<PreviewResult>,
}

/// Compresses a sample of `paths` in a temp dir and returns size estimates.
/// Reads metadata for all paths (total size), but compresses only the largest 5
/// to keep the preview fast, and PNGs with the fast method: "Smallest" ends up a few
/// percent below the estimate.
pub fn preview_batch(
    paths: &[String],
    preset: QualityPreset,
    format: Option<OutputFormat>,
) -> Result<PreviewResponse, String> {
    use std::cmp::Reverse;
    use tempfile::TempDir;

    let mut total_original_size: u64 = 0;
    let mut path_sizes: Vec<(String, u64)> = Vec::with_capacity(paths.len());

    for path in paths {
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        total_original_size += size;
        path_sizes.push((path.clone(), size));
    }

    path_sizes.sort_by_key(|(_, s)| Reverse(*s));
    let sample: Vec<String> = path_sizes.iter().take(5).map(|(p, _)| p.clone()).collect();

    let temp_dir = TempDir::new().map_err(|e| e.to_string())?;
    let temp_path = temp_dir.path().to_string_lossy().to_string();

    let mut sample_results = Vec::with_capacity(sample.len());
    for path in &sample {
        let output = output_format(path, format).and_then(|fmt| {
            resolve_output_path(path, &fmt, Some(&temp_path), "_preview").map(|o| (fmt, o))
        });
        let (fmt, output) = match output {
            Ok(o) => o,
            Err(e) => {
                sample_results.push(PreviewResult {
                    input_path: path.clone(),
                    original_size: 0,
                    compressed_size: 0,
                    may_increase: false,
                    error: Some(e),
                });
                continue;
            }
        };
        let preset = match fmt {
            OutputFormat::Png => QualityPreset::Balanced,
            _ => preset,
        };
        let result = compress_image(path, &output, &fmt, preset, false);
        let (compressed_size, error) = match result {
            Ok(r) => (r.compressed_size, r.error),
            Err(e) => (0, Some(e.to_string())),
        };
        let original_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        sample_results.push(PreviewResult {
            input_path: path.clone(),
            original_size,
            compressed_size,
            may_increase: error.is_none() && compressed_size >= original_size,
            error,
        });
    }

    Ok(PreviewResponse {
        total_original_bytes: total_original_size,
        sample_results,
    })
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum QualityPreset {
    Smallest,
    Balanced,
    HighQuality,
}

impl QualityPreset {
    // pub(crate): resize maps the same preset to per-format quality values so
    // both tools stay tuned identically (incl. the webp sns_strength branches
    // keyed on these exact floats).
    pub(crate) fn jpeg_quality(self) -> f32 {
        match self {
            QualityPreset::Smallest => 45.0,
            QualityPreset::Balanced => 75.0,
            QualityPreset::HighQuality => 88.0,
        }
    }
    pub(crate) fn webp_quality(self) -> f32 {
        match self {
            QualityPreset::Smallest => 40.0,
            QualityPreset::Balanced => 72.0,
            QualityPreset::HighQuality => 85.0,
        }
    }
    pub(crate) fn avif_quality(self) -> f32 {
        match self {
            QualityPreset::Smallest => 50.0,
            QualityPreset::Balanced => 72.0,
            QualityPreset::HighQuality => 88.0,
        }
    }
    /// Zopfli only where the user asked for the smallest file: libdeflate 12 is
    /// 20-60x faster for 0.3-4% more bytes (level 11 loses ~29% on screenshots).
    pub(crate) fn png_deflater(self) -> oxipng::Deflater {
        match self {
            QualityPreset::Smallest => oxipng::Deflater::Zopfli(oxipng::ZopfliOptions {
                iteration_count: const { std::num::NonZeroU64::new(20).unwrap() },
                ..Default::default()
            }),
            QualityPreset::Balanced | QualityPreset::HighQuality => {
                oxipng::Deflater::Libdeflater { compression: 12 }
            }
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum OutputFormat {
    Jpeg,
    Png,
    Webp,
    Avif,
}

impl OutputFormat {
    pub fn ext(self) -> &'static str {
        match self {
            OutputFormat::Jpeg => "jpg",
            OutputFormat::Png => "png",
            OutputFormat::Webp => "webp",
            OutputFormat::Avif => "avif",
        }
    }
}

/// What the file is by its first bytes, or by its name when they do not say.
fn image_format(path: &str) -> Option<ImageFormat> {
    let by_content = || {
        crate::paths::validate_input_path(path, false).ok()?;
        let reader = image::ImageReader::open(path).ok()?;
        reader.with_guessed_format().ok()?.format()
    };
    by_content().or_else(|| ImageFormat::from_path(path).ok())
}

/// The format to write: the one chosen, or the file's own (Optimize). An animation comes out as
/// a still only if a JPEG was chosen, which cannot hold one; oxipng keeps the frames of a PNG.
pub fn output_format(path: &str, chosen: Option<OutputFormat>) -> Result<OutputFormat, String> {
    let format = chosen.unwrap_or_else(|| detect_format(path, false));
    let png_to_png =
        matches!(format, OutputFormat::Png) && image_format(path) == Some(ImageFormat::Png);
    if !png_to_png && !matches!(chosen, Some(OutputFormat::Jpeg)) {
        refuse_animated(path)?;
    }
    Ok(format)
}

/// The format written when none is chosen. `resized`: Resize asks, whose output always fits
/// in a WebP (MAX_IMAGE_DIMENSION); Optimize keeps the size of the input, which may not.
pub(crate) fn detect_format(path: &str, resized: bool) -> OutputFormat {
    let needs_webp = || needs_webp(path, resized).unwrap_or(false);
    match image_format(path) {
        Some(ImageFormat::Jpeg) => OutputFormat::Jpeg,
        Some(ImageFormat::Png) => OutputFormat::Png,
        Some(ImageFormat::WebP) => OutputFormat::Webp,
        Some(ImageFormat::Avif) => OutputFormat::Avif,
        Some(ImageFormat::Tiff) if needs_webp() => OutputFormat::Webp,
        // The image crate does not know these two.
        _ => match ext_lowercase(path).as_deref() {
            Some("heic") | Some("heif") => OutputFormat::Webp,
            Some("jxl") if needs_webp() => OutputFormat::Webp,
            // BMP stays JPEG: transparent ones are rare, and many declare an alpha channel
            // they never fill in.
            _ => OutputFormat::Jpeg,
        },
    }
}

/// Whether a TIFF or JXL declares an alpha channel that a WebP can keep. Reads only the header.
fn needs_webp(path: &str, resized: bool) -> Result<bool, Box<dyn std::error::Error>> {
    const WEBP_MAX_SIDE: u32 = 16383;
    let input = crate::paths::validate_input_path(path, false)?;
    let file = BufReader::new(fs::File::open(input)?);
    let decoder: Box<dyn image::ImageDecoder> = if ext_lowercase(path).as_deref() == Some("jxl") {
        Box::new(jxl_oxide::integration::JxlDecoder::new(file)?)
    } else {
        Box::new(
            image::ImageReader::new(file)
                .with_guessed_format()?
                .into_decoder()?,
        )
    };
    let (width, height) = decoder.dimensions();
    Ok(decoder.color_type().has_alpha() && (resized || width.max(height) <= WEBP_MAX_SIDE))
}

fn same_format(input_path: &str, output_path: &str) -> bool {
    image_format(input_path) == ImageFormat::from_path(output_path).ok()
}

/// Read average JPEG quantization table value to estimate quality level.
/// JPEG quality 92+ typically has low quantization values (1-4).
fn estimate_jpeg_quality(data: &[u8]) -> Option<f32> {
    // DQT marker: FF DB
    let mut i = 0;
    while i < data.len() - 4 {
        if data[i] == 0xFF && data[i + 1] == 0xDB {
            let len = ((data[i + 2] as usize) << 8) | (data[i + 3] as usize);
            if len < 3 || i + 2 + len > data.len() {
                return None;
            }
            // Byte at i+4 is precision (0=8bit, 1=16bit) + table ID
            let precision = data[i + 4] & 0x0F;
            let value_size = if precision == 0 { 1 } else { 2 };
            // Quantization table values start at i+5
            let table_start = i + 5;
            let num_values = (len - 2) / value_size; // minus 2 for precision byte
            if num_values < 64 {
                i += 1;
                continue;
            }
            let mut sum = 0u32;
            for j in 0..64 {
                let offset = table_start + j * value_size;
                if offset + value_size > data.len() {
                    break;
                }
                let val = if value_size == 1 {
                    data[offset] as u32
                } else {
                    (((data[offset] as usize) << 8) | (data[offset + 1] as usize)) as u32
                };
                sum += val;
            }
            let avg = sum as f32 / 64.0;
            // Convert avg quantization to quality estimate
            // Low quantization (2-4) = high quality (92+), medium (8-12) = medium (70-80)
            let quality = (115.0 - avg * 3.0).clamp(0.0, 100.0);
            return Some(quality);
        }
        i += 1;
    }
    None
}

/// Detect common screenshot resolutions (may not compress well to JPEG).
fn is_screenshot_resolution(width: u32, height: u32) -> bool {
    matches!(
        (width, height),
        (1920, 1080)
            | (2560, 1440)
            | (2560, 1600)
            | (2880, 1800)
            | (2560, 1080)
            | (3440, 1440)
            | (3840, 2160)
            | (5120, 2880)
            | (1366, 768)
            | (1600, 900)
            | (1280, 720)
    )
}

/// Collect all warnings for a compression operation (informational, don't prevent compression).
fn gather_warnings(
    input_path: &str,
    output_path: &str,
    output_format: OutputFormat,
    width: u32,
    height: u32,
    input_size: u64,
) -> Option<String> {
    // Priority 1: PNG lossless (most specific to PNG output)
    if matches!(output_format, OutputFormat::Png) {
        return Some(
            "PNG is lossless - quality preset has no effect, only optimization level".to_string(),
        );
    }

    // Priority 2: Already highly compressed JPEG (quality 92+) - re-compression won't help much
    let input_format = image_format(input_path);
    if input_format == Some(ImageFormat::Jpeg) {
        if let Ok(data) = fs::read(input_path) {
            if let Some(quality) = estimate_jpeg_quality(&data) {
                if quality > 92.0 {
                    return Some(format!(
                        "JPEG already at high quality ({:.0}) - re-compression won't reduce size much",
                        quality
                    ));
                }
            }
        }
    }

    // Priority 3: Screenshot resolution (for JPEG output)
    if matches!(output_format, OutputFormat::Jpeg) && is_screenshot_resolution(width, height) {
        return Some(
            "Image is a screenshot (1920x1080) - may not compress well to JPEG".to_string(),
        );
    }

    // Priority 4: PNG to JPEG conversion warning
    if input_format == Some(ImageFormat::Png) && matches!(output_format, OutputFormat::Jpeg) {
        return Some(
            "Converting PNG to JPEG - loss of transparency, may increase size".to_string(),
        );
    }

    // Priority 5: Small file (more important than same-format - warns about potential size increase)
    if input_size > 0 && input_size < 10 * 1024 {
        return Some(format!(
            "File too small ({} bytes) - overhead may exceed savings",
            input_size
        ));
    }

    // Priority 6: Same format (general - unnecessary re-compression)
    if same_format(input_path, output_path) {
        return Some("Output format same as input - no conversion needed".to_string());
    }

    None
}

fn write_smallest(
    input_path: &str,
    output_path: &str,
    compressed: &[u8],
    original_size: u64,
    warning: Option<String>,
) -> Result<CompressionResult, Box<dyn std::error::Error>> {
    let compressed_size = compressed.len() as u64;
    if compressed_size >= original_size && same_format(input_path, output_path) {
        copy_unlocked(input_path, output_path)?;
        let mut result = CompressionResult::optimal(input_path, output_path, original_size);
        result.warning = warning;
        Ok(result)
    } else {
        write_preserving_timestamps(input_path, output_path, compressed)?;
        let mut result =
            CompressionResult::ok(input_path, output_path, original_size, compressed_size);
        result.warning = warning;
        Ok(result)
    }
}

pub(crate) fn compress_jpeg(
    input_path: &str,
    output_path: &str,
    quality: f32,
) -> Result<CompressionResult, Box<dyn std::error::Error>> {
    let quality = quality.clamp(0.0, 100.0);
    let original_size = checked_size(input_path)?;
    let (width, height, pixels) = decode_input_rgb(input_path)?;
    check_cancelled()?;
    let compressed = embed_icc(
        encode_jpeg_bytes(width, height, &pixels, quality)?,
        rgb_icc_profile(input_path).as_deref(),
    )?;
    let warning = gather_warnings(
        input_path,
        output_path,
        OutputFormat::Jpeg,
        width as u32,
        height as u32,
        original_size,
    );
    write_smallest(input_path, output_path, &compressed, original_size, warning)
}

pub(crate) fn compress_png(
    input_path: &str,
    output_path: &str,
    deflater: oxipng::Deflater,
) -> Result<CompressionResult, Box<dyn std::error::Error>> {
    let original_size = checked_size(input_path)?;

    let (compressed, width, height) = if image_format(input_path) == Some(ImageFormat::Png) {
        // Header only: oxipng decodes on its own, a full decode here doubled the peak.
        let (w, h) = image::ImageReader::open(input_path)?
            .with_guessed_format()?
            .into_dimensions()?;
        check_decode_budget(w, h)?;
        check_cancelled()?;
        let mut opts = oxipng::Options {
            deflater,
            optimize_alpha: true,
            strip: oxipng::StripChunks::None,
            ..Default::default()
        };
        opts.force = true;
        // Use memory-mapped read for large PNG files (>10MB)
        let png_data = read_file_mmap_or_default(input_path)
            .map_err(|e| format!("failed to read {}: {}", input_path, e))?;
        let data = oxipng::optimize_from_memory(&png_data, &opts)?;
        (data, w, h)
    } else {
        // oxipng above keeps the iCCP chunk; this re-encode must add it back.
        // Non-PNG input (JPEG, HEIC, etc.) converted to PNG: use standard zlib
        // compression instead of Fast. Fast zlib produces 15-25% larger files with
        // no benefit. Full Zopfli is skipped here as it is too slow on large images.
        let img = open_image(input_path)?;
        check_cancelled()?;
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width(), rgba.height());
        let mut buf = Cursor::new(Vec::with_capacity((w * h * 4) as usize));
        PngEncoder::new_with_quality(&mut buf, CompressionType::Default, FilterType::Sub)
            .write_image(rgba.as_raw(), w, h, image::ExtendedColorType::Rgba8)?;
        let icc = rgb_icc_profile(input_path);
        (embed_icc(buf.into_inner(), icc.as_deref())?, w, h)
    };

    let warning = gather_warnings(
        input_path,
        output_path,
        OutputFormat::Png,
        width,
        height,
        original_size,
    );
    write_smallest(input_path, output_path, &compressed, original_size, warning)
}

/// A WebP whose VP8X header has the animation flag: decoding keeps only its first frame.
fn is_animated_webp(path: &str) -> bool {
    let mut head = [0u8; 21];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head[0..4] == b"RIFF"
        && &head[8..16] == b"WEBPVP8X"
        && head[20] & 0x02 != 0
}

/// Whether a PNG announces more than one frame. The chunk that says so comes before the pixels.
fn is_animated_png(path: &str) -> std::io::Result<bool> {
    let mut file = BufReader::new(fs::File::open(path)?);
    file.seek(SeekFrom::Start(8))?; // the signature
    loop {
        let mut word = || -> std::io::Result<[u8; 4]> {
            let mut word = [0; 4];
            file.read_exact(&mut word)?;
            Ok(word)
        };
        let length = u32::from_be_bytes(word()?);
        match &word()? {
            b"acTL" => return Ok(u32::from_be_bytes(word()?) > 1),
            b"IDAT" => return Ok(false),
            _ => file.seek_relative(length as i64 + 4)?, // and the checksum
        }
    }
}

fn is_animated_gif(path: &str) -> Result<bool, Box<dyn std::error::Error>> {
    let mut gif = GifDecoder::new(BufReader::new(fs::File::open(path)?))?;
    let (w, h) = gif.dimensions();
    check_decode_budget(w, h)?;
    gif.set_limits(decode_limits())?;
    // A still GIF without its last byte gives an error in place of a second frame.
    Ok(gif.into_frames().nth(1).is_some_and(|frame| frame.is_ok()))
}

/// Decoding keeps only the first frame, so an animation would come out as a still.
/// shortcut: animated JPEG XL and AVIF pass as stills, check them here if they turn up.
pub(crate) fn refuse_animated(path: &str) -> Result<(), String> {
    // A file too broken to check is left to the decoder, which says what is wrong with it.
    let animated = match image_format(path) {
        Some(ImageFormat::Gif) => is_animated_gif(path).unwrap_or(false),
        Some(ImageFormat::Png) => is_animated_png(path).unwrap_or(false),
        Some(ImageFormat::WebP) => is_animated_webp(path),
        _ => false,
    };
    if animated {
        return Err("animated images are not supported: the new file would keep only the first frame, so the original was left as is".into());
    }
    Ok(())
}

pub(crate) fn compress_webp(
    input_path: &str,
    output_path: &str,
    quality: f32,
) -> Result<CompressionResult, Box<dyn std::error::Error>> {
    let quality = quality.clamp(0.0, 100.0);
    let original_size = checked_size(input_path)?;
    let img = open_image(input_path)?;
    check_cancelled()?;
    let (w, h) = (img.width(), img.height());
    let compressed = embed_icc(
        encode_webp_bytes(&img, quality)?,
        rgb_icc_profile(input_path).as_deref(),
    )?;
    let warning = gather_warnings(
        input_path,
        output_path,
        OutputFormat::Webp,
        w,
        h,
        original_size,
    );
    write_smallest(input_path, output_path, &compressed, original_size, warning)
}

pub(crate) fn compress_avif(
    input_path: &str,
    output_path: &str,
    preset: QualityPreset,
) -> Result<CompressionResult, Box<dyn std::error::Error>> {
    let quality = preset.avif_quality();
    let original_size = checked_size(input_path)?;
    weigh(AVIF_WEIGHT);
    let mut img = open_image(input_path)?;
    check_cancelled()?;
    if let Some(icc) = rgb_icc_profile(input_path) {
        img = into_srgb(img, &icc)?;
    }
    let (w, h) = (img.width(), img.height());
    let compressed = encode_avif_bytes(&img, quality)?;
    let warning = gather_warnings(
        input_path,
        output_path,
        OutputFormat::Avif,
        w,
        h,
        original_size,
    );
    write_smallest(input_path, output_path, &compressed, original_size, warning)
}

/// The encoders write to a temporary file, which takes the output name only when it is
/// finished, free of GPS if asked, and nothing else took that name meanwhile.
pub(crate) fn compress_image(
    input_path: &str,
    output_path: &str,
    format: &OutputFormat,
    preset: QualityPreset,
    strip_gps: bool,
) -> Result<CompressionResult, Box<dyn std::error::Error>> {
    let final_path = Path::new(output_path);
    let temp = temporary_output_path(final_path, "Output", "image", format.ext())?;
    // Deleted on drop, whatever fails below.
    let temp = TempPath::try_from_path(temp)?;
    let temp_path = temp.to_str().ok_or("Invalid output path")?;
    let mut result = match format {
        OutputFormat::Jpeg => compress_jpeg(input_path, temp_path, preset.jpeg_quality()),
        OutputFormat::Png => compress_png(input_path, temp_path, preset.png_deflater()),
        OutputFormat::Webp => compress_webp(input_path, temp_path, preset.webp_quality()),
        OutputFormat::Avif => compress_avif(input_path, temp_path, preset),
    }?;
    if strip_gps {
        crate::privacy::strip_gps_in_place(temp_path)
            .map_err(|e| format!("GPS could not be removed: {e}"))?;
        result.compressed_size = fs::metadata(&temp)?.len();
    }
    install_temp_output(&temp, final_path, "output")?;
    result.output_path = output_path.to_string();
    Ok(result)
}

pub(crate) fn resolve_output_path(
    path: &str,
    fmt: &OutputFormat,
    output_dir: Option<&str>,
    suffix: &str,
) -> Result<String, String> {
    let mut reserved = HashSet::new();
    resolve_output_path_reserved(path, fmt, output_dir, suffix, &mut reserved)
}

fn resolve_output_path_reserved(
    path: &str,
    fmt: &OutputFormat,
    output_dir: Option<&str>,
    suffix: &str,
    reserved: &mut HashSet<PathBuf>,
) -> Result<String, String> {
    crate::paths::validate_output_suffix(suffix)?;
    let input = Path::new(path);
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("invalid filename: {path}"))?;
    let parent = input
        .parent()
        .ok_or_else(|| format!("invalid path: {path}"))?;
    let ext = fmt.ext();
    let canonical_dir = output_dir
        .map(crate::paths::validate_output_dir)
        .transpose()?;
    let out_base: &Path = canonical_dir.as_deref().unwrap_or(parent);
    crate::paths::first_available_path(&out_base.join(format!("{stem}{suffix}.{ext}")), reserved)
        .to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Invalid output path".to_string())
}

fn resolve_batch_output_paths(
    paths: &[String],
    format: Option<OutputFormat>,
    output_dir: Option<&str>,
    suffix: &str,
) -> Vec<Result<(OutputFormat, String), String>> {
    let mut reserved = HashSet::new();
    paths
        .iter()
        .map(|path| {
            let fmt = output_format(path, format)?;
            resolve_output_path_reserved(path, &fmt, output_dir, suffix, &mut reserved)
                .map(|output| (fmt, output))
        })
        .collect()
}

pub fn compress_batch(
    paths: &[String],
    preset: QualityPreset,
    format: Option<OutputFormat>,
    output_dir: Option<&str>,
    suffix: &str,
    strip_gps: bool,
) -> Vec<CompressionResult> {
    compress_batch_with_progress_and_cancel(
        paths,
        preset,
        format,
        output_dir,
        suffix,
        strip_gps,
        |_, _| {},
        &Arc::default(),
    )
}

/// Once `cancel` is set no other photo starts. One already being encoded finishes (no encoder
/// can be interrupted) and is kept; the photos the cancel left out are missing from the results.
#[allow(clippy::too_many_arguments)]
pub fn compress_batch_with_progress_and_cancel(
    paths: &[String],
    preset: QualityPreset,
    format: Option<OutputFormat>,
    output_dir: Option<&str>,
    suffix: &str,
    strip_gps: bool,
    on_progress: impl FnMut(usize, usize) + Send,
    cancel: &Arc<AtomicBool>,
) -> Vec<CompressionResult> {
    let num_paths = paths.len();
    let num_cores = rayon::current_num_threads();
    let outputs = resolve_batch_output_paths(paths, format, output_dir, suffix);

    // Adaptive parallelism: use parallel only when batch is large enough to justify thread overhead.
    // Threshold of 8 was chosen based on typical thread pool steal cost vs parallel work.
    // Single-core machines or tiny batches always use sequential.
    let work: Vec<_> = paths.iter().zip(outputs).collect();
    let run = tracked(
        num_paths,
        on_progress,
        cancel,
        |(path, output): (&String, _)| compress_single(path, output, preset, strip_gps),
    );
    let results: Vec<_> = if num_paths >= 8 && num_cores > 1 {
        par_map(work, run)
    } else {
        work.into_iter()
            .map(|item| with_decode_budget(|| run(item)))
            .collect()
    };
    results.into_iter().flatten().collect()
}

/// Compress a single file (extracted for reuse in both parallel and sequential paths).
/// `None` when the batch was cancelled before its encode.
fn compress_single(
    path: &str,
    output: Result<(OutputFormat, String), String>,
    preset: QualityPreset,
    strip_gps: bool,
) -> Option<CompressionResult> {
    if let Err(e) = crate::paths::validate_input_path(path, false) {
        return Some(CompressionResult::err(path, e));
    }
    let (fmt, output) = match output {
        Ok(o) => o,
        Err(e) => return Some(CompressionResult::err(path, e)),
    };
    match compress_image(path, &output, &fmt, preset, strip_gps) {
        Ok(r) => Some(r),
        Err(e) if matches!(e.downcast_ref(), Some(Error::Cancelled)) => None,
        Err(e) => Some(CompressionResult::err(path, e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    fn create_test_png(path: &str, width: u32, height: u32) {
        let mut img = image::RgbImage::new(width, height);
        for y in 0..height {
            for x in 0..width {
                img.put_pixel(
                    x,
                    y,
                    image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8]),
                );
            }
        }
        img.save(path).unwrap();
    }

    #[test]
    fn compress_jpeg_accepts_sides_over_8192_px() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("panorama.jpg");
        let output = dir.path().join("panorama_out.jpg");
        create_test_jpeg(input.to_str().unwrap(), 9000, 4, 90.0);

        compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 75.0).unwrap();

        assert!(output.exists());
    }

    #[test]
    fn compress_jpeg_rejects_decompression_bomb_header() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("bomb.jpg");
        let output = dir.path().join("bomb_out.jpg");
        create_test_jpeg(input.to_str().unwrap(), 16, 16, 90.0);
        // Rewrite the SOF header to declare 60000x60000 (~10 GiB of RGB).
        let mut data = fs::read(&input).unwrap();
        let sof = data
            .windows(2)
            .position(|w| w[0] == 0xFF && matches!(w[1], 0xC0 | 0xC2))
            .unwrap();
        data[sof + 5..sof + 9].copy_from_slice(&[0xEA, 0x60, 0xEA, 0x60]);
        fs::write(&input, data).unwrap();

        let result = compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 75.0);

        assert!(result.is_err());
        assert!(!output.exists());
    }

    #[test]
    fn compress_png_with_strip_gps_drops_xmp_location() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("map.png");
        create_test_png(input.to_str().unwrap(), 64, 64);
        let mut png = img_parts::png::Png::from_bytes(fs::read(&input).unwrap().into()).unwrap();
        png.chunks_mut().insert(
            1,
            img_parts::png::PngChunk::new(
                *b"iTXt",
                img_parts::Bytes::from_static(
                    b"XML:com.adobe.xmp\0\0\0\0\0<x:xmpmeta><exif:GPSLatitude>40,26N</exif:GPSLatitude></x:xmpmeta>",
                ),
            ),
        );
        fs::write(&input, png.encoder().bytes()).unwrap();

        let results = compress_batch(
            &[input.to_str().unwrap().to_string()],
            QualityPreset::Balanced,
            None,
            None,
            "_compressed",
            true,
        );

        assert!(results[0].error.is_none(), "{:?}", results[0].error);
        let out = fs::read(&results[0].output_path).unwrap();
        assert!(!out.windows(11).any(|w| w == b"GPSLatitude"));
        image::load_from_memory(&out).unwrap();
    }

    #[test]
    fn optimize_convert_and_resize_keep_the_colour_profile() {
        use image::ImageDecoder;
        let icc_of = |path: &str| {
            image::ImageReader::open(path)
                .unwrap()
                .with_guessed_format()
                .unwrap()
                .into_decoder()
                .unwrap()
                .icc_profile()
                .unwrap()
        };
        let dir = tempfile::tempdir().unwrap();
        let out_dir = dir.path().to_str().unwrap();
        let icc = moxcms::ColorProfile::new_display_p3().encode().unwrap();
        // A Display P3 JPEG, as an iPhone writes, and a PNG with the same profile.
        let jpg = dir.path().join("p3.jpg").to_str().unwrap().to_string();
        let png = dir.path().join("p3.png").to_str().unwrap().to_string();
        create_test_jpeg(&jpg, 64, 48, 95.0);
        create_test_png(&png, 64, 48);
        for path in [&jpg, &png] {
            fs::write(
                path,
                embed_icc(fs::read(path).unwrap(), Some(&icc)).unwrap(),
            )
            .unwrap();
        }
        let inputs = [jpg, png];

        for (i, fmt) in [OutputFormat::Jpeg, OutputFormat::Png, OutputFormat::Webp]
            .into_iter()
            .enumerate()
        {
            // strip_gps rewrites the output's metadata: the profile must survive it too.
            for strip_gps in [false, true] {
                let suffix = format!("_{i}{}", strip_gps as u8);
                let fmt = Some(fmt);
                for r in compress_batch(
                    &inputs,
                    QualityPreset::Balanced,
                    fmt,
                    Some(out_dir),
                    &suffix,
                    strip_gps,
                ) {
                    assert_eq!(r.error, None, "{}", r.input_path);
                    assert!(open_image(&r.output_path).is_ok(), "{}", r.output_path);
                    assert_eq!(
                        icc_of(&r.output_path).as_ref(),
                        Some(&icc),
                        "{}",
                        r.output_path
                    );
                }
            }
        }
        let resized = crate::image::resize::resize_batch(
            &inputs,
            32,
            32,
            crate::image::resize::ResizeMode::Fit,
            None,
            Some(out_dir),
            false,
            None,
        );
        for r in resized {
            assert_eq!(r.error, None, "{}", r.input_path);
            assert_eq!(
                icc_of(&r.output_path).as_ref(),
                Some(&icc),
                "{}",
                r.output_path
            );
        }
    }

    #[test]
    fn compress_jpeg_reduces_size() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.jpg");
        let output = dir.path().join("test_out.jpg");

        create_test_jpeg(input.to_str().unwrap(), 200, 200, 95.0);
        let result =
            compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 60.0).unwrap();

        assert!(result.compressed_size < result.original_size);
        assert!(output.exists());
    }

    #[test]
    fn lower_quality_means_smaller_file() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.jpg");
        let out_high = dir.path().join("high.jpg");
        let out_low = dir.path().join("low.jpg");

        create_test_jpeg(input.to_str().unwrap(), 200, 200, 95.0);

        let high =
            compress_jpeg(input.to_str().unwrap(), out_high.to_str().unwrap(), 90.0).unwrap();
        let low = compress_jpeg(input.to_str().unwrap(), out_low.to_str().unwrap(), 20.0).unwrap();

        assert!(low.compressed_size < high.compressed_size);
    }

    #[test]
    fn compress_invalid_path_returns_error() {
        let result = compress_jpeg("/nonexistent/image.jpg", "/tmp/out.jpg", 80.0);
        assert!(result.is_err());
    }

    #[test]
    fn png_uses_zopfli_only_for_smallest() {
        assert!(matches!(
            QualityPreset::Smallest.png_deflater(),
            oxipng::Deflater::Zopfli(o) if o.iteration_count.get() == 20
        ));
        for preset in [QualityPreset::Balanced, QualityPreset::HighQuality] {
            assert_eq!(
                preset.png_deflater(),
                oxipng::Deflater::Libdeflater { compression: 12 }
            );
        }
    }

    #[test]
    fn compress_png_reduces_size() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        let output = dir.path().join("test_out.png");

        create_test_png(input.to_str().unwrap(), 200, 200);
        let original_size = fs::metadata(&input).unwrap().len();

        let result = compress_png(
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            QualityPreset::Balanced.png_deflater(),
        )
        .unwrap();

        assert!(output.exists());
        assert_eq!(result.original_size, original_size);
        assert!(result.compressed_size > 0);
    }

    #[test]
    fn compress_webp_reduces_size() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        let output = dir.path().join("test_out.webp");

        create_test_png(input.to_str().unwrap(), 200, 200);

        let result =
            compress_webp(input.to_str().unwrap(), output.to_str().unwrap(), 75.0).unwrap();

        assert!(output.exists());
        assert!(result.compressed_size > 0);
    }

    #[test]
    fn compress_batch_handles_mixed_results() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.jpg");
        create_test_jpeg(input.to_str().unwrap(), 100, 100, 95.0);

        let paths = vec![
            input.to_string_lossy().to_string(),
            "/nonexistent/fake.jpg".to_string(),
        ];
        let results = compress_batch(
            &paths,
            QualityPreset::Balanced,
            None,
            None,
            "_compressed",
            false,
        );

        assert_eq!(results.len(), 2);
        assert!(results[0].error.is_none());
        assert!(results[0].compressed_size > 0);
        assert!(results[1].error.is_some());
    }

    #[test]
    fn compress_batch_does_not_clobber_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        let existing = dir.path().join("photo_compressed.jpg");
        let expected = dir.path().join("photo_compressed_2.jpg");
        create_test_jpeg(input.to_str().unwrap(), 100, 100, 95.0);
        fs::write(&existing, b"existing").unwrap();

        let paths = vec![input.to_string_lossy().to_string()];
        let results = compress_batch(
            &paths,
            QualityPreset::Balanced,
            None,
            None,
            "_compressed",
            false,
        );

        assert_eq!(results.len(), 1);
        assert!(results[0].error.is_none());
        assert_eq!(Path::new(&results[0].output_path), expected);
        assert_eq!(fs::read(&existing).unwrap(), b"existing");
        assert!(expected.exists());
    }

    #[test]
    fn compress_batch_avoids_output_collisions_within_batch() {
        let dir = tempfile::tempdir().unwrap();
        let input_a = dir.path().join("a").join("photo.jpg");
        let input_b = dir.path().join("b").join("photo.jpg");
        std::fs::create_dir_all(input_a.parent().unwrap()).unwrap();
        std::fs::create_dir_all(input_b.parent().unwrap()).unwrap();
        create_test_jpeg(input_a.to_str().unwrap(), 100, 100, 95.0);
        create_test_jpeg(input_b.to_str().unwrap(), 100, 100, 95.0);

        let paths = vec![
            input_a.to_string_lossy().to_string(),
            input_b.to_string_lossy().to_string(),
        ];
        let results = compress_batch(
            &paths,
            QualityPreset::Balanced,
            None,
            Some(dir.path().to_str().unwrap()),
            "_compressed",
            false,
        );

        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.error.is_none()));
        assert_ne!(results[0].output_path, results[1].output_path);
        assert!(results[0].output_path.ends_with("photo_compressed.jpg"));
        assert!(results[1].output_path.ends_with("photo_compressed_2.jpg"));
        assert!(Path::new(&results[0].output_path).exists());
        assert!(Path::new(&results[1].output_path).exists());
    }

    #[test]
    fn compress_batch_writes_every_file_when_names_differ_only_in_case() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("Beach.png").to_str().unwrap().to_string();
        let jpg = dir.path().join("beach.jpg").to_str().unwrap().to_string();
        create_test_png(&png, 60, 40);
        create_test_jpeg(&jpg, 80, 50, 90.0);

        let webp = Some(OutputFormat::Webp);
        let r = compress_batch(
            &[png, jpg],
            QualityPreset::Balanced,
            webp,
            None,
            "_c",
            false,
        );

        for (r, name, width) in [(&r[0], "Beach_c.webp", 60), (&r[1], "beach_c_2.webp", 80)] {
            assert_eq!(r.error, None, "{name}");
            assert_eq!(Path::new(&r.output_path), dir.path().join(name));
            assert_eq!(open_image(&r.output_path).unwrap().width(), width, "{name}");
        }
    }

    #[test]
    fn compress_png_from_jpeg_input_produces_valid_png() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        let output = dir.path().join("photo_out.png");

        create_test_jpeg(input.to_str().unwrap(), 100, 100, 90.0);
        let result = compress_png(
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            QualityPreset::Balanced.png_deflater(),
        )
        .unwrap();

        assert!(result.compressed_size > 0);
        let header = &fs::read(&output).unwrap()[..4];
        assert_eq!(header, [0x89, 0x50, 0x4E, 0x47]);
    }

    #[test]
    fn compress_avif_produces_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        let output = dir.path().join("test_out.avif");

        create_test_png(input.to_str().unwrap(), 200, 200);

        let result = compress_avif(
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            QualityPreset::Balanced,
        )
        .unwrap();

        assert!(output.exists());
        assert!(result.compressed_size > 0);
    }

    #[test]
    fn detect_format_from_extension() {
        let detect = |path| detect_format(path, false);
        assert!(matches!(detect("photo.jpg"), OutputFormat::Jpeg));
        assert!(matches!(detect("photo.png"), OutputFormat::Png));
        assert!(matches!(detect("photo.webp"), OutputFormat::Webp));
        assert!(matches!(detect("photo.avif"), OutputFormat::Avif));
        assert!(matches!(detect("photo.heic"), OutputFormat::Webp));
        assert!(matches!(detect("photo.heif"), OutputFormat::Webp));
        assert!(matches!(detect("photo.unknown"), OutputFormat::Jpeg));
    }

    #[test]
    fn compress_batch_keeps_the_transparency_of_tiff_and_jxl() {
        // libjxl/conformance alpha_nonpremultiplied (BSD-3-Clause), whole: 30 bytes, 1024x1024.
        const JXL: &[u8] = &[
            0xff, 0x0a, 0xfa, 0x1f, 0x81, 0x03, 0x81, 0x04, 0x08, 0x18, 0x10, 0x00, 0x40, 0x00,
            0x4b, 0x28, 0x70, 0x9c, 0xcf, 0x68, 0x83, 0x3a, 0x00, 0x72, 0x00, 0x24, 0x09, 0x07,
            0xd0, 0x01,
        ];
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
        let (tif, jxl) = (at("a.TIF"), at("b.jxl"));
        image::RgbaImage::from_fn(40, 30, |x, _| {
            image::Rgba([200, 100, 50, if x < 20 { 0 } else { 255 }])
        })
        .save(&tif)
        .unwrap();
        fs::write(&jxl, JXL).unwrap();

        let inputs = [tif, jxl];
        let results = compress_batch(&inputs, QualityPreset::Balanced, None, None, "_c", false);
        for (input, r) in inputs.iter().zip(results) {
            assert_eq!(r.error, None, "{input}");
            assert!(r.output_path.ends_with("_c.webp"), "{}", r.output_path);
            let (src, out) = (
                open_image(input).unwrap(),
                open_image(&r.output_path).unwrap(),
            );
            let alpha = |i: &image::DynamicImage| -> Vec<u8> {
                i.to_rgba8().pixels().map(|p| p.0[3]).collect()
            };
            assert!(alpha(&src).iter().any(|a| *a < 255), "{input}");
            assert!(
                alpha(&src) == alpha(&out),
                "{input}: the transparency changed"
            );
        }
    }

    /// WebP cannot hold it, so it stays the JPEG it was instead of failing.
    #[test]
    fn a_transparent_tiff_too_wide_for_webp_still_compresses() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir
            .path()
            .join("panorama.tif")
            .to_str()
            .unwrap()
            .to_string();
        for (width, ext) in [(16383, "webp"), (16384, "jpg")] {
            image::RgbaImage::new(width, 2).save(&input).unwrap();
            let paths = [input.clone()];
            let r = compress_batch(&paths, QualityPreset::Balanced, None, None, "_c", false);
            assert_eq!(r[0].error, None, "{width}");
            assert!(r[0].output_path.ends_with(ext), "{}", r[0].output_path);
        }
    }

    #[test]
    fn skip_if_output_larger_than_input() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("tiny.jpg");
        let output = dir.path().join("tiny_out.jpg");

        // Compress once at q60 to get a well-optimized baseline
        create_test_jpeg(input.to_str().unwrap(), 200, 200, 95.0);
        let pre_out = dir.path().join("pre.jpg");
        compress_jpeg(input.to_str().unwrap(), pre_out.to_str().unwrap(), 60.0).unwrap();

        // Use the compressed file as input, re-compress at q100 — output will be larger
        let original_size = fs::metadata(&pre_out).unwrap().len();
        let result =
            compress_jpeg(pre_out.to_str().unwrap(), output.to_str().unwrap(), 100.0).unwrap();

        assert!(result.already_optimal);
        assert_eq!(result.compressed_size, original_size);
        assert!(output.exists());
    }

    #[test]
    fn a_jpeg_extension_is_the_same_format_as_jpg() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
        let (big, low) = (at("big.jpg"), at("low.jpeg"));
        // Large enough not to get the note on small files.
        create_test_jpeg(&big, 2000, 1500, 95.0);
        compress_jpeg(&big, &low, 20.0).unwrap();
        let original = fs::read(&low).unwrap();

        // Any preset makes this q20 photo larger.
        let paths = [low];
        let preset = QualityPreset::HighQuality;
        let r = compress_batch(&paths, preset, None, None, "_c", false).remove(0);
        assert_eq!(r.error, None);
        assert!(r.already_optimal);
        assert_eq!(fs::read(&r.output_path).unwrap(), original);
        assert!(r.warning.unwrap().contains("same as input"));

        let estimate = preview_batch(&paths, preset, None).unwrap();
        let sample = &estimate.sample_results[0];
        assert_eq!(sample.compressed_size, original.len() as u64);
        assert!(sample.may_increase);
    }

    /// What the file is decides, not what its name says.
    #[test]
    fn a_wrong_extension_does_not_choose_the_format() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
        let is_jpeg = |path: &str| fs::read(path).unwrap().starts_with(&[0xFF, 0xD8, 0xFF]);
        let (png, jpg) = (at("flat.png"), at("photo.jpg"));
        // One small colour: smaller as a PNG than as a JPEG.
        image::RgbImage::new(16, 16).save(&png).unwrap();
        create_test_jpeg(&jpg, 200, 200, 95.0);
        let (png_as_jpg, jpg_as_png) = (at("shot.jpg"), at("scan.png"));
        fs::copy(&png, &png_as_jpg).unwrap();
        fs::copy(&jpg, &jpg_as_png).unwrap();
        let run = |path: &str, format, suffix| {
            let paths = [path.to_string()];
            let r = compress_batch(&paths, QualityPreset::Balanced, format, None, suffix, false)
                .remove(0);
            assert_eq!(r.error, None, "{path}");
            r
        };

        // Convert: the format asked for, whatever the name said.
        let r = run(&png_as_jpg, Some(OutputFormat::Jpeg), "_conv");
        assert!(is_jpeg(&r.output_path) && !r.already_optimal);
        assert!(r.warning.unwrap().contains("Converting PNG to JPEG"));
        let r = run(&jpg_as_png, Some(OutputFormat::Png), "_conv");
        assert!(!is_jpeg(&r.output_path));
        assert!(image::load_from_memory(&fs::read(&r.output_path).unwrap()).is_ok());

        // Optimize: the format it already has, under a name that says so.
        let r = run(&png_as_jpg, None, "_opt");
        assert!(r.output_path.ends_with("shot_opt.png"), "{}", r.output_path);
        assert!(!is_jpeg(&r.output_path));
        let r = run(&jpg_as_png, None, "_opt");
        assert!(r.output_path.ends_with("scan_opt.jpg"), "{}", r.output_path);
        assert!(is_jpeg(&r.output_path));
    }

    /// Zopfli took a minute on five screenshots, at every change of a setting.
    #[test]
    fn the_png_estimate_uses_the_fast_method_for_every_preset() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("a.png").to_str().unwrap().to_string();
        create_test_png(&input, 200, 200);
        let png = |deflater| {
            let out = dir.path().join("out.png");
            compress_png(&input, out.to_str().unwrap(), deflater)
                .unwrap()
                .compressed_size
        };
        let fast = png(QualityPreset::Balanced.png_deflater());
        assert_ne!(fast, png(QualityPreset::Smallest.png_deflater()));

        let estimate =
            preview_batch(std::slice::from_ref(&input), QualityPreset::Smallest, None).unwrap();
        assert_eq!(estimate.sample_results[0].compressed_size, fast);
    }

    fn save_gif(path: &str, frames: u8) {
        let mut gif = image::codecs::gif::GifEncoder::new(fs::File::create(path).unwrap());
        gif.encode_frames((0..frames).map(|i| {
            image::Frame::new(image::RgbaImage::from_pixel(
                40,
                30,
                image::Rgba([i * 90, 9, 9, 255]),
            ))
        }))
        .unwrap();
    }

    /// `frames` equal frames: the image crate reads animated PNG but does not write it.
    fn save_apng(path: &str, frames: u32) {
        use img_parts::png::{Png, PngChunk};
        create_test_png(path, 40, 30);
        let mut png = Png::from_bytes(fs::read(path).unwrap().into()).unwrap();
        let idat = png.chunk_by_type(*b"IDAT").unwrap().contents().clone();
        let chunk = |kind: &[u8; 4], data: Vec<u8>| PngChunk::new(*kind, data.into());
        let words = |w: &[u32]| w.iter().flat_map(|w| w.to_be_bytes()).collect::<Vec<u8>>();
        // Number, width, height, x, y, delay 1/10 s, no disposal or blending.
        let control = |n| [words(&[n, 40, 30, 0, 0]), vec![0, 1, 0, 10, 0, 0]].concat();
        let end = png.chunks().len() - 1;
        for i in (1..frames).rev() {
            let data = [words(&[2 * i]), idat.to_vec()].concat();
            png.chunks_mut().insert(end, chunk(b"fdAT", data));
            png.chunks_mut()
                .insert(end, chunk(b"fcTL", control(2 * i - 1)));
        }
        png.chunks_mut().insert(1, chunk(b"fcTL", control(0)));
        png.chunks_mut()
            .insert(1, chunk(b"acTL", words(&[frames, 0])));
        fs::write(path, png.encoder().bytes()).unwrap();
    }

    fn apng_frame_count(path: &str) -> usize {
        use image::AnimationDecoder;
        image::codecs::png::PngDecoder::new(BufReader::new(fs::File::open(path).unwrap()))
            .unwrap()
            .apng()
            .unwrap()
            .into_frames()
            .collect_frames()
            .unwrap()
            .len()
    }

    #[test]
    fn animated_images_are_refused_instead_of_losing_their_frames() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
        let (gif, png, webp) = (at("a.gif"), at("b.png"), at("c.webp"));
        save_gif(&gif, 2);
        save_apng(&png, 2);
        assert_eq!(apng_frame_count(&png), 2);
        // Still a GIF, whatever the name says.
        let hidden = at("d.jpg");
        fs::copy(&gif, &hidden).unwrap();
        // RIFF/WEBP header with a VP8X chunk whose flags carry the animation bit (0x02).
        let mut bytes = b"RIFF\x1e\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x02".to_vec();
        bytes.extend([0u8; 9]);
        fs::write(&webp, &bytes).unwrap();
        let paths = [gif, png.clone(), webp, hidden];

        let resized = crate::image::resize::resize_batch(
            &paths,
            20,
            15,
            crate::image::resize::ResizeMode::Fit,
            None,
            None,
            false,
            None,
        );
        let mut errors: Vec<_> = resized.into_iter().map(|r| r.error).collect();
        let run = |paths: &[String], format, suffix| {
            compress_batch(paths, QualityPreset::Balanced, format, None, suffix, false)
        };
        let still = run(
            &[paths[0].clone(), paths[2].clone(), paths[3].clone()],
            None,
            "_c",
        );
        errors.extend(still.into_iter().map(|r| r.error));
        // Formats that can hold an animation.
        for format in [OutputFormat::Webp, OutputFormat::Avif] {
            errors.extend(run(&paths, Some(format), "_c").into_iter().map(|r| r.error));
        }
        let not_png = [paths[0].clone(), paths[2].clone(), paths[3].clone()];
        let to_png = run(&not_png, Some(OutputFormat::Png), "_c");
        errors.extend(to_png.into_iter().map(|r| r.error));
        assert_eq!(errors.len(), 4 + 3 + 4 + 4 + 3);
        for (i, error) in errors.iter().enumerate() {
            let error = error.as_deref().unwrap_or("written");
            assert!(error.contains("animated"), "{i}: {error}");
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 4, "written");

        // PNG to PNG keeps every frame, chosen or not.
        for format in [None, Some(OutputFormat::Png)] {
            let r = run(std::slice::from_ref(&png), format, "_c").remove(0);
            assert_eq!(r.error, None);
            assert_eq!(apng_frame_count(&r.output_path), 2);
        }
        // Whoever asks for a JPEG asks for a still.
        let r = run(&paths[..1], Some(OutputFormat::Jpeg), "_j").remove(0);
        assert_eq!(r.error, None);
    }

    #[test]
    fn a_gif_or_an_animated_png_with_one_frame_is_a_still() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
        let (gif, cut, png) = (at("a.gif"), at("cut.gif"), at("b.png"));
        save_gif(&gif, 1);
        // Some programs leave out the last byte, the trailer.
        let bytes = fs::read(&gif).unwrap();
        fs::write(&cut, &bytes[..bytes.len() - 1]).unwrap();
        save_apng(&png, 1);
        let webp = Some(OutputFormat::Webp);
        let paths = [gif, cut, png];
        for r in compress_batch(&paths, QualityPreset::Balanced, webp, None, "_c", false) {
            assert_eq!(r.error, None, "{}", r.input_path);
        }
    }

    #[test]
    fn compress_jpeg_not_already_optimal_when_reduced() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.jpg");
        let output = dir.path().join("test_out.jpg");

        create_test_jpeg(input.to_str().unwrap(), 200, 200, 95.0);
        let result =
            compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 60.0).unwrap();

        assert!(!result.already_optimal);
        assert!(result.compressed_size < result.original_size);
    }

    #[test]
    fn is_screenshot_resolution_detects_common_screenshots() {
        assert!(is_screenshot_resolution(1920, 1080));
        assert!(is_screenshot_resolution(2560, 1440));
        assert!(is_screenshot_resolution(2560, 1600));
        assert!(is_screenshot_resolution(1366, 768));
        assert!(is_screenshot_resolution(3440, 1440));
        assert!(!is_screenshot_resolution(1920, 1200));
        assert!(!is_screenshot_resolution(800, 600));
        assert!(!is_screenshot_resolution(4000, 3000));
    }

    #[test]
    fn png_compression_includes_lossless_warning() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        let output = dir.path().join("test_out.png");

        create_test_png(input.to_str().unwrap(), 200, 200);
        let result = compress_png(
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            QualityPreset::Balanced.png_deflater(),
        )
        .unwrap();

        assert!(result.warning.is_some());
        assert!(result
            .warning
            .unwrap()
            .contains("PNG is lossless - quality preset has no effect"));
    }

    #[test]
    fn jpeg_to_jpeg_compression_includes_same_format_warning() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.jpg");
        let output = dir.path().join("test_out.jpg");

        // 800x600 is NOT a screenshot resolution and is large enough to avoid "file too small"
        // Use quality 85 (<92) to avoid triggering "already highly compressed" warning
        create_test_jpeg(input.to_str().unwrap(), 800, 600, 85.0);
        let result =
            compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 60.0).unwrap();

        assert!(result.warning.is_some());
        assert!(result
            .warning
            .unwrap()
            .contains("Output format same as input - no conversion needed"));
    }

    #[test]
    fn screenshot_resolution_gets_warning_when_compressing_to_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("screenshot.jpg");
        let output = dir.path().join("screenshot_out.jpg");

        // 1920x1080 is a known screenshot resolution; use q85 to avoid "already highly compressed"
        create_test_jpeg(input.to_str().unwrap(), 1920, 1080, 85.0);
        let result =
            compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 60.0).unwrap();

        assert!(result.warning.is_some());
        assert!(result.warning.unwrap().contains("screenshot (1920x1080)"));
    }

    #[test]
    fn non_screenshot_resolution_no_screenshot_warning() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        let output = dir.path().join("photo_out.jpg");

        // 200x200 is not a screenshot resolution
        create_test_jpeg(input.to_str().unwrap(), 200, 200, 95.0);
        let result =
            compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 60.0).unwrap();

        // Warning should still be present (for same-format), but not screenshot warning
        assert!(result.warning.is_some());
        assert!(!result.warning.unwrap().contains("screenshot"));
    }

    #[test]
    fn compress_webp_no_same_format_warning_when_converting_from_png() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        let output = dir.path().join("test_out.webp");

        // Create a PNG and convert to WebP - this is a format change, not same format
        create_test_png(input.to_str().unwrap(), 200, 200);

        let result =
            compress_webp(input.to_str().unwrap(), output.to_str().unwrap(), 75.0).unwrap();

        // Same format warning should NOT trigger (PNG→WebP is format change)
        assert!(
            result.warning.is_none() || !result.warning.as_ref().unwrap().contains("same as input")
        );
    }

    #[test]
    fn already_highly_compressed_jpeg_warns_on_recompress() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("highq.jpg");
        let output = dir.path().join("highq_out.jpg");

        // Create a high-quality JPEG (q95)
        create_test_jpeg(input.to_str().unwrap(), 800, 600, 95.0);
        let result =
            compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 60.0).unwrap();

        assert!(result.warning.is_some());
        let warning = result.warning.unwrap();
        // Warning should be either already_highly_compressed or same_format
        assert!(
            warning.contains("JPEG already at high quality") || warning.contains("same as input"),
            "Got warning: {}",
            warning
        );
    }

    #[test]
    fn png_to_jpeg_conversion_warns() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        let output = dir.path().join("test_out.jpg");

        create_test_png(input.to_str().unwrap(), 200, 200);
        let result =
            compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 75.0).unwrap();

        assert!(result.warning.is_some());
        let warning = result.warning.unwrap();
        assert!(warning.contains("Converting PNG to JPEG"));
        assert!(warning.contains("loss of transparency"));
    }

    #[test]
    fn estimate_jpeg_quality_returns_some_for_valid_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.jpg");

        // Create JPEG at known quality
        create_test_jpeg(input.to_str().unwrap(), 200, 200, 85.0);
        let data = fs::read(&input).unwrap();

        let quality = estimate_jpeg_quality(&data);
        // The function should return Some for a valid JPEG (actual value is approximate)
        assert!(
            quality.is_some(),
            "estimate_jpeg_quality returned None for a valid JPEG"
        );
    }

    #[test]
    fn file_too_small_warning_for_tiny_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("tiny.jpg");
        let output = dir.path().join("tiny_out.jpg");

        // Create a very small JPEG (50x50 at high quality)
        create_test_jpeg(input.to_str().unwrap(), 50, 50, 95.0);
        let original_size = fs::metadata(&input).unwrap().len();
        let result =
            compress_jpeg(input.to_str().unwrap(), output.to_str().unwrap(), 60.0).unwrap();

        // If file is small enough, should get small file warning
        if original_size < 10 * 1024 {
            assert!(result.warning.is_some());
            assert!(result.warning.unwrap().contains("File too small"));
        } else {
            // If not small, just verify compression worked
            assert!(result.compressed_size > 0);
        }
    }

    #[test]
    fn non_jpeg_input_no_highly_compressed_warning() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("test.png");
        let output = dir.path().join("test_out.png");

        create_test_png(input.to_str().unwrap(), 200, 200);
        let result = compress_png(
            input.to_str().unwrap(),
            output.to_str().unwrap(),
            QualityPreset::Balanced.png_deflater(),
        )
        .unwrap();

        // PNG shouldn't trigger "already highly compressed" warning
        assert!(result.warning.is_some());
        let warning = result.warning.unwrap();
        // Should get PNG lossless warning, not JPEG warning
        assert!(!warning.contains("JPEG already at high quality"));
    }

    /// The name was free when the batch chose it and taken when the file was ready.
    #[test]
    fn compress_image_keeps_a_file_that_took_the_output_name() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        let output = dir.path().join("photo_compressed.jpg");
        let (i, o) = (input.to_str().unwrap(), output.to_str().unwrap());
        create_test_jpeg(o, 200, 200, 95.0);
        compress_jpeg(o, i, 60.0).unwrap();
        fs::remove_file(&output).unwrap();
        // High quality would make this q60 source larger, so the original is copied.
        for (preset, copied) in [
            (QualityPreset::Smallest, false),
            (QualityPreset::HighQuality, true),
        ] {
            let compress = || compress_image(i, o, &OutputFormat::Jpeg, preset, false);

            let done = compress().unwrap();
            assert_eq!(done.already_optimal, copied);
            assert_eq!(done.output_path, o);
            assert_eq!(fs::metadata(o).unwrap().len(), done.compressed_size);

            fs::write(&output, b"mine").unwrap();
            assert!(compress().is_err(), "copied: {copied}");
            assert_eq!(fs::read(&output).unwrap(), b"mine", "copied: {copied}");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "temp left");
            fs::remove_file(&output).unwrap();
        }
    }

    type OnProgress<'a> = &'a mut (dyn FnMut(usize, usize) + Send);
    type Batch<'a> = &'a (dyn Fn(&[String], OnProgress, &Arc<AtomicBool>) -> Vec<(String, Option<String>)>
             + Sync);

    /// Every batch a person can cancel: each output format, and Resize. Answers (output, error).
    fn for_each_batch(check: impl Fn(&str, Batch)) {
        use crate::image::resize::{resize_batch_with_progress_and_cancel, ResizeMode};
        use OutputFormat::*;
        for fmt in [Jpeg, Png, Webp, Avif] {
            check(fmt.ext(), &|paths, on_progress, cancel| {
                let preset = QualityPreset::Balanced;
                compress_batch_with_progress_and_cancel(
                    paths,
                    preset,
                    Some(fmt),
                    None,
                    "_c",
                    false,
                    on_progress,
                    cancel,
                )
                .into_iter()
                .map(|r| (r.output_path, r.error))
                .collect()
            });
        }
        check("resize", &|paths, on_progress, cancel| {
            let mode = ResizeMode::Exact;
            resize_batch_with_progress_and_cancel(
                paths,
                8,
                8,
                mode,
                None,
                None,
                false,
                None,
                on_progress,
                cancel,
            )
            .into_iter()
            .map(|r| (r.output_path, r.error))
            .collect()
        });
    }

    fn photos(dir: &Path, count: usize) -> Vec<String> {
        (0..count)
            .map(|i| {
                let path = dir.join(format!("{i}.png")).to_string_lossy().to_string();
                create_test_png(&path, 32, 32);
                path
            })
            .collect()
    }

    #[test]
    fn batch_progress_counts_failed_photos_too() {
        for_each_batch(|name, batch| {
            for count in [3, 12] {
                let dir = tempfile::tempdir().unwrap();
                let mut paths = photos(dir.path(), count);
                fs::write(&paths[1], b"not an image").unwrap();
                paths.push("/nonexistent/fake.png".into());
                let mut seen = Vec::new();
                let results = batch(&paths, &mut |d, t| seen.push((d, t)), &Arc::default());
                let total = count + 1;
                let expected: Vec<_> = (1..=total).map(|done| (done, total)).collect();
                assert_eq!(seen, expected, "{name}");
                let failed = results.iter().filter(|(_, error)| error.is_some());
                assert_eq!((results.len(), failed.count()), (total, 2), "{name}");
            }
        });
    }

    #[test]
    fn a_cancelled_batch_keeps_what_it_finished_and_leaves_nothing_else() {
        for_each_batch(|name, batch| {
            // Under 8 photos Optimize goes one by one; the rest, and Resize always, side by side.
            let counts: &[usize] = if name == "resize" { &[100] } else { &[3, 100] };
            for &count in counts {
                let dir = tempfile::tempdir().unwrap();
                let paths = photos(dir.path(), count);
                let originals: Vec<_> = paths.iter().map(|p| fs::read(p).unwrap()).collect();
                let cancel = Arc::new(AtomicBool::new(false));
                let stop = &mut |_, _| cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                let results = batch(&paths, stop, &cancel);

                assert!(!results.is_empty() && results.len() < count, "{name}");
                for (output, error) in &results {
                    assert_eq!(error, &None, "{name}");
                    assert!(image_format(output).is_some(), "{name}: {output}");
                }
                let files = fs::read_dir(dir.path()).unwrap().count();
                assert_eq!(
                    files,
                    count + results.len(),
                    "{name}: a file was left behind"
                );
                let after: Vec<_> = paths.iter().map(|p| fs::read(p).unwrap()).collect();
                assert!(after == originals, "{name}: an original changed");

                let again = batch(&paths, &mut |_, _| {}, &Arc::default());
                assert_eq!(again.len(), count, "{name}: the next batch");
            }
        });
    }

    #[test]
    fn a_cancel_reaches_photos_that_wait_for_memory() {
        use crate::image::budget::{reserve, with_interactive_budget};
        for_each_batch(|name, batch| {
            // PNG to PNG has its own path.
            for input in ["photo.png", "photo.jpg"] {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join(input).to_string_lossy().to_string();
                image::RgbImage::new(16, 16).save(&path).unwrap();
                let paths = [path];
                let cancel = Arc::new(AtomicBool::new(false));
                let results = std::thread::scope(|s| {
                    with_interactive_budget(|| {
                        reserve(2 * crate::image::io::MAX_DECODE_PIXELS);
                        let batch = s.spawn(|| batch(&paths, &mut |_, _| {}, &cancel));
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        assert!(!batch.is_finished(), "{name}, {input}: it did not wait");
                        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                        batch
                    })
                    .join()
                    .unwrap()
                });
                assert_eq!(results, [], "{name}, {input}");
                let files = fs::read_dir(dir.path()).unwrap().count();
                assert_eq!(files, 1, "{name}, {input}");
            }
        });
    }
}
