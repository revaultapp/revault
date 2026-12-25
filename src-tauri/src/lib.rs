mod commands;
#[cfg(target_os = "macos")]
mod macos_services;

use commands::open::{queue, PendingOpens};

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
    let builder = tauri::Builder::default()
        // First: a second launch (a right-click verb) must hand off its paths and exit before any other setup.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            queue(app, revault_core::open::from_args(&argv, cwd.as_ref()));
        }))
        .manage(PendingOpens::default());
    // WebDriver server for `pnpm e2e` (localhost only); compiled in only with `--features e2e`.
    #[cfg(feature = "e2e")]
    let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    // e2e runs are never seen: the window is created hidden (tauri.e2e.conf.json)
    // and the app does not take focus from the one you are working in.
    #[cfg(all(feature = "e2e", target_os = "macos"))]
    let builder = builder.activate_ignoring_other_apps(false);
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|_app| {
            use tauri::Manager;
            if let Ok(dir) = _app.path().app_local_data_dir() {
                revault_core::paths::join_session(&dir, true);
            }
            #[cfg(target_os = "macos")]
            macos_services::register(_app.handle());
            let args: Vec<String> = std::env::args_os()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let cwd = std::env::current_dir().unwrap_or_default();
            queue(_app.handle(), revault_core::open::from_args(&args, &cwd));
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                if let Some(window) = _app.get_webview_window("main") {
                    window.set_decorations(false)?;
                    // The e2e window starts hidden so it stays out of sight on a macOS desktop;
                    // under xvfb it must be shown, or GTK never resizes or lays it out.
                    #[cfg(feature = "e2e")]
                    window.show()?;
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
            commands::photo_batch::cancel_photo_batch,
            commands::pdf::process_pdfs,
            commands::pdf::merge_pdfs,
            commands::pdf::split_pdf,
            commands::pdf::images_to_pdf,
            commands::pdf::word_to_pdf,
            commands::pdf::pdf_to_images,
            commands::pdf::cancel_pdf_to_images,
            commands::pdf::pdf_page_thumbnails,
            commands::pdf::organize_pdf,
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
            commands::open::take_open_requests,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_app, _event| {
            // "Open With" in Finder: no second process, the files arrive as an event.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                let paths = urls.iter().filter_map(|u| u.to_file_path().ok());
                queue(
                    _app,
                    revault_core::open::from_paths(revault_core::open::OpenAction::Optimize, paths),
                );
            }
        });
}
