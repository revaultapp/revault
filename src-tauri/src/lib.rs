mod commands;

use rayon::ThreadPoolBuilder;
use std::thread;

fn init_rayon_pool() {
    let cores = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);
    let cores = cores.max(2);
    let rayon_threads = if cores >= 4 { cores - 1 } else { cores };
    ThreadPoolBuilder::new()
        .num_threads(rayon_threads)
        .build_global()
        .expect("failed to configure rayon thread pool");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_rayon_pool();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|_app| {
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                use tauri::Manager;
                if let Some(window) = _app.get_webview_window("main") {
                    window.set_decorations(false)?;
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::compress::compress_images,
            commands::compress::preview_compress,
            commands::convert::convert_images,
            commands::dedupe::find_duplicates,
            commands::dedupe::cancel_dedupe_scan,
            commands::delete::delete_files,
            commands::gif::export_gif,
            commands::gif::cancel_gif_export,
            commands::gif::estimate_gif_size,
            commands::gif::check_gifski,
            commands::gif::download_gifski,
            commands::privacy::read_metadata,
            commands::privacy::strip_files_selective,
            commands::resize::resize_images,
            commands::scanner::scan_folder,
            commands::scanner::detect_cloud_folders,
            commands::thumbnail::generate_thumbnail,
            commands::thumbnail::get_file_sizes,
            commands::thumbnail::get_image_dimensions,
            commands::video::compress_video,
            commands::video::trim_video,
            commands::video::extract_audio,
            commands::video::cancel_audio_extract,
            commands::video::preview_video_compression,
            commands::video::cancel_video_compress,
            commands::video::check_ffmpeg,
            commands::video::download_ffmpeg,
            commands::pdf::process_pdfs,
            commands::pdf::merge_pdfs,
            commands::pdf::split_pdf,
            commands::pdf::images_to_pdf,
            commands::pdf::pdf_to_images,
            commands::pdf::cancel_pdf_to_images,
            commands::pdf::pdf_page_thumbnails,
            commands::pdf::organize_pdf,
            commands::pdf::reveal_pdf_output,
            commands::pdf::pdf_page_preview,
            commands::pdf::sign_pdf,
            commands::pdf::signature_preview,
            commands::pdf::protect_pdf,
            commands::pdf::unlock_pdf,
            commands::ocr::check_ocr_models,
            commands::ocr::download_ocr_models,
            commands::ocr::make_pdf_searchable,
            commands::ocr::image_to_text,
            commands::ocr::save_ocr_text,
            commands::ocr::cancel_ocr,
            commands::video::reveal_video_output,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
