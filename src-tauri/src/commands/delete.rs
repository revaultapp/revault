use revault_core::dedupe::{self, DeleteResult};

#[tauri::command]
pub async fn delete_files(paths: Vec<String>) -> Result<Vec<DeleteResult>, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(dedupe::delete_files(paths)))
        .await
        .map_err(|e| e.to_string())?
}
