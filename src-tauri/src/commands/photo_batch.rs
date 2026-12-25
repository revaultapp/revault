//! Progress and Cancel for the photo batches of Optimize, Convert and Resize.

use revault_core::cancel::CancelSlot;
use revault_core::Error;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

/// The page a batch belongs to: each runs one at a time, and they can run side by side.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum PhotoTool {
    Compress,
    Convert,
    Resize,
}

static CANCEL: [CancelSlot; 3] = [const { CancelSlot::new() }; 3];

#[derive(Clone, serde::Serialize)]
struct BatchProgress {
    tool: PhotoTool,
    current: usize,
    total: usize,
}

/// Runs a core batch on the blocking pool. After a cancel it still answers `Ok`, with the photos
/// that were finished: `Error::Cancelled` would hide which files exist.
pub(crate) async fn run<T: Send + 'static>(
    app: &AppHandle,
    tool: PhotoTool,
    work: impl FnOnce(&(dyn Fn(usize, usize) + Sync), &Arc<AtomicBool>) -> Vec<T> + Send + 'static,
) -> Result<Vec<T>, Error> {
    let slot = &CANCEL[tool as usize];
    let cancel = slot.start("a photo batch is already running")?;
    let cancel_for_worker = cancel.clone();
    let app = app.clone();
    let result = super::blocking(move || {
        let on_progress = |current, total| {
            let progress = BatchProgress {
                tool,
                current,
                total,
            };
            let _ = app.emit("photo-batch-progress", progress);
        };
        Ok::<_, Error>(work(&on_progress, &cancel_for_worker))
    })
    .await;
    slot.finish(&cancel)?;
    result
}

#[tauri::command]
pub async fn cancel_photo_batch(tool: PhotoTool) -> Result<(), Error> {
    Ok(CANCEL[tool as usize].cancel()?)
}
