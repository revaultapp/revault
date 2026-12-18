pub mod ffmpeg;
pub mod gifski;
pub mod ocr_models;

pub(crate) fn target_triple() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-gnu"),
        ("windows", "x86_64") => Ok("x86_64-pc-windows-msvc"),
        _ => Err("This platform is not supported for GIF export".to_string()),
    }
}

pub fn reveal_in_file_manager(path: &str) -> Result<(), String> {
    let canonical = crate::paths::validate_input_path(path, false)?;
    let canonical_str = canonical
        .to_str()
        .ok_or_else(|| "Path contains invalid UTF-8".to_string())?;

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", canonical_str])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .args(["/select,", canonical_str])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        let dir = canonical
            .parent()
            .unwrap_or(&canonical)
            .to_str()
            .unwrap_or(canonical_str);
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_triple_current_platform_supported_or_errors_friendly() {
        // Just verify it returns a well-formed result on this platform.
        match target_triple() {
            Ok(t) => {
                assert!(!t.is_empty());
                assert!(t.contains('-'));
            }
            Err(e) => assert!(e.contains("not supported")),
        }
    }
}
