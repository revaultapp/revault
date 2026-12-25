use super::blocking;
use revault_core::Error;

#[tauri::command]
pub async fn generate_thumbnail(path: String, size: Option<u32>) -> Result<String, Error> {
    blocking(move || revault_core::image::io::generate_thumbnail(&path, size.unwrap_or(80))).await
}

#[tauri::command]
pub async fn get_file_sizes(paths: Vec<String>) -> Result<Vec<u64>, Error> {
    blocking(move || {
        paths
            .iter()
            .map(|p| revault_core::paths::validated_file_size(p))
            .collect::<Result<Vec<_>, _>>()
    })
    .await
}

#[tauri::command]
pub async fn get_image_dimensions(path: String) -> Result<(u32, u32), Error> {
    blocking(move || revault_core::image::io::read_dimensions(&path)).await
}
