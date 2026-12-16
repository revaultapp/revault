use revault_core::image::compress;
use revault_core::image::resize;
use revault_core::Error;

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn resize_images(
    app: tauri::AppHandle,
    paths: Vec<String>,
    width: u32,
    height: u32,
    mode: resize::ResizeMode,
    quality_preset: Option<compress::QualityPreset>,
    output_dir: Option<String>,
    strip_gps: Option<bool>,
    suffix: Option<String>,
) -> Result<Vec<resize::ResizeResult>, Error> {
    let strip_gps = strip_gps.unwrap_or(false);
    let results = tauri::async_runtime::spawn_blocking(move || {
        resize::resize_batch(
            &paths,
            width,
            height,
            mode,
            quality_preset,
            output_dir.as_deref(),
            strip_gps,
            suffix.as_deref(),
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
