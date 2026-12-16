use revault_core::scanner;
use revault_core::Error;

#[tauri::command]
pub async fn scan_folder(path: String, recursive: bool) -> Result<scanner::ScanResult, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        scanner::scan_folder(&path, recursive).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}
