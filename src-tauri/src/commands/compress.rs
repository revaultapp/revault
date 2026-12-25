use super::photo_batch::{self, PhotoTool};
use revault_core::image::compress;
use revault_core::Error;

#[tauri::command]
pub async fn compress_images(
    app: tauri::AppHandle,
    paths: Vec<String>,
    quality_preset: Option<compress::QualityPreset>,
    format: Option<compress::OutputFormat>,
    output_dir: Option<String>,
    strip_gps: Option<bool>,
) -> Result<Vec<compress::CompressionResult>, Error> {
    let results = photo_batch::run(&app, PhotoTool::Compress, move |on_progress, cancel| {
        compress::compress_batch_with_progress_and_cancel(
            &paths,
            quality_preset.unwrap_or(compress::QualityPreset::Balanced),
            format,
            output_dir.as_deref(),
            "_compressed",
            strip_gps.unwrap_or(false),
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

#[tauri::command]
pub async fn preview_compress(
    all_paths: Vec<String>,
    quality_preset: Option<compress::QualityPreset>,
    format: Option<compress::OutputFormat>,
) -> Result<compress::PreviewResponse, Error> {
    let preset = quality_preset.unwrap_or(compress::QualityPreset::Balanced);
    tauri::async_runtime::spawn_blocking(move || {
        compress::preview_batch(&all_paths, preset, format)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}
