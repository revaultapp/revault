use super::photo_batch::{self, PhotoTool};
use revault_core::image::compress;
use revault_core::Error;

#[tauri::command]
pub async fn convert_images(
    app: tauri::AppHandle,
    paths: Vec<String>,
    format: compress::OutputFormat,
    quality_preset: Option<compress::QualityPreset>,
    output_dir: Option<String>,
    strip_gps: Option<bool>,
) -> Result<Vec<compress::CompressionResult>, Error> {
    let strip_gps = strip_gps.unwrap_or(false);
    let results = photo_batch::run(&app, PhotoTool::Convert, move |on_progress, cancel| {
        compress::compress_batch_with_progress_and_cancel(
            &paths,
            quality_preset.unwrap_or(compress::QualityPreset::Balanced),
            Some(format),
            output_dir.as_deref(),
            "_converted",
            strip_gps,
            on_progress,
            cancel,
        )
    })
    .await?;
    super::allow_preview(
        &app,
        results
            .iter()
            .filter(|r| r.error.is_none())
            .flat_map(|r| [&r.input_path, &r.output_path]),
    );
    Ok(results)
}
