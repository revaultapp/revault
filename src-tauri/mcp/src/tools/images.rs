//! Folder scan, compression and conversion, resize.

use super::{yes, BatchOutput, FileResult, Preset};
use crate::server::ReVault;
use revault_core::image::{compress, resize};
use revault_core::scanner;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{tool, tool_router, Json};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;

/// Output image format.
#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Format {
    Jpeg,
    Png,
    Webp,
    Avif,
}

impl Format {
    fn core(self) -> compress::OutputFormat {
        match self {
            Format::Jpeg => compress::OutputFormat::Jpeg,
            Format::Png => compress::OutputFormat::Png,
            Format::Webp => compress::OutputFormat::Webp,
            Format::Avif => compress::OutputFormat::Avif,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
struct ScanParams {
    /// Absolute path of a folder inside an allowed folder, e.g. "/Users/ana/Pictures/Trip".
    folder: String,
    /// Include subfolders.
    #[serde(default = "yes")]
    recursive: bool,
}

#[derive(Deserialize, JsonSchema)]
struct CompressParams {
    /// Absolute paths of image files or folders; a folder means the images inside it.
    /// At most 1000 images per call.
    paths: Vec<String>,
    /// For folders in `paths`: also take images in their subfolders.
    #[serde(default)]
    recursive: bool,
    /// Size and quality trade-off.
    #[serde(default)]
    preset: Preset,
    /// Absolute path of a folder for the new files. Omit to write each next to its original.
    output_dir: Option<String>,
    /// Remove the GPS location from the new files.
    #[serde(default = "yes")]
    strip_gps: bool,
    /// Write nothing; return the files a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, JsonSchema)]
struct ConvertParams {
    /// The format of the new files.
    format: Format,
    #[serde(flatten)]
    rest: CompressParams,
}

/// How the image meets the target size.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum FitMode {
    /// Fit inside width x height, keeping the aspect ratio. Never upscales.
    #[default]
    Fit,
    /// Exactly width x height (may distort).
    Exact,
}

#[derive(Deserialize, JsonSchema)]
struct ResizeParams {
    /// Absolute paths of image files or folders; a folder means the images inside it.
    /// At most 1000 images per call.
    paths: Vec<String>,
    /// For folders in `paths`: also take images in their subfolders.
    #[serde(default)]
    recursive: bool,
    /// Target width in pixels, e.g. 2048.
    width: u32,
    /// Target height in pixels, e.g. 2048.
    height: u32,
    /// How the image meets the target size.
    #[serde(default)]
    mode: FitMode,
    /// Size and quality trade-off of the new files.
    #[serde(default)]
    preset: Preset,
    /// Absolute path of a folder for the new files. Omit to write each next to its original.
    output_dir: Option<String>,
    /// Remove the GPS location from the new files.
    #[serde(default = "yes")]
    strip_gps: bool,
    /// Write nothing; return the files a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

#[derive(Serialize, JsonSchema)]
struct TypeCount {
    extension: String,
    count: usize,
    bytes: u64,
}

#[derive(Serialize, JsonSchema)]
struct ScanOutput {
    folder: String,
    image_count: usize,
    image_bytes: u64,
    /// Largest share first.
    by_type: Vec<TypeCount>,
    /// Files that are not images.
    other_files: u32,
    /// Cloud files not on this computer, left alone so nothing downloads.
    not_downloaded: u32,
    /// Photo libraries of other apps (Photos, Lightroom), never entered.
    skipped_libraries: u32,
}

impl ScanOutput {
    fn new(folder: String, scan: scanner::ScanResult) -> Self {
        let mut types: BTreeMap<String, (usize, u64)> = BTreeMap::new();
        for image in &scan.images {
            let entry = types.entry(image.extension.clone()).or_default();
            entry.0 += 1;
            entry.1 += image.size;
        }
        let mut by_type: Vec<_> = types
            .into_iter()
            .map(|(extension, (count, bytes))| TypeCount {
                extension,
                count,
                bytes,
            })
            .collect();
        by_type.sort_by_key(|t| std::cmp::Reverse(t.bytes));
        Self {
            folder,
            image_count: scan.images.len(),
            image_bytes: scan.total_size,
            by_type,
            other_files: scan.skipped,
            not_downloaded: scan.not_downloaded,
            skipped_libraries: scan.skipped_libraries,
        }
    }
}

impl ReVault {
    async fn encode(
        &self,
        p: CompressParams,
        format: Option<Format>,
        ct: CancellationToken,
    ) -> Result<Json<BatchOutput>, String> {
        let jail = self.jail.clone();
        self.job(ct, move |cancel| {
            let files = jail.images(&p.paths, p.recursive)?;
            let output_dir = jail.output_dir(p.output_dir.as_deref())?;
            let suffix = match format {
                Some(_) => "_converted",
                None => "_compressed",
            };
            if p.dry_run {
                let dir = output_dir.as_deref();
                return Ok(BatchOutput::try_planned(&files, |plan, f| {
                    let format = compress::output_format(f, format.map(Format::core))?;
                    Ok(plan.output(f, dir, suffix, format.ext()))
                }));
            }
            let results = compress::compress_batch_with_progress_and_cancel(
                &files,
                p.preset.core(),
                format.map(Format::core),
                output_dir.as_deref(),
                suffix,
                p.strip_gps,
                |_, _| {},
                cancel,
            );
            Ok(BatchOutput::new(
                results
                    .into_iter()
                    .map(|r| {
                        let note = r.warning.or_else(|| {
                            r.already_optimal.then(|| {
                                "already optimal: the copy keeps the original bytes".into()
                            })
                        });
                        FileResult {
                            note,
                            ..FileResult::new(
                                r.input_path,
                                r.output_path,
                                r.original_size,
                                r.compressed_size,
                                r.error,
                            )
                        }
                    })
                    .collect(),
            ))
        })
        .await
    }
}

#[tool_router(router = images_router, vis = "pub(crate)")]
impl ReVault {
    /// Summarize the images in a folder: how many, total size, and size by file type.
    /// Use it first to see what a folder holds. Read-only: reads names and sizes, never contents.
    #[tool(annotations(
        title = "Scan a folder",
        read_only_hint = true,
        open_world_hint = false
    ))]
    async fn scan_folder(
        &self,
        Parameters(p): Parameters<ScanParams>,
        ct: CancellationToken,
    ) -> Result<Json<ScanOutput>, String> {
        let jail = self.jail.clone();
        self.job(ct, move |_| {
            let folder = jail.path(&p.folder)?;
            let scan = scanner::scan_folder(&folder, p.recursive).map_err(|e| e.to_string())?;
            Ok(Json(ScanOutput::new(folder, scan)))
        })
        .await
    }

    /// Make images smaller in their own format (JPEG, PNG, WebP, AVIF; HEIC becomes WebP).
    /// HEIC and AVIF files are read on macOS and Windows, not on Linux.
    /// Use it to save space or before sharing. Writes new files with a `_compressed` suffix
    /// and returns the bytes saved per file; originals are never changed.
    #[tool(annotations(
        title = "Compress images",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn compress_images(
        &self,
        Parameters(p): Parameters<CompressParams>,
        ct: CancellationToken,
    ) -> Result<Json<BatchOutput>, String> {
        self.encode(p, None, ct).await
    }

    /// Convert images to JPEG, PNG, WebP or AVIF (TIFF, BMP and JPEG XL are read too, and HEIC and
    /// AVIF on macOS and Windows, not on Linux).
    /// Use it when a site or app needs a given format. Writes new files with a `_converted`
    /// suffix; originals are never changed.
    #[tool(annotations(
        title = "Convert images",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn convert_images(
        &self,
        Parameters(p): Parameters<ConvertParams>,
        ct: CancellationToken,
    ) -> Result<Json<BatchOutput>, String> {
        self.encode(p.rest, Some(p.format), ct).await
    }

    /// Resize images to a width and height (by default fit inside, keeping proportions, never
    /// enlarging). Writes new files with a `_resized` suffix; originals are never changed.
    #[tool(annotations(
        title = "Resize images",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn resize_images(
        &self,
        Parameters(p): Parameters<ResizeParams>,
        ct: CancellationToken,
    ) -> Result<Json<BatchOutput>, String> {
        let jail = self.jail.clone();
        self.job(ct, move |cancel| {
            let files = jail.images(&p.paths, p.recursive)?;
            let output_dir = jail.output_dir(p.output_dir.as_deref())?;
            if p.dry_run {
                let dir = output_dir.as_deref();
                return Ok(BatchOutput::try_planned(&files, |plan, f| {
                    let format = resize::output_format(f)?;
                    Ok(plan.output(f, dir, "_resized", format.ext()))
                }));
            }
            let mode = match p.mode {
                FitMode::Fit => resize::ResizeMode::Shrink,
                FitMode::Exact => resize::ResizeMode::Exact,
            };
            let results = resize::resize_batch_with_progress_and_cancel(
                &files,
                p.width,
                p.height,
                mode,
                Some(p.preset.core()),
                output_dir.as_deref(),
                p.strip_gps,
                None,
                |_, _| {},
                cancel,
            );
            Ok(BatchOutput::new(
                results
                    .into_iter()
                    .map(|r| FileResult {
                        note: r
                            .error
                            .is_none()
                            .then(|| format!("{}x{} px", r.new_width, r.new_height)),
                        ..FileResult::new(
                            r.input_path,
                            r.output_path,
                            r.original_size,
                            r.resized_size,
                            r.error,
                        )
                    })
                    .collect(),
            ))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::testing::{fixture, s};
    use std::fs;
    use std::path::Path;

    #[tokio::test]
    async fn scan_folder_counts_by_type() {
        let f = fixture();
        let params = ScanParams {
            folder: s(&f.root),
            recursive: true,
        };
        let Json(out) = f
            .server
            .scan_folder(Parameters(params), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out.image_count, 3);
        assert_eq!(out.other_files, 1);
        assert_eq!(out.by_type[0].extension, "png");
        let outside = ScanParams {
            folder: s(&f.outside),
            recursive: true,
        };
        assert!(f
            .server
            .scan_folder(Parameters(outside), CancellationToken::new())
            .await
            .is_err());
    }

    #[tokio::test]
    async fn convert_writes_new_files_and_compress_refuses_outside_paths() {
        let f = fixture();
        let a = f.root.join("photos/a.png");
        let params = ConvertParams {
            format: Format::Webp,
            rest: CompressParams {
                paths: vec![s(&a)],
                recursive: false,
                preset: Preset::Balanced,
                output_dir: None,
                strip_gps: true,
                dry_run: false,
            },
        };
        let before = fs::read(&a).unwrap();
        let Json(out) = f
            .server
            .convert_images(Parameters(params), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!((out.succeeded, out.failed), (1, 0));
        let output = out.results[0].output.as_deref().unwrap();
        assert!(output.ends_with("a_converted.webp"), "{output}");
        assert_eq!(fs::read(&a).unwrap(), before, "original untouched");

        let outside = CompressParams {
            paths: vec![s(&f.outside.join("secret.png"))],
            recursive: false,
            preset: Preset::Balanced,
            output_dir: None,
            strip_gps: true,
            dry_run: false,
        };
        let err = f
            .server
            .compress_images(Parameters(outside), CancellationToken::new())
            .await
            .err()
            .unwrap();
        assert!(err.contains("outside the allowed folders"), "{err}");
    }

    #[tokio::test]
    async fn resize_writes_resized_copies() {
        let f = fixture();
        let params = ResizeParams {
            paths: vec![s(&f.root.join("photos"))],
            recursive: false,
            width: 32,
            height: 32,
            mode: FitMode::Fit,
            preset: Preset::Balanced,
            output_dir: Some(s(&f.root)),
            strip_gps: true,
            dry_run: false,
        };
        let Json(out) = f
            .server
            .resize_images(Parameters(params), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out.succeeded, 3);
        assert_eq!(out.results[0].note.as_deref(), Some("32x24 px"));
        assert!(Path::new(out.results[0].output.as_deref().unwrap()).starts_with(&f.root));
    }

    #[tokio::test]
    async fn resize_never_enlarges_unless_asked_for_an_exact_size() {
        let f = fixture(); // 64x48 pictures
        for (mode, width, height, expected) in [
            (FitMode::Fit, 4000, 4000, "64x48 px"),
            (FitMode::Fit, 32, 4000, "32x24 px"),
            (FitMode::Exact, 100, 100, "100x100 px"),
        ] {
            let params = ResizeParams {
                paths: vec![s(&f.root.join("photos/a.png"))],
                recursive: false,
                width,
                height,
                mode,
                preset: Preset::Balanced,
                output_dir: None,
                strip_gps: true,
                dry_run: false,
            };
            let ct = CancellationToken::new();
            let Json(out) = f
                .server
                .resize_images(Parameters(params), ct)
                .await
                .unwrap();
            assert_eq!(out.results[0].note.as_deref(), Some(expected));
        }
    }

    /// A dry run names exactly the files the real run then writes, collisions and refusals
    /// included, and writes nothing itself.
    #[tokio::test]
    async fn dry_run_matches_the_real_run_and_writes_nothing() {
        let f = fixture();
        let photos = f.root.join("photos");
        fs::write(photos.join("a_compressed.png"), b"taken").unwrap();
        fs::write(photos.join("b_resized.png"), b"taken").unwrap();
        // Transparent, so WebP, except at full size: one side is over WebP's limit.
        let wide = photos.join("wide.tiff");
        image::RgbaImage::new(16384, 1).save(&wide).unwrap();
        // Refused, so the photo after it gets the first name.
        let (moving, photo) = (photos.join("c.gif"), photos.join("c.jpg"));
        image::codecs::gif::GifEncoder::new(fs::File::create(&moving).unwrap())
            .encode_frames((0..2).map(|_| image::Frame::new(image::RgbaImage::new(4, 4))))
            .unwrap();
        image::RgbImage::new(64, 48).save(&photo).unwrap();
        let files = || fs::read_dir(&photos).unwrap().count();
        let outputs = |out: BatchOutput| -> Vec<_> {
            let results = out.results.into_iter();
            results.map(|r| r.output.or(r.error).unwrap()).collect()
        };
        for dry_run in [true, false] {
            let before = files();
            let compress = CompressParams {
                paths: vec![
                    s(&photos.join("a.png")),
                    s(&photos.join("b.png")),
                    s(&wide),
                    s(&moving),
                    s(&photo),
                ],
                recursive: false,
                preset: Preset::Balanced,
                output_dir: None,
                strip_gps: false,
                dry_run,
            };
            let convert = ConvertParams {
                format: Format::Webp,
                rest: CompressParams {
                    paths: vec![s(&moving), s(&photo)],
                    recursive: false,
                    preset: Preset::Balanced,
                    output_dir: None,
                    strip_gps: false,
                    dry_run,
                },
            };
            let resize = ResizeParams {
                paths: vec![s(&photos.join("b.png")), s(&wide), s(&moving), s(&photo)],
                recursive: false,
                width: 16,
                height: 16,
                mode: FitMode::Fit,
                preset: Preset::Balanced,
                output_dir: None,
                strip_gps: false,
                dry_run,
            };
            let ct = CancellationToken::new;
            let Json(c) = f
                .server
                .compress_images(Parameters(compress), ct())
                .await
                .unwrap();
            let Json(v) = f
                .server
                .convert_images(Parameters(convert), ct())
                .await
                .unwrap();
            let Json(r) = f
                .server
                .resize_images(Parameters(resize), ct())
                .await
                .unwrap();
            assert_eq!(c.dry_run, dry_run);
            assert_eq!((c.failed, v.failed, r.failed), (1, 1, 1));
            let got = [outputs(c), outputs(v), outputs(r)].concat();
            let names: Vec<_> = got
                .iter()
                .map(|o| {
                    if o.starts_with("animated images are not supported") {
                        return "refused";
                    }
                    Path::new(o).file_name().unwrap().to_str().unwrap()
                })
                .collect();
            assert_eq!(
                names,
                [
                    "a_compressed_2.png",
                    "b_compressed.png",
                    "wide_compressed.jpg",
                    "refused",
                    "c_compressed.jpg",
                    "refused",
                    "c_converted.webp",
                    "b_resized_2.png",
                    "wide_resized.webp",
                    "refused",
                    "c_resized.jpg"
                ]
            );
            assert_eq!(files() - before, if dry_run { 0 } else { 8 });
        }
    }
}
