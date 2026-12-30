//! The engines some tools need (FFmpeg, gifski, the OCR models, pdfium). The app installs
//! the first three on demand; this server never downloads anything, so a missing engine is
//! a tool error that sends the person to the app.

use revault_core::tools::{ffmpeg, gifski, ocr_models};
use std::path::{Path, PathBuf};

/// Where the app keeps what it installs: Tauri's app-data folder for its identifier.
fn app_data() -> Result<PathBuf, String> {
    dirs::data_dir()
        .map(|d| d.join("com.revault.desktop"))
        .ok_or_else(|| "no app-data folder on this system".into())
}

pub(crate) fn require_ffmpeg() -> Result<(), String> {
    if ffmpeg::ffmpeg_is_available() {
        return Ok(());
    }
    Err(
        "FFmpeg is not installed. Open ReVault, go to Video and install the video engine \
         (one click), then try again. This server never downloads it."
            .into(),
    )
}

/// The app-data folder, once gifski (pinned version) is installed there.
pub(crate) fn require_gifski() -> Result<PathBuf, String> {
    require_ffmpeg()?;
    let dir = app_data()?;
    if gifski::check_gifski(&dir)? {
        return Ok(dir);
    }
    Err(
        "The GIF engine (gifski) is not installed. Open ReVault, go to Video, choose GIF and \
         install it, then try again. This server never downloads it."
            .into(),
    )
}

/// The OCR models folder, once the models are installed.
pub(crate) fn require_ocr_models() -> Result<PathBuf, String> {
    let dir = ocr_models::models_dir(&app_data()?);
    if ocr_models::installed(&dir) {
        return Ok(dir);
    }
    Err(
        "The text recognition models are not installed. Open ReVault, go to PDF, choose \
         Recognize text and install them, then try again. This server never downloads them."
            .into(),
    )
}

/// The folder holding the bundled pdfium library, found from the executable the way
/// Tauri finds its resource folder.
// shortcut: mirrors tauri-utils' resource_dir (this crate has no Tauri); revisit if the
// bundle layout changes. Debug builds honour REVAULT_PDFIUM_PATH like the app.
pub(crate) fn pdfium_dir() -> Result<PathBuf, String> {
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("REVAULT_PDFIUM_PATH")
        .and_then(|p| Path::new(&p).parent().map(Path::to_path_buf))
    {
        return Ok(dir);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_dir = exe.parent().unwrap_or(Path::new("."));
    let resources = if cfg!(target_os = "macos") {
        exe_dir.join("../Resources")
    } else if cfg!(target_os = "linux") {
        // .deb/.rpm: /usr/bin/revault -> /usr/lib/ReVault; AppImage: $APPDIR/usr/lib/ReVault,
        // honoured only when this executable really runs from inside $APPDIR.
        let appdir = std::env::var_os("APPDIR")
            .map(PathBuf::from)
            .filter(|a| exe.starts_with(a))
            .map(|a| a.join("usr/lib/ReVault"));
        [Some(exe_dir.join("../lib/ReVault")), appdir]
            .into_iter()
            .flatten()
            .find(|d| d.is_dir())
            .unwrap_or_else(|| exe_dir.to_path_buf())
    } else {
        exe_dir.to_path_buf()
    };
    let dir = resources.join("resources/pdfium");
    if dir.is_dir() {
        return Ok(dir);
    }
    Err(format!(
        "the PDF page engine (pdfium) is not where the ReVault install puts it ({}); reinstall ReVault",
        dir.display()
    ))
}
