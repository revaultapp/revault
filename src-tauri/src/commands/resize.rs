use super::photo_batch::{self, PhotoTool};
use revault_core::image::compress;
use revault_core::image::resize;
use revault_core::Error;

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn resize_images(
    app: tauri::AppHandle,
    // Convert's social export resizes too, under its own page's Cancel.
    tool: PhotoTool,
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
    let results = photo_batch::run(&app, tool, move |on_progress, cancel| {
        resize::resize_batch_with_progress_and_cancel(
            &paths,
            width,
            height,
            mode,
            quality_preset,
            output_dir.as_deref(),
            strip_gps,
            suffix.as_deref(),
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
