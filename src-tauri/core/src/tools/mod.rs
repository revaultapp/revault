pub mod ffmpeg;
pub mod gifski;
pub mod ocr_models;

use sha2::{Digest, Sha256};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};

/// `Command::new` that opens no console window on Windows: the release app
/// is a GUI-subsystem exe, so a console child (ffprobe, gifski) would flash
/// one. `FfmpegCommand` already does this in its constructor.
pub(crate) fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000); // CREATE_NO_WINDOW
    cmd
}

pub(crate) fn target_triple() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-gnu"),
        ("windows", "x86_64") => Ok("x86_64-pc-windows-msvc"),
        _ => Err("This platform is not supported for GIF export".to_string()),
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn check_sha256(bytes: &[u8], expected: &str) -> Result<(), crate::Error> {
    if sha256_hex(bytes) != expected {
        return Err("The download is corrupted or was tampered with".into());
    }
    Ok(())
}

/// The one download path for every pinned tool (FFmpeg, gifski, OCR models):
/// reads `url` into memory, refusing more than `max_bytes`, stops between
/// chunks when `cancelled` is set, and only returns bytes whose SHA-256 is
/// `sha256`. `progress(received, content_length)` gets 0 for an unknown length.
pub(crate) fn fetch_verified(
    url: &str,
    sha256: &str,
    max_bytes: u64,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<Vec<u8>, crate::Error> {
    if cancelled.load(Ordering::SeqCst) {
        return Err(crate::Error::Cancelled);
    }
    let resp = ureq::get(url)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
    let total = resp.body().content_length().unwrap_or(0);
    let mut reader = resp
        .into_body()
        .into_with_config()
        .limit(max_bytes)
        .reader();
    let mut bytes = Vec::with_capacity(total.min(max_bytes) as usize);
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err(crate::Error::Cancelled);
        }
        let n = reader
            .read(&mut chunk)
            .map_err(|e| format!("Download failed: {e}"))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
        progress(bytes.len() as u64, total);
    }
    check_sha256(&bytes, sha256)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_sha256_accepts_only_the_pinned_hash() {
        let bytes = b"the real archive bytes";
        assert!(check_sha256(bytes, &sha256_hex(bytes)).is_ok());
        let err = check_sha256(bytes, &"0".repeat(64)).unwrap_err();
        assert_eq!(
            err,
            crate::Error::from("The download is corrupted or was tampered with")
        );
    }

    /// Serves `body` once on a local port and returns its URL.
    fn serve_once(body: Vec<u8>) -> String {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            let mut req = [0u8; 1024];
            let _ = conn.read(&mut req);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
            let _ = conn.write_all(head.as_bytes());
            let _ = conn.write_all(&body);
        });
        format!("http://{addr}/tool.tar.gz")
    }

    #[test]
    fn fetch_refuses_a_body_over_the_limit() {
        let body = vec![7u8; 4096];
        let hash = sha256_hex(&body);
        let never = AtomicBool::new(false);
        let err = fetch_verified(&serve_once(body.clone()), &hash, 1024, &never, |_, _| {});
        assert!(
            matches!(&err, Err(crate::Error::Failed(m)) if m.contains("Download failed")),
            "{err:?}"
        );
        let got = fetch_verified(&serve_once(body.clone()), &hash, 4096, &never, |_, _| {});
        assert_eq!(got.unwrap(), body);
    }
}
