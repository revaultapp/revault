use revault_core::cancel::CancelSlot;
use revault_core::dedupe;
use revault_core::Error;
use tauri::{AppHandle, Emitter};

static DEDUPE_CANCEL: CancelSlot = CancelSlot::new();

#[derive(Clone, serde::Serialize)]
pub struct ScanProgress {
    pub request_id: u64,
    pub current: usize,
    pub total: usize,
    pub phase: String,
}

#[tauri::command]
pub async fn find_duplicates(
    app: AppHandle,
    paths: Vec<String>,
    recursive: bool,
    mode: dedupe::ScanMode,
    request_id: Option<u64>,
) -> Result<dedupe::FindDuplicatesResult, Error> {
    let request_id = request_id.unwrap_or(0);
    let cancel_flag = DEDUPE_CANCEL.start("dedupe scan already running")?;
    let cancel_for_worker = cancel_flag.clone();
    let app_clone = app.clone();
    let join_result = tauri::async_runtime::spawn_blocking(move || {
        dedupe::find_duplicates_with_progress_and_cancel(
            &paths,
            recursive,
            mode,
            move |current, total, phase| {
                let _ = app_clone.emit(
                    "dedupe-progress",
                    ScanProgress {
                        request_id,
                        current,
                        total,
                        phase: phase.to_string(),
                    },
                );
            },
            &cancel_for_worker,
        )
        .map_err(|e| e.to_string())
    })
    .await;

    DEDUPE_CANCEL.finish(&cancel_flag)?;
    join_result.map_err(|e| e.to_string())?.map_err(Error::from)
}

#[tauri::command]
pub async fn cancel_dedupe_scan() -> Result<(), Error> {
    Ok(DEDUPE_CANCEL.cancel()?)
}
