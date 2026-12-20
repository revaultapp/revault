//! The engines some tools need (FFmpeg, gifski, the OCR models, pdfium). The app installs
//! the first three on demand; this server never downloads anything, so a missing engine is
//! a tool error that sends the person to the app.

use revault_core::tools::{ffmpeg, gifski};
use std::path::PathBuf;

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
