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
    let results = tauri::async_runtime::spawn_blocking(move || {
        compress::compress_batch(
            &paths,
            quality_preset.unwrap_or(compress::QualityPreset::Balanced),
            Some(format),
            output_dir.as_deref(),
            "_converted",
            strip_gps,
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    super::allow_preview(
        &app,
        results
            .iter()
            .filter(|r| r.error.is_none())
            .flat_map(|r| [&r.input_path, &r.output_path]),
    );
    Ok(results)
}
