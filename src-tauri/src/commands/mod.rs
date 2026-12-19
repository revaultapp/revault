pub mod compress;
pub mod convert;
pub mod dedupe;
pub mod delete;
pub mod gif;
pub mod ocr;
pub mod open;
pub mod pdf;
pub mod privacy;
pub mod resize;
pub mod scanner;
pub mod thumbnail;
pub mod video;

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
