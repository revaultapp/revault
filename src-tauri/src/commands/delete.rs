use revault_core::dedupe::{self, CopyToTrash, DeleteResult};
use revault_core::Error;

#[tauri::command]
pub async fn delete_files(copies: Vec<CopyToTrash>) -> Result<Vec<DeleteResult>, Error> {
    tauri::async_runtime::spawn_blocking(move || dedupe::delete_files(copies))
        .await
        .map_err(|e| e.to_string().into())
}
