use revault_core::dedupe::{self, DeleteResult};
use revault_core::Error;

#[tauri::command]
pub async fn delete_files(paths: Vec<String>) -> Result<Vec<DeleteResult>, Error> {
    tauri::async_runtime::spawn_blocking(move || dedupe::delete_files(paths))
        .await
        .map_err(|e| e.to_string().into())
}
