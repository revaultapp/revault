use revault_core::Error;
use revault_core::{cloud, scanner};

#[tauri::command]
pub async fn scan_folder(path: String, recursive: bool) -> Result<scanner::ScanResult, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        scanner::scan_folder(&path, recursive).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

#[tauri::command]
pub async fn detect_cloud_folders() -> Result<Vec<cloud::CloudFolder>, Error> {
    tauri::async_runtime::spawn_blocking(cloud::detect_cloud_folders)
        .await
        .map_err(|e| Error::from(e.to_string()))
}
