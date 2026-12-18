use revault_core::cancel::CancelSlot;
use revault_core::tools::ocr_models;
use revault_core::{ocr, pdf, Error};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};

/// One slot for the model download and every OCR job: they share the models.
static OCR_CANCEL: CancelSlot = CancelSlot::new();

fn models_dir(app: &AppHandle) -> Result<PathBuf, Error> {
    let app_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(ocr_models::models_dir(&app_data))
}

#[tauri::command]
pub async fn check_ocr_models(app: AppHandle) -> Result<bool, Error> {
    let dir = models_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || ocr_models::installed(&dir))
        .await
        .map_err(|e| Error::from(e.to_string()))
}

#[derive(Serialize, Clone)]
struct DownloadProgress {
    downloaded: u64,
    total: u64,
    percent: f32,
}

#[tauri::command]
pub async fn download_ocr_models(app: AppHandle) -> Result<(), Error> {
    let dir = models_dir(&app)?;
    let flag = OCR_CANCEL.start("Text recognition is already running")?;
    let worker_flag = flag.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        ocr_models::download(&dir, &worker_flag, |downloaded, total| {
            let percent = (downloaded as f32 / total.max(1) as f32 * 100.0).min(100.0);
            let _ = app.emit(
                "ocr-download-progress",
                DownloadProgress {
                    downloaded,
                    total,
                    percent,
                },
            );
        })
    })
    .await;
    OCR_CANCEL.finish(&flag)?;
    result.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn make_pdf_searchable(
    app: AppHandle,
    input: String,
    output_dir: Option<String>,
) -> Result<pdf::searchable::SearchableResult, Error> {
    let lib_dir = super::pdf::pdfium_lib_dir(&app)?;
    let models = models_dir(&app)?;
    let flag = OCR_CANCEL.start("Text recognition is already running")?;
    let worker_flag = flag.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        pdf::searchable::make_searchable(
            &lib_dir,
            &models,
            &input,
            output_dir.as_deref(),
            &worker_flag,
            |progress| {
                let _ = app.emit("ocr-progress", &progress);
            },
        )
    })
    .await;
    OCR_CANCEL.finish(&flag)?;
    result.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn image_to_text(app: AppHandle, input: String) -> Result<String, Error> {
    let models = models_dir(&app)?;
    let flag = OCR_CANCEL.start("Text recognition is already running")?;
    let worker_flag = flag.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        ocr::image_to_text(&models, &input, &worker_flag)
    })
    .await;
    OCR_CANCEL.finish(&flag)?;
    result.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn save_ocr_text(
    input: String,
    output_dir: Option<String>,
    text: String,
) -> Result<String, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        ocr::save_text(&input, output_dir.as_deref(), &text)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

#[tauri::command]
pub async fn cancel_ocr() -> Result<(), Error> {
    Ok(OCR_CANCEL.cancel()?)
}
