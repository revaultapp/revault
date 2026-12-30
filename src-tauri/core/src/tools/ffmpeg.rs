use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

use ffmpeg_sidecar::download::{unpack_ffmpeg, UNPACK_DIRNAME};

use crate::tools::fetch_verified;

const FFMPEG: &str = if cfg!(windows) {
    "ffmpeg.exe"
} else {
    "ffmpeg"
};
const FFPROBE: &str = if cfg!(windows) {
    "ffprobe.exe"
} else {
    "ffprobe"
};

/// The largest pinned archive (Windows essentials) is ~110 MB.
const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

fn app_support_ffmpeg_path() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("com.revault.desktop").join(FFMPEG))
}

pub(crate) fn get_ffmpeg_path() -> PathBuf {
    if let Some(path) = app_support_ffmpeg_path() {
        if path.exists() {
            return path;
        }
    }
    ffmpeg_sidecar::paths::ffmpeg_path()
}

/// Reaps ffmpeg; its exit status alone says whether the job failed. Decoders
/// log Error lines for damaged frames they skip (a GoPro clip with a zeroed
/// middle, WMV audio with odd timestamps) and ffmpeg still exits 0 with a good
/// file, so `errors` (the Error/Fatal lines it logged) only explain a failure.
/// It can also fail (killed, disk full) without logging any.
pub(crate) fn wait_ffmpeg(
    child: &mut ffmpeg_sidecar::child::FfmpegChild,
    errors: &[String],
) -> Result<(), String> {
    let status = child
        .wait()
        .map_err(|e| format!("ffmpeg wait failed: {e}"))?;
    match errors {
        _ if status.success() => Ok(()),
        [] => Err(format!("ffmpeg exited with {status}")),
        // The last lines name the real cause; a damaged file can log hundreds.
        _ => Err(errors[errors.len().saturating_sub(3)..].join("; ")),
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
    // Until the first frame is out FFmpeg 6 prints "-577014:32:22.77": no time yet.
    Some(h * 3600.0 + m * 60.0 + s).filter(|secs| *secs >= 0.0)
}

pub(crate) fn ffprobe_path() -> PathBuf {
    // ffprobe lives next to ffmpeg (same folder in the sidecar download).
    get_ffmpeg_path().with_file_name(FFPROBE)
}

pub fn ffmpeg_is_available() -> bool {
    both_run(&get_ffmpeg_path())
}

/// Every video job needs ffprobe too, so an install cut off before it is no install.
fn both_run(ffmpeg: &Path) -> bool {
    runs(ffmpeg) && runs(&ffmpeg.with_file_name(FFPROBE))
}

fn runs(binary: &Path) -> bool {
    crate::tools::command(binary)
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
// reuse unpack_ffmpeg (which expects one combined archive).
// Progress resets to 0 for the second download; acceptable for a one-time
// setup step.
fn download_ffmpeg_macos(
    target: &str,
    dest: &Path,
    mut progress_cb: impl FnMut(u64, u64),
) -> Result<(), crate::Error> {
    let source_table = if target == "aarch64-apple-darwin" {
        ffmpeg_arm64_mac_source
    } else {
        ffmpeg_evermeet_source
    };
    for name in ["ffmpeg", "ffprobe"] {
        let (url, expected_hash) =
            source_table(name).ok_or_else(|| format!("No pinned FFmpeg build for '{}'", name))?;
        let bytes = fetch_verified(
            url,
            expected_hash,
            MAX_DOWNLOAD_BYTES,
            &AtomicBool::new(false),
            &mut progress_cb,
        )?;
        extract_single_binary_zip(&bytes, name, dest)?;
    }
    Ok(())
}

pub fn download_ffmpeg(progress_cb: impl FnMut(u64, u64)) -> Result<PathBuf, crate::Error> {
    let dest = app_support_ffmpeg_path()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .ok_or("Could not determine application data directory")?;

    install(&dest, ffmpeg_is_available, |stage| {
        let target = crate::tools::target_triple()?;
        if cfg!(target_os = "macos") {
            return download_ffmpeg_macos(target, stage, progress_cb);
        }
        let (url, expected_hash) = ffmpeg_archive_source(target)
            .ok_or_else(|| format!("No pinned FFmpeg build for platform {}", target))?;
        let bytes = fetch_verified(
            url,
            expected_hash,
            MAX_DOWNLOAD_BYTES,
            &AtomicBool::new(false),
            progress_cb,
        )?;
        unpack_archive(&bytes, stage)
    })?;
    Ok(get_ffmpeg_path())
}

fn unpack_archive(bytes: &[u8], stage: &Path) -> Result<(), crate::Error> {
    // unpack_ffmpeg reads from a file.
    let archive_path = stage.join("ffmpeg-download.archive");
    std::fs::write(&archive_path, bytes)
        .map_err(|e| format!("Failed to save the FFmpeg archive: {}", e))?;
    match unpack_ffmpeg(&archive_path, stage) {
        // It wants a bin/ inside the top folder. The pinned Linux archive has none, so it
        // extracts everything and then finds nothing to move.
        Err(e)
            if e.downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
        {
            take_from_top_folder(stage).map_err(|e| format!("FFmpeg unpack failed: {}", e).into())
        }
        result => result.map_err(|e| format!("FFmpeg unpack failed: {}", e).into()),
    }
}

fn take_from_top_folder(stage: &Path) -> std::io::Result<()> {
    for top in std::fs::read_dir(stage.join(UNPACK_DIRNAME))? {
        let top = top?.path();
        for name in [FFMPEG, FFPROBE] {
            std::fs::rename(top.join(name), stage.join(name))?;
        }
    }
    Ok(())
}

/// Unpacks into a folder of its own and swaps in only binaries that start: a download
/// that fails or is cut off leaves the FFmpeg already in `dest` as it was.
fn install(
    dest: &Path,
    available: impl FnOnce() -> bool,
    unpack: impl FnOnce(&Path) -> Result<(), crate::Error>,
) -> Result<(), crate::Error> {
    // One at a time: a second one would empty the folder the first is filling.
    static INSTALLING: Mutex<()> = Mutex::new(());
    let _one = INSTALLING.lock().unwrap_or_else(|e| e.into_inner());
    // Asked only now, because the one it waited for may have just installed it.
    if available() {
        return Ok(());
    }
    // The name unpack_ffmpeg used straight in `dest`, so leftovers of older versions go too.
    let stage = dest.join(UNPACK_DIRNAME);
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(&stage).map_err(|e| format!("Failed to create ffmpeg dir: {}", e))?;
    let installed = unpack(&stage).and_then(|()| {
        if !both_run(&stage.join(FFMPEG)) {
            return Err("The downloaded FFmpeg does not start".into());
        }
        // ffmpeg last: get_ffmpeg_path uses this folder as soon as ffmpeg is in it.
        for name in [FFPROBE, FFMPEG] {
            std::fs::rename(stage.join(name), dest.join(name))
                .map_err(|e| format!("Failed to install {}: {}", name, e))?;
        }
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&stage);
    installed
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
        // What FFmpeg 6 prints until the first frame is out.
        assert_eq!(parse_time_to_secs("-577014:32:22.77"), None);
    }

    #[cfg(unix)]
    #[test]
    fn wait_ffmpeg_reports_non_zero_exit() {
        let mut failing = FfmpegCommand::new_with_path("false").spawn().unwrap();
        assert!(wait_ffmpeg(&mut failing, &[])
            .unwrap_err()
            .contains("exited"));
        let mut ok = FfmpegCommand::new_with_path("true").spawn().unwrap();
        assert!(wait_ffmpeg(&mut ok, &[]).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn wait_ffmpeg_exit_status_decides_and_logged_errors_explain() {
        let errors: Vec<String> = ["a", "b", "c", "d"].map(String::from).into();
        // Exit 0 with Error lines (a damaged frame skipped): success.
        let mut ok = FfmpegCommand::new_with_path("true").spawn().unwrap();
        assert!(wait_ffmpeg(&mut ok, &errors).is_ok());
        // A real failure reports the last lines it logged.
        let mut failing = FfmpegCommand::new_with_path("false").spawn().unwrap();
        assert_eq!(wait_ffmpeg(&mut failing, &errors).unwrap_err(), "b; c; d");
    }

    #[cfg(unix)]
    fn stub(path: &Path, says: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, format!("#!/bin/sh\necho {says}\n")).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn an_ffmpeg_whose_ffprobe_was_cut_off_is_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let ffmpeg = dir.path().join(FFMPEG);
        stub(&ffmpeg, "new");
        assert!(!both_run(&ffmpeg), "ffprobe missing");
        std::fs::write(dir.path().join(FFPROBE), b"").unwrap();
        assert!(!both_run(&ffmpeg), "ffprobe empty");
        stub(&dir.path().join(FFPROBE), "new");
        assert!(both_run(&ffmpeg));
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_install_leaves_the_working_ffmpeg_alone() {
        let dir = tempfile::tempdir().unwrap();
        let read = |name| std::fs::read_to_string(dir.path().join(name)).unwrap();
        stub(&dir.path().join(FFMPEG), "old");
        stub(&dir.path().join(FFPROBE), "old");

        install(
            dir.path(),
            || false,
            |to| {
                stub(&to.join(FFMPEG), "new");
                Err("Download failed: no internet".into())
            },
        )
        .unwrap_err();
        assert!(read(FFMPEG).contains("old"));

        install(
            dir.path(),
            || false,
            |to| {
                stub(&to.join(FFMPEG), "new");
                std::fs::write(to.join(FFPROBE), b"cut off").unwrap();
                Ok(())
            },
        )
        .unwrap_err();
        assert!(read(FFMPEG).contains("old") && read(FFPROBE).contains("old"));

        install(
            dir.path(),
            || false,
            |to| {
                stub(&to.join(FFMPEG), "new");
                stub(&to.join(FFPROBE), "new");
                Ok(())
            },
        )
        .unwrap();
        assert!(read(FFMPEG).contains("new") && read(FFPROBE).contains("new"));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    /// Leaving the Video page during a download and coming back offers it again.
    #[cfg(unix)]
    #[test]
    fn a_second_install_waits_and_does_not_download_again() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let ffmpeg = dir.path().join(FFMPEG);
        let downloads = AtomicUsize::new(0);
        let slow = || {
            let download = |to: &Path| {
                downloads.fetch_add(1, Ordering::SeqCst);
                stub(&to.join(FFMPEG), "new");
                std::thread::sleep(std::time::Duration::from_millis(300));
                stub(&to.join(FFPROBE), "new");
                Ok(())
            };
            install(dir.path(), || both_run(&ffmpeg), download)
        };
        std::thread::scope(|s| {
            let first = s.spawn(slow);
            std::thread::sleep(std::time::Duration::from_millis(100));
            slow().unwrap();
            first.join().unwrap().unwrap();
        });
        assert_eq!(downloads.into_inner(), 1);
        assert!(both_run(&ffmpeg));
    }

    /// The pinned Linux archive has its binaries straight in its top folder, with no bin/.
    #[test]
    fn an_archive_without_a_bin_folder_unpacks() {
        // Linux unpacks a .tar.xz and nothing here writes one: this is the layout of
        // ffmpeg-6.0.1-amd64-static.tar.xz with a few bytes per binary.
        #[cfg(target_os = "linux")]
        let archive = {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .decode("/Td6WFoAAATm1rRGAgAhARwAAAAQz1jM4Cf/AJBdADNhsOBmbmH8I7Y8XXWboh+HD26HNnPg1c5kRNcxDN5euesEzT1vk6oXPJtcI+j+dXVdUBXOgGkpCfqL7e3fvahCp8xIdU2F05o9LPR9XOVZY3vZI1sV2PkVHrilUkUfxY8lh7Cy1SnDSQy6VbeM6bsJZvCbE6jd6TJjFl+nd5gDfN3WvVv2rJnsX7zrhkhe7gBVkDeKJqG0LQABrAGAUAAAc7QOEbHEZ/sCAAAAAARZWg==")
                .unwrap()
        };
        #[cfg(not(target_os = "linux"))]
        let archive = {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for (name, body) in [(FFMPEG, "the encoder"), (FFPROBE, "the prober")] {
                let options = zip::write::SimpleFileOptions::default();
                zip.start_file(format!("ffmpeg-6.0.1-amd64-static/{name}"), options)
                    .unwrap();
                std::io::Write::write_all(&mut zip, body.as_bytes()).unwrap();
            }
            zip.finish().unwrap().into_inner()
        };
        let stage = tempfile::tempdir().unwrap();
        unpack_archive(&archive, stage.path()).unwrap();
        let read = |name| std::fs::read_to_string(stage.path().join(name)).unwrap();
        assert_eq!(read(FFMPEG), "the encoder");
        assert_eq!(read(FFPROBE), "the prober");
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs the pinned Linux archive (REVAULT_FFMPEG_ARCHIVE)"]
    fn the_real_linux_archive_installs() {
        let archive = std::fs::read(std::env::var("REVAULT_FFMPEG_ARCHIVE").unwrap()).unwrap();
        let pinned = ffmpeg_archive_source("x86_64-unknown-linux-gnu").unwrap().1;
        assert_eq!(crate::tools::sha256_hex(&archive), pinned);
        let dir = tempfile::tempdir().unwrap();
        install(
            dir.path(),
            || false,
            |stage| unpack_archive(&archive, stage),
        )
        .unwrap();
        assert!(both_run(&dir.path().join(FFMPEG)));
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
