use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn app_support_ffmpeg_path() -> Option<PathBuf> {
    let data_dir = dirs::data_dir()?;
    let ffmpeg_dir = data_dir.join("com.revault.desktop");
    let binary = ffmpeg_dir.join(if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    });
    Some(binary)
}

pub(crate) fn get_ffmpeg_path() -> PathBuf {
    if let Some(path) = app_support_ffmpeg_path() {
        if path.exists() {
            return path;
        }
    }
    ffmpeg_sidecar::paths::ffmpeg_path()
}

/// Reaps ffmpeg and turns a non-zero exit into an error: ffmpeg can fail
/// (killed, disk full, muxer error) without logging at Error level.
pub(crate) fn wait_ffmpeg(child: &mut ffmpeg_sidecar::child::FfmpegChild) -> Result<(), String> {
    match child.wait() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("ffmpeg exited with {status}")),
        Err(e) => Err(format!("ffmpeg wait failed: {e}")),
    }
}

pub(crate) fn parse_time_to_secs(time: &str) -> Option<f64> {
    let parts: Vec<&str> = time.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h: f64 = parts[0].parse().ok()?;
    let m: f64 = parts[1].parse().ok()?;
    let s: f64 = parts[2].parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

pub(crate) fn ffprobe_path() -> PathBuf {
    // ffprobe lives next to ffmpeg (same folder in the sidecar download).
    let ffmpeg = get_ffmpeg_path();
    let name = if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    ffmpeg
        .parent()
        .map(|p| p.join(name))
        .unwrap_or_else(|| PathBuf::from(name))
}

pub fn ffmpeg_is_available() -> bool {
    let path = get_ffmpeg_path();
    std::process::Command::new(path)
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

// Windows: GyanD/codexffmpeg is a per-version tagged GitHub release (not BtbN's
// dated "autobuild-*" tags, which get pruned once superseded — pinning one of
// those 404s as soon as it ages out). Presumed non-pruned based on Gyan's
// multi-year history of keeping past version tags around.
// Linux: johnvansickle.com's old-releases/ directory is an append-only archive
// of exact version+arch static builds that is never pruned (unlike the
// floating "release"/"latest" pointer at the top level, which is overwritten
// on every new build). ffmpeg 6.0.1 is the newest build available there.
// GPL static builds — required because VideoPreset::codec() uses libx264/libx265.
// SHA-256 computed locally against the downloaded bytes, not the source's own
// checksums.sha256 file.
fn ffmpeg_archive_source(target: &str) -> Option<(&'static str, &'static str)> {
    match target {
        "x86_64-pc-windows-msvc" => Some((
            "https://github.com/GyanD/codexffmpeg/releases/download/8.1.2/ffmpeg-8.1.2-essentials_build.zip",
            "db580001caa24ac104c8cb856cd113a87b0a443f7bdf47d8c12b1d740584a2ec",
        )),
        "x86_64-unknown-linux-gnu" => Some((
            "https://johnvansickle.com/ffmpeg/old-releases/ffmpeg-6.0.1-amd64-static.tar.xz",
            "28268bf402f1083833ea269331587f60a242848880073be8016501d864bd07a5",
        )),
        _ => None,
    }
}

// evermeet.cx publishes per-version snapshot URLs (unlike the floating
// getrelease/zip "latest" pointer) but only builds for Intel Macs. Apple
// Silicon is covered separately by ffmpeg_arm64_mac_source below.
fn ffmpeg_evermeet_source(binary: &str) -> Option<(&'static str, &'static str)> {
    match binary {
        "ffmpeg" => Some((
            "https://evermeet.cx/ffmpeg/ffmpeg-8.1.2.zip",
            "e91df72a1ee7c26606f90dd2dd4dcccc6a75140ff9ea6fdd50faae828b82ba69",
        )),
        "ffprobe" => Some((
            "https://evermeet.cx/ffmpeg/ffprobe-8.1.2.zip",
            "399b93f0b9862f69767afa343e90c2f48d7e7958cadbb6deb76a012d0e3b7ce3",
        )),
        _ => None,
    }
}

// Built by ReVault from pinned sources (scripts/build-ffmpeg-macos.sh, run by
// .github/workflows/ffmpeg-release.yml), because no third-party arm64 build ships
// its complete GPL source. The release also carries the exact source tarballs,
// the build script and BUILD-INFO.txt. To bump: dispatch the workflow with a new
// tag, then copy the two zip hashes from that release's SHA256SUMS.
fn ffmpeg_arm64_mac_source(binary: &str) -> Option<(&'static str, &'static str)> {
    match binary {
        "ffmpeg" => Some((
            "https://github.com/revaultapp/revault/releases/download/ffmpeg-arm64-mac-v8.1.4-r1/ffmpeg-8.1.4-macos-arm64.zip",
            "62e31df0bb844f1f87742a9aa12e89b1747ee99bb1457010860b80ab4e7283fa",
        )),
        "ffprobe" => Some((
            "https://github.com/revaultapp/revault/releases/download/ffmpeg-arm64-mac-v8.1.4-r1/ffprobe-8.1.4-macos-arm64.zip",
            "a200616e4b5af70b78b98dca1c1e7533ccef80f4298e1430162ace5c4284c4db",
        )),
        _ => None,
    }
}

fn verify_sha256(bytes: &[u8], expected: &str, archive_path: &Path) -> Result<(), String> {
    let hash = Sha256::digest(bytes);
    let hex: String = hash.iter().map(|b| format!("{:02x}", b)).collect();
    if hex != expected {
        let _ = std::fs::remove_file(archive_path);
        return Err(format!(
            "FFmpeg download failed integrity check (expected {}, got {}) — file removed",
            expected, hex
        ));
    }
    Ok(())
}

fn extract_single_binary_zip(bytes: &[u8], binary_name: &str, dest: &Path) -> Result<(), String> {
    let reader = std::io::Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| format!("FFmpeg archive is corrupted: {}", e))?;
    let mut file = archive
        .by_name(binary_name)
        .map_err(|_| format!("FFmpeg archive missing expected binary '{}'", binary_name))?;
    let out_path = dest.join(binary_name);
    let mut out = std::fs::File::create(&out_path)
        .map_err(|e| format!("Failed to write {}: {}", binary_name, e))?;
    std::io::copy(&mut file, &mut out)
        .map_err(|e| format!("Failed to write {}: {}", binary_name, e))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&out_path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("Failed to mark {} executable: {}", binary_name, e))?;
    }
    Ok(())
}

// macOS (Intel via evermeet.cx, Apple Silicon via our self-hosted release) —
// both ship ffmpeg/ffprobe as two separate single-binary zips, so this can't
// reuse unpack_ffmpeg_without_extras (which expects one combined archive).
// Progress resets to 0 for the second download; acceptable for a one-time
// setup step.
fn download_ffmpeg_macos(
    target: &str,
    dest: &Path,
    progress_cb: impl Fn(u64, u64) + Send + 'static,
) -> Result<PathBuf, String> {
    use ffmpeg_sidecar::download::{
        download_ffmpeg_package_with_progress, FfmpegDownloadProgressEvent,
    };

    let source_table = if target == "aarch64-apple-darwin" {
        ffmpeg_arm64_mac_source
    } else {
        ffmpeg_evermeet_source
    };

    for name in ["ffmpeg", "ffprobe"] {
        let (url, expected_hash) =
            source_table(name).ok_or_else(|| format!("No pinned FFmpeg build for '{}'", name))?;
        let archive_path = download_ffmpeg_package_with_progress(url, dest, |event| {
            if let FfmpegDownloadProgressEvent::Downloading {
                total_bytes,
                downloaded_bytes,
            } = event
            {
                progress_cb(downloaded_bytes, total_bytes);
            }
        })
        .map_err(|e| format!("FFmpeg download failed: {}", e))?;

        let bytes = std::fs::read(&archive_path)
            .map_err(|e| format!("Failed to read downloaded archive: {}", e))?;
        verify_sha256(&bytes, expected_hash, &archive_path)?;
        extract_single_binary_zip(&bytes, name, dest)?;
        let _ = std::fs::remove_file(&archive_path);
    }

    let path = get_ffmpeg_path();
    if !path.exists() {
        return Err("FFmpeg binary not found after download".into());
    }
    Ok(path)
}

pub fn download_ffmpeg(progress_cb: impl Fn(u64, u64) + Send + 'static) -> Result<PathBuf, String> {
    use ffmpeg_sidecar::download::{
        download_ffmpeg_package_with_progress, unpack_ffmpeg, FfmpegDownloadProgressEvent,
    };

    if ffmpeg_is_available() && ffprobe_path().exists() {
        return Ok(get_ffmpeg_path());
    }

    let dest = app_support_ffmpeg_path()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .ok_or("Could not determine application data directory")?;

    std::fs::create_dir_all(&dest).map_err(|e| format!("Failed to create ffmpeg dir: {}", e))?;

    let target = crate::tools::target_triple()?;

    if target == "aarch64-apple-darwin" || target == "x86_64-apple-darwin" {
        return download_ffmpeg_macos(target, &dest, progress_cb);
    }

    let (url, expected_hash) = ffmpeg_archive_source(target)
        .ok_or_else(|| format!("No pinned FFmpeg build for platform {}", target))?;

    let archive_path = download_ffmpeg_package_with_progress(url, &dest, move |event| {
        if let FfmpegDownloadProgressEvent::Downloading {
            total_bytes,
            downloaded_bytes,
        } = event
        {
            progress_cb(downloaded_bytes, total_bytes);
        }
    })
    .map_err(|e| format!("FFmpeg download failed: {}", e))?;

    let bytes = std::fs::read(&archive_path)
        .map_err(|e| format!("Failed to read downloaded archive: {}", e))?;
    verify_sha256(&bytes, expected_hash, &archive_path)?;

    unpack_ffmpeg(&archive_path, &dest).map_err(|e| format!("FFmpeg unpack failed: {}", e))?;

    let path = get_ffmpeg_path();
    if !path.exists() {
        return Err("FFmpeg binary not found after download".into());
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use ffmpeg_sidecar::command::FfmpegCommand;

    #[test]
    fn test_parse_time_to_secs() {
        assert_eq!(parse_time_to_secs("01:30:15.50"), Some(5415.5));
        assert_eq!(parse_time_to_secs("00:00:00.00"), Some(0.0));
        assert_eq!(parse_time_to_secs("00:01:00.00"), Some(60.0));
        assert_eq!(parse_time_to_secs("invalid"), None);
        assert_eq!(parse_time_to_secs("00:00"), None);
    }

    #[cfg(unix)]
    #[test]
    fn wait_ffmpeg_reports_non_zero_exit() {
        let mut failing = FfmpegCommand::new_with_path("false").spawn().unwrap();
        assert!(wait_ffmpeg(&mut failing).unwrap_err().contains("exited"));
        let mut ok = FfmpegCommand::new_with_path("true").spawn().unwrap();
        assert!(wait_ffmpeg(&mut ok).is_ok());
    }

    #[test]
    fn verify_sha256_rejects_tampered_archive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fake-ffmpeg.zip");
        std::fs::write(&path, b"not the real archive bytes").unwrap();

        let err = verify_sha256(b"not the real archive bytes", &"0".repeat(64), &path).unwrap_err();

        assert!(err.contains("integrity check"), "got: {}", err);
        assert!(
            !path.exists(),
            "tampered archive should be deleted after a hash mismatch"
        );
    }

    #[test]
    fn verify_sha256_accepts_matching_hash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("real-ffmpeg.zip");
        let bytes = b"the real archive bytes";
        std::fs::write(&path, bytes).unwrap();
        let hex: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect();

        assert!(verify_sha256(bytes, &hex, &path).is_ok());
        assert!(path.exists(), "verified archive must not be deleted");
    }

    #[test]
    fn ffmpeg_archive_source_covers_pinned_targets_only() {
        assert!(ffmpeg_archive_source("x86_64-pc-windows-msvc").is_some());
        assert!(ffmpeg_archive_source("x86_64-unknown-linux-gnu").is_some());
        // macOS is handled by ffmpeg_evermeet_source / ffmpeg_arm64_mac_source, not this table.
        assert!(ffmpeg_archive_source("x86_64-apple-darwin").is_none());
        assert!(ffmpeg_archive_source("aarch64-apple-darwin").is_none());
        assert!(ffmpeg_archive_source("unknown-target").is_none());
    }

    #[test]
    fn ffmpeg_evermeet_source_covers_known_binaries_only() {
        assert!(ffmpeg_evermeet_source("ffmpeg").is_some());
        assert!(ffmpeg_evermeet_source("ffprobe").is_some());
        assert!(ffmpeg_evermeet_source("ffplay").is_none());
    }

    #[test]
    fn ffmpeg_arm64_mac_source_covers_known_binaries_only() {
        assert!(ffmpeg_arm64_mac_source("ffmpeg").is_some());
        assert!(ffmpeg_arm64_mac_source("ffprobe").is_some());
        assert!(ffmpeg_arm64_mac_source("ffplay").is_none());
    }

    #[test]
    fn extract_single_binary_zip_writes_executable_file() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("archive.zip");
        {
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file("ffmpeg", zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut writer, b"fake binary contents").unwrap();
            writer.finish().unwrap();
        }
        let bytes = std::fs::read(&zip_path).unwrap();

        extract_single_binary_zip(&bytes, "ffmpeg", dir.path()).unwrap();

        let out_path = dir.path().join("ffmpeg");
        assert_eq!(std::fs::read(&out_path).unwrap(), b"fake binary contents");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&out_path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }
    }

    #[test]
    fn extract_single_binary_zip_errors_on_missing_entry() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("archive.zip");
        {
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file("other-file", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.finish().unwrap();
        }
        let bytes = std::fs::read(&zip_path).unwrap();

        let err = extract_single_binary_zip(&bytes, "ffmpeg", dir.path()).unwrap_err();
        assert!(err.contains("missing expected binary"), "got: {}", err);
    }
}
