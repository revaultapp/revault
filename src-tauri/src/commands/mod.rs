pub mod compress;
pub mod convert;
pub mod dedupe;
pub mod delete;
pub mod gif;
pub mod ocr;
pub mod open;
pub mod pdf;
pub mod photo_batch;
pub mod privacy;
pub mod resize;
pub mod scanner;
pub mod thumbnail;
pub mod video;

use revault_core::Error;

/// Runs core work on the blocking pool (it is CPU or disk bound) and turns
/// its error, whichever family (`String`, `Box<dyn Error>`, `Error`), into
/// the wire `Error` on that thread.
pub(crate) async fn blocking<T, E>(
    work: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, Error>
where
    T: Send + 'static,
    E: Into<Error>,
{
    tauri::async_runtime::spawn_blocking(move || work().map_err(Into::into))
        .await
        .map_err(|e| e.to_string())?
}

/// The asset-protocol scope starts empty (tauri.conf.json); this lets the
/// webview's before/after preview read exactly the given files.
pub(crate) fn allow_preview<'a>(
    app: &tauri::AppHandle,
    paths: impl IntoIterator<Item = &'a String>,
) {
    use tauri::Manager;
    let scope = app.asset_protocol_scope();
    for path in paths {
        // is_allowed() canonicalizes the requested path, so the pattern must be too.
        if let Ok(canonical) = std::fs::canonicalize(path) {
            // A failure only hides the preview; the files are already written.
            let _ = scope.allow_file(canonical);
        }
    }
}

#[derive(serde::Serialize, Clone)]
struct DownloadProgress {
    downloaded: u64,
    total: u64,
    percent: f32,
}

/// One progress payload for the FFmpeg, gifski and OCR model downloads.
pub(crate) fn emit_download_progress(
    app: &tauri::AppHandle,
    event: &str,
    downloaded: u64,
    total: u64,
) {
    use tauri::Emitter;
    let percent = (downloaded as f32 / total.max(1) as f32 * 100.0).min(100.0);
    let progress = DownloadProgress {
        downloaded,
        total,
        percent,
    };
    let _ = app.emit(event, progress);
}
