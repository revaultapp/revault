use revault_core::Error;
#[tauri::command]
pub async fn generate_thumbnail(path: String, size: Option<u32>) -> Result<String, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        let size = size.unwrap_or(80).clamp(32, 512);
        revault_core::image::io::generate_thumbnail(&path, size).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

#[tauri::command]
pub async fn get_file_sizes(paths: Vec<String>) -> Result<Vec<u64>, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .iter()
            .map(|p| revault_core::paths::validated_file_size(p))
            .collect::<Result<Vec<_>, _>>()
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

#[tauri::command]
pub async fn get_image_dimensions(path: String) -> Result<(u32, u32), Error> {
    tauri::async_runtime::spawn_blocking(move || {
        revault_core::image::io::read_dimensions(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}
