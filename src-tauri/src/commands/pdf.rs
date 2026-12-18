use revault_core::cancel::CancelSlot;
use revault_core::pdf;
use revault_core::Error;
use std::path::PathBuf;
use tauri::path::BaseDirectory;
use tauri::{Emitter, Manager};

static PDF_RENDER_CANCEL: CancelSlot = CancelSlot::new();

#[tauri::command]
pub async fn reveal_pdf_output(path: String) -> Result<(), Error> {
    tauri::async_runtime::spawn_blocking(move || revault_core::tools::reveal_in_file_manager(&path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(Error::from)
}

#[tauri::command]
pub async fn process_pdfs(
    paths: Vec<String>,
    output_dir: Option<String>,
    strip_metadata: bool,
    compress_streams: bool,
    compress_images: bool,
) -> Result<Vec<pdf::optimize::PdfResult>, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        pdf::optimize::process_batch(
            &paths,
            output_dir.as_deref(),
            pdf::optimize::PdfOptions {
                strip_metadata,
                compress_streams,
                compress_images,
            },
        )
    })
    .await
    .map_err(|e| e.to_string().into())
}

#[tauri::command]
pub async fn merge_pdfs(
    paths: Vec<String>,
    output_dir: Option<String>,
) -> Result<pdf::merge_split::MergeResult, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        pdf::merge_split::merge_pdfs(&paths, output_dir.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

#[tauri::command]
pub async fn images_to_pdf(
    paths: Vec<String>,
    output_dir: Option<String>,
    page_size: String,
    margin: String,
) -> Result<pdf::from_images::ImagesToPdfResult, Error> {
    let page_size = match page_size.as_str() {
        "fit" => pdf::from_images::PageSize::Fit,
        "a4" => pdf::from_images::PageSize::A4,
        "letter" => pdf::from_images::PageSize::Letter,
        other => return Err(format!("unknown page size: {other}").into()),
    };
    let margin = match margin.as_str() {
        "none" => pdf::from_images::PageMargin::None,
        "small" => pdf::from_images::PageMargin::Small,
        "big" => pdf::from_images::PageMargin::Big,
        other => return Err(format!("unknown margin: {other}").into()),
    };
    tauri::async_runtime::spawn_blocking(move || {
        pdf::from_images::images_to_pdf(
            &paths,
            output_dir.as_deref(),
            pdf::from_images::ImagesToPdfOptions { page_size, margin },
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

pub(crate) fn pdfium_lib_dir(app: &tauri::AppHandle) -> Result<PathBuf, Error> {
    // Bundled dylib directory. In debug builds only, REVAULT_PDFIUM_PATH (the
    // library FILE) overrides it for dev without a full bundle — gated behind
    // debug_assertions so release binaries can never be coaxed into dlopen-ing
    // an attacker-controlled dylib via the process environment.
    #[cfg(debug_assertions)]
    let dev_override: Option<PathBuf> = std::env::var("REVAULT_PDFIUM_PATH")
        .ok()
        .and_then(|p| PathBuf::from(&p).parent().map(|d| d.to_path_buf()));
    #[cfg(not(debug_assertions))]
    let dev_override: Option<PathBuf> = None;

    match dev_override {
        Some(dir) => Ok(dir),
        None => app
            .path()
            .resolve("resources/pdfium", BaseDirectory::Resource)
            .map_err(|e| Error::from(e.to_string())),
    }
}

#[tauri::command]
pub async fn word_to_pdf(
    input: String,
    output_dir: Option<String>,
) -> Result<pdf::from_docx::DocxToPdfResult, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        pdf::from_docx::docx_to_pdf(&input, output_dir.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

// The password lives only in this call: never logged, never stored.
#[tauri::command]
pub async fn protect_pdf(
    input: String,
    password: String,
    output_dir: Option<String>,
) -> Result<pdf::merge_split::MergeResult, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        pdf::protect::protect_pdf(&input, &password, output_dir.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

#[tauri::command]
pub async fn unlock_pdf(
    input: String,
    password: String,
    output_dir: Option<String>,
) -> Result<pdf::merge_split::MergeResult, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        pdf::protect::unlock_pdf(&input, &password, output_dir.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

// IPC boundary: each param is deserialized by name from the JS invoke call,
// mirroring the flat-argument shape of the other PDF commands (split_pdf etc.).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn pdf_to_images(
    app: tauri::AppHandle,
    input: String,
    pages_mode: String,
    start: Option<u32>,
    end: Option<u32>,
    dpi: u32,
    format: String,
    output_dir: Option<String>,
) -> Result<Vec<String>, Error> {
    let pages = match pages_mode.as_str() {
        "all" => pdf::render::PageSelection::All,
        "range" => pdf::render::PageSelection::Range {
            start: start.ok_or("start is required for range mode")?,
            end: end.ok_or("end is required for range mode")?,
        },
        other => return Err(format!("unknown pages mode: {other}").into()),
    };
    let format = match format.as_str() {
        "jpg" => pdf::render::RasterFormat::Jpg,
        "png" => pdf::render::RasterFormat::Png,
        other => return Err(format!("unknown image format: {other}").into()),
    };
    let lib_dir = pdfium_lib_dir(&app)?;

    let cancel_flag = PDF_RENDER_CANCEL.start("PDF conversion already running")?;
    let cancel_for_worker = cancel_flag.clone();
    let app_for_emit = app.clone();

    let join_result = tauri::async_runtime::spawn_blocking(move || {
        pdf::render::pdf_to_images(
            &lib_dir,
            &input,
            output_dir.as_deref(),
            pdf::render::PdfToImagesOptions { pages, dpi, format },
            cancel_for_worker,
            move |progress| {
                let _ = app_for_emit.emit("pdf-rasterize-progress", &progress);
            },
        )
    })
    .await;

    PDF_RENDER_CANCEL.finish(&cancel_flag)?;
    join_result.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cancel_pdf_to_images() -> Result<(), Error> {
    Ok(PDF_RENDER_CANCEL.cancel()?)
}

#[tauri::command]
pub async fn split_pdf(
    input: String,
    mode: String,
    start: Option<u32>,
    end: Option<u32>,
    output_dir: Option<String>,
) -> Result<Vec<String>, Error> {
    let split_mode = match mode.as_str() {
        "each" => pdf::merge_split::SplitMode::EachPage,
        "range" => pdf::merge_split::SplitMode::Range {
            start: start.ok_or("start is required for range mode")?,
            end: end.ok_or("end is required for range mode")?,
        },
        other => return Err(format!("unknown split mode: {other}").into()),
    };
    tauri::async_runtime::spawn_blocking(move || {
        pdf::merge_split::split_pdf(&input, split_mode, output_dir.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

#[tauri::command]
pub async fn pdf_page_thumbnails(
    app: tauri::AppHandle,
    input: String,
) -> Result<Vec<String>, Error> {
    let lib_dir = pdfium_lib_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || pdf::render::page_thumbnails(&lib_dir, &input))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn organize_pdf(
    input: String,
    pages: Vec<pdf::organize::PageEdit>,
    output_dir: Option<String>,
) -> Result<String, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        pdf::organize::organize_pdf(&input, &pages, output_dir.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

#[tauri::command]
pub async fn pdf_page_preview(
    app: tauri::AppHandle,
    input: String,
    page: u32,
) -> Result<pdf::render::PagePreview, Error> {
    let lib_dir = pdfium_lib_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || pdf::render::page_preview(&lib_dir, &input, page))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sign_pdf(
    input: String,
    signature: pdf::sign::SignatureImage,
    placement: pdf::sign::Placement,
    output_dir: Option<String>,
) -> Result<String, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        pdf::sign::sign_pdf(&input, &signature, placement, output_dir.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}

#[tauri::command]
pub async fn signature_preview(path: String, remove_white: bool) -> Result<String, Error> {
    tauri::async_runtime::spawn_blocking(move || {
        pdf::sign::imported_preview(&path, remove_white).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(Error::from)
}
