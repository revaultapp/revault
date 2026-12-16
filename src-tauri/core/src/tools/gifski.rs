use std::io::Read;
use std::path::{Path, PathBuf};

use crate::tools::target_triple;

pub const GIFSKI_VERSION: &str = "1.34.0";

const GIFSKI_RELEASE_BASE: &str = "https://github.com/revaultapp/revault/releases/download";

fn gifski_filename() -> &'static str {
    if cfg!(windows) {
        "gifski.exe"
    } else {
        "gifski"
    }
}

pub fn gifski_binary_path(app_data_dir: &Path) -> Result<PathBuf, String> {
    // Dev/test-only override: a release binary must never exec a path taken
    // from the process environment (same gate as REVAULT_PDFIUM_PATH).
    #[cfg(debug_assertions)]
    if let Ok(p) = std::env::var("REVAULT_GIFSKI_PATH") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Ok(pb);
        }
        return Err(format!(
            "REVAULT_GIFSKI_PATH points to missing file: {}",
            pb.display()
        ));
    }
    let candidate = app_data_dir.join("bin").join(gifski_filename());
    if candidate.is_file() {
        return Ok(candidate);
    }
    Err("gifski binary not found — install via `download_gifski`".to_string())
}

pub fn expected_sha256(target: &str) -> Option<&'static str> {
    match target {
        "aarch64-apple-darwin" => {
            Some("16c16058302d117df0751f59ef24570d59c518f3a587488b11ccd78df756092e")
        }
        "x86_64-apple-darwin" => {
            Some("c6719e99f59c98ac7e0ef23a6f724352f972d41bd3395a9c6f3b18b92a1e654b")
        }
        "x86_64-pc-windows-msvc" => {
            Some("ed3960edd04028a30521aeacdd59a7f84efe8309e59aba40b8bbaf341d330370")
        }
        "x86_64-unknown-linux-gnu" => {
            Some("730bbb643e3307f0379e4aa9993587b3561c280813f8a053d181b06ce322a5d7")
        }
        _ => None,
    }
}

pub fn download_url(target: &str) -> String {
    let ext = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!(
        "{}/gifski-v{}/gifski-{}-{}.{}",
        GIFSKI_RELEASE_BASE, GIFSKI_VERSION, GIFSKI_VERSION, target, ext
    )
}

pub fn gifski_installed_version(binary: &Path) -> Result<String, String> {
    let out = std::process::Command::new(binary)
        .arg("--version")
        .output()
        .map_err(|e| format!("Could not run gifski: {}", e))?;
    if !out.status.success() {
        return Err("The installation failed".to_string());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    // Expect stdout like "gifski 1.34.0\n"
    let first = stdout.lines().next().unwrap_or("").trim();
    let version = first
        .strip_prefix("gifski ")
        .ok_or_else(|| "The installation failed".to_string())?
        .trim();
    if version.is_empty() {
        return Err("The installation failed".to_string());
    }
    Ok(version.to_string())
}

pub fn check_gifski(app_data_dir: &Path) -> Result<bool, String> {
    let path = match gifski_binary_path(app_data_dir) {
        Ok(p) => p,
        Err(_) => return Ok(false),
    };
    match gifski_installed_version(&path) {
        Ok(v) => Ok(v == GIFSKI_VERSION),
        Err(_) => Ok(false),
    }
}

fn extract_tar_gz(archive_bytes: &[u8], dest_dir: &Path) -> Result<PathBuf, String> {
    let gz = flate2::read::GzDecoder::new(archive_bytes);
    let mut archive = tar::Archive::new(gz);
    let mut binary_out: Option<PathBuf> = None;
    let unverified = dest_dir.join(format!("{}.unverified", gifski_filename()));
    let license_out = dest_dir.join("gifski-LICENSE.txt");
    for entry in archive
        .entries()
        .map_err(|e| format!("The download was corrupted — please try again ({})", e))?
    {
        let mut entry =
            entry.map_err(|e| format!("The download was corrupted — please try again ({})", e))?;
        let path = entry
            .path()
            .map_err(|e| format!("The download was corrupted — please try again ({})", e))?
            .into_owned();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name == "gifski" {
            let mut f = std::fs::File::create(&unverified)
                .map_err(|e| format!("Could not write the binary: {}", e))?;
            std::io::copy(&mut entry, &mut f)
                .map_err(|e| format!("The download was corrupted — please try again ({})", e))?;
            binary_out = Some(unverified.clone());
        } else if name.eq_ignore_ascii_case("LICENSE")
            || name.eq_ignore_ascii_case("LICENSE.txt")
            || name.eq_ignore_ascii_case("LICENSE.md")
        {
            let mut f = std::fs::File::create(&license_out)
                .map_err(|e| format!("Could not write the license file: {}", e))?;
            let _ = std::io::copy(&mut entry, &mut f);
        }
    }
    binary_out.ok_or_else(|| "The download was corrupted — please try again".to_string())
}

fn extract_zip(archive_bytes: &[u8], dest_dir: &Path) -> Result<PathBuf, String> {
    let reader = std::io::Cursor::new(archive_bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| format!("The download was corrupted — please try again ({})", e))?;
    let unverified = dest_dir.join(format!("{}.unverified", gifski_filename()));
    let license_out = dest_dir.join("gifski-LICENSE.txt");
    let mut binary_out: Option<PathBuf> = None;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("The download was corrupted — please try again ({})", e))?;
        let enclosed = match entry.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => continue,
        };
        let name = enclosed
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name == "gifski.exe" {
            let mut f = std::fs::File::create(&unverified)
                .map_err(|e| format!("Could not write the binary: {}", e))?;
            std::io::copy(&mut entry, &mut f)
                .map_err(|e| format!("The download was corrupted — please try again ({})", e))?;
            binary_out = Some(unverified.clone());
        } else if name.eq_ignore_ascii_case("LICENSE")
            || name.eq_ignore_ascii_case("LICENSE.txt")
            || name.eq_ignore_ascii_case("LICENSE.md")
        {
            let mut f = std::fs::File::create(&license_out)
                .map_err(|e| format!("Could not write the license file: {}", e))?;
            let _ = std::io::copy(&mut entry, &mut f);
        }
    }
    binary_out.ok_or_else(|| "The download was corrupted — please try again".to_string())
}

pub fn download_and_install<F>(app_data_dir: &Path, mut emit_progress: F) -> Result<PathBuf, String>
where
    F: FnMut(u64, u64),
{
    eprintln!(
        "[gifski] download_and_install start, app_data_dir={}",
        app_data_dir.display()
    );
    let target = target_triple()?;
    let url = download_url(target);
    eprintln!("[gifski] target={} url={}", target, url);
    let bin_dir = app_data_dir.join("bin");
    std::fs::create_dir_all(&bin_dir).map_err(|e| {
        eprintln!("[gifski] create bin_dir failed: {}", e);
        format!("Could not create the directory: {}", e)
    })?;
    eprintln!("[gifski] bin_dir={}", bin_dir.display());

    let resp = ureq::get(&url).call().map_err(|e| {
        eprintln!("[gifski] HTTP request failed: {:?}", e);
        "Could not download the component".to_string()
    })?;
    eprintln!("[gifski] HTTP {} {}", resp.status(), url);
    let total: u64 = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    eprintln!("[gifski] content-length={} bytes", total);

    let tmp_path = bin_dir.join(format!("{}.download.tmp", gifski_filename()));
    let mut reader = resp.into_body().into_reader();
    let mut buffer = Vec::with_capacity(if total > 0 { total as usize } else { 1_024_000 });
    {
        let mut file = std::fs::File::create(&tmp_path).map_err(|e| {
            eprintln!("[gifski] create tmp_path failed: {}", e);
            format!("Could not create a temporary file: {}", e)
        })?;
        let mut chunk = vec![0u8; 64 * 1024];
        let mut done: u64 = 0;
        loop {
            let n = reader.read(&mut chunk).map_err(|e| {
                eprintln!("[gifski] stream read failed at {} bytes: {}", done, e);
                "Could not download the component".to_string()
            })?;
            if n == 0 {
                break;
            }
            use std::io::Write;
            file.write_all(&chunk[..n]).map_err(|e| {
                eprintln!("[gifski] write to tmp failed: {}", e);
                format!("Could not write the download: {}", e)
            })?;
            buffer.extend_from_slice(&chunk[..n]);
            done += n as u64;
            emit_progress(done, total);
        }
        eprintln!("[gifski] download complete, {} bytes written", done);
    }

    // SHA-256 archive integrity check — before extraction
    {
        use sha2::{Digest, Sha256};
        let hash = Sha256::digest(&buffer);
        let hex: String = hash.iter().map(|b| format!("{:02x}", b)).collect();
        let expected = expected_sha256(target)
            .ok_or_else(|| format!("No known checksum for platform {}", target))?;
        if hex != expected {
            eprintln!(
                "[gifski] SHA-256 mismatch: expected={} got={}",
                expected, hex
            );
            let _ = std::fs::remove_file(&tmp_path);
            return Err("The download is corrupted or was tampered with".to_string());
        }
        eprintln!("[gifski] SHA-256 OK: {}", hex);
    }

    let unverified = if target.contains("windows") {
        eprintln!("[gifski] extracting .zip");
        extract_zip(&buffer, &bin_dir)?
    } else {
        eprintln!("[gifski] extracting .tar.gz");
        extract_tar_gz(&buffer, &bin_dir)?
    };
    eprintln!("[gifski] extracted to {}", unverified.display());
    let _ = std::fs::remove_file(&tmp_path);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&unverified, perms).map_err(|e| {
            eprintln!("[gifski] chmod failed: {}", e);
            format!("Could not mark the binary as executable: {}", e)
        })?;
        eprintln!("[gifski] chmod 755 OK");
    }

    match gifski_installed_version(&unverified) {
        Ok(v) if v == GIFSKI_VERSION => {
            eprintln!("[gifski] verify OK: installed version = {}", v);
        }
        Ok(v) => {
            eprintln!(
                "[gifski] verify FAIL: expected {}, got {}",
                GIFSKI_VERSION, v
            );
            let _ = std::fs::remove_file(&unverified);
            return Err("The installation failed".to_string());
        }
        Err(e) => {
            eprintln!("[gifski] verify FAIL: {}", e);
            let _ = std::fs::remove_file(&unverified);
            return Err("The installation failed".to_string());
        }
    }

    let final_path = bin_dir.join(gifski_filename());
    eprintln!(
        "[gifski] rename {} → {}",
        unverified.display(),
        final_path.display()
    );
    std::fs::rename(&unverified, &final_path)
        .map_err(|e| format!("Could not install the binary: {}", e))?;
    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Serialize env-var tests to avoid races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn gifski_path_env_var_hit() {
        let _g = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("gifski-fake");
        std::fs::write(&fake, b"").unwrap();
        let prev = std::env::var("REVAULT_GIFSKI_PATH").ok();
        std::env::set_var("REVAULT_GIFSKI_PATH", &fake);
        let got = gifski_binary_path(dir.path()).unwrap();
        assert_eq!(got, fake);
        match prev {
            Some(v) => std::env::set_var("REVAULT_GIFSKI_PATH", v),
            None => std::env::remove_var("REVAULT_GIFSKI_PATH"),
        }
    }

    #[test]
    fn gifski_path_env_var_missing_file_errors() {
        let _g = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let prev = std::env::var("REVAULT_GIFSKI_PATH").ok();
        std::env::set_var("REVAULT_GIFSKI_PATH", "/definitely/not/a/file/xyz");
        let err = gifski_binary_path(dir.path()).unwrap_err();
        assert!(err.contains("REVAULT_GIFSKI_PATH"));
        match prev {
            Some(v) => std::env::set_var("REVAULT_GIFSKI_PATH", v),
            None => std::env::remove_var("REVAULT_GIFSKI_PATH"),
        }
    }

    #[test]
    fn gifski_path_falls_back_to_app_data() {
        let _g = ENV_LOCK.lock().unwrap();
        let prev = std::env::var("REVAULT_GIFSKI_PATH").ok();
        std::env::remove_var("REVAULT_GIFSKI_PATH");
        let dir = tempfile::tempdir().unwrap();
        let bin_dir = dir.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let target = bin_dir.join(gifski_filename());
        std::fs::write(&target, b"").unwrap();
        let got = gifski_binary_path(dir.path()).unwrap();
        assert_eq!(got, target);
        if let Some(v) = prev {
            std::env::set_var("REVAULT_GIFSKI_PATH", v);
        }
    }

    #[test]
    fn gifski_path_errors_when_nothing_exists() {
        let _g = ENV_LOCK.lock().unwrap();
        let prev = std::env::var("REVAULT_GIFSKI_PATH").ok();
        std::env::remove_var("REVAULT_GIFSKI_PATH");
        let dir = tempfile::tempdir().unwrap();
        let err = gifski_binary_path(dir.path()).unwrap_err();
        assert!(err.contains("not found"));
        if let Some(v) = prev {
            std::env::set_var("REVAULT_GIFSKI_PATH", v);
        }
    }

    #[test]
    fn expected_sha256_covers_all_known_targets() {
        for target in [
            "aarch64-apple-darwin",
            "x86_64-apple-darwin",
            "x86_64-pc-windows-msvc",
            "x86_64-unknown-linux-gnu",
        ] {
            assert!(
                expected_sha256(target).is_some(),
                "missing hash for {}",
                target
            );
        }
        assert!(expected_sha256("unknown-target").is_none());
    }

    #[test]
    fn download_url_formats_correctly_for_unix_targets() {
        let url = download_url("aarch64-apple-darwin");
        assert_eq!(
            url,
            format!(
                "{}/gifski-v{}/gifski-{}-aarch64-apple-darwin.tar.gz",
                GIFSKI_RELEASE_BASE, GIFSKI_VERSION, GIFSKI_VERSION
            )
        );
        let url = download_url("x86_64-unknown-linux-gnu");
        assert!(url.ends_with("-x86_64-unknown-linux-gnu.tar.gz"));
    }

    #[test]
    fn download_url_uses_zip_for_windows() {
        let url = download_url("x86_64-pc-windows-msvc");
        assert!(url.ends_with("-x86_64-pc-windows-msvc.zip"));
    }

    #[test]
    fn gifski_installed_version_parses_stdout() {
        // Use a shell stub: create a script that prints "gifski 1.34.0".
        #[cfg(unix)]
        {
            let dir = tempfile::tempdir().unwrap();
            let stub = dir.path().join("stub.sh");
            std::fs::write(&stub, "#!/bin/sh\necho 'gifski 1.34.0'\n").unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
            let v = gifski_installed_version(&stub).unwrap();
            assert_eq!(v, "1.34.0");
        }
    }

    #[test]
    fn gifski_installed_version_errors_on_bad_output() {
        #[cfg(unix)]
        {
            let dir = tempfile::tempdir().unwrap();
            let stub = dir.path().join("stub.sh");
            std::fs::write(&stub, "#!/bin/sh\necho 'not gifski at all'\n").unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(gifski_installed_version(&stub).is_err());
        }
    }

    #[test]
    fn check_gifski_returns_false_when_missing() {
        let _g = ENV_LOCK.lock().unwrap();
        let prev = std::env::var("REVAULT_GIFSKI_PATH").ok();
        std::env::remove_var("REVAULT_GIFSKI_PATH");
        let dir = tempfile::tempdir().unwrap();
        assert!(!check_gifski(dir.path()).unwrap());
        if let Some(v) = prev {
            std::env::set_var("REVAULT_GIFSKI_PATH", v);
        }
    }

    #[test]
    fn check_gifski_true_when_version_matches() {
        #[cfg(unix)]
        {
            let _g = ENV_LOCK.lock().unwrap();
            let prev = std::env::var("REVAULT_GIFSKI_PATH").ok();
            std::env::remove_var("REVAULT_GIFSKI_PATH");
            let dir = tempfile::tempdir().unwrap();
            let bin_dir = dir.path().join("bin");
            std::fs::create_dir_all(&bin_dir).unwrap();
            let target = bin_dir.join(gifski_filename());
            std::fs::write(
                &target,
                format!("#!/bin/sh\necho 'gifski {}'\n", GIFSKI_VERSION),
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(check_gifski(dir.path()).unwrap());
            if let Some(v) = prev {
                std::env::set_var("REVAULT_GIFSKI_PATH", v);
            }
        }
    }

    #[test]
    fn check_gifski_false_when_version_mismatch() {
        #[cfg(unix)]
        {
            let _g = ENV_LOCK.lock().unwrap();
            let prev = std::env::var("REVAULT_GIFSKI_PATH").ok();
            std::env::remove_var("REVAULT_GIFSKI_PATH");
            let dir = tempfile::tempdir().unwrap();
            let bin_dir = dir.path().join("bin");
            std::fs::create_dir_all(&bin_dir).unwrap();
            let target = bin_dir.join(gifski_filename());
            std::fs::write(&target, "#!/bin/sh\necho 'gifski 0.0.0'\n").unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(!check_gifski(dir.path()).unwrap());
            if let Some(v) = prev {
                std::env::set_var("REVAULT_GIFSKI_PATH", v);
            }
        }
    }
}
