pub mod ffmpeg;
pub mod gifski;
pub mod ocr_models;

use sha2::{Digest, Sha256};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::time::{Duration, Instant};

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

/// Longest silence while connecting or receiving before the server counts as gone.
/// ureq waits for ever by default.
const NO_ANSWER: Duration = Duration::from_secs(30);
const ATTEMPTS: u64 = 3;
/// How often a wait looks at the cancel flag.
const CANCEL_CHECK: Duration = Duration::from_millis(100);

/// The one download path for every pinned tool (FFmpeg, gifski, OCR models):
/// reads `url` into memory, refusing more than `max_bytes`, stops as soon as
/// `cancelled` is set, and only returns bytes whose SHA-256 is `sha256`.
/// `progress(received, content_length)` gets 0 for an unknown length.
/// A connection that fails, is cut or goes silent is tried again from the first
/// byte; anything the server did answer (an HTTP error, a wrong hash) is final.
pub(crate) fn fetch_verified(
    url: &str,
    sha256: &str,
    max_bytes: u64,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<Vec<u8>, crate::Error> {
    use ureq::Error::{ConnectionFailed, HostNotFound, Io, Timeout};
    let mut attempt = 1;
    loop {
        match fetch(url, max_bytes, cancelled, &mut progress) {
            Ok(Some(bytes)) => {
                check_sha256(&bytes, sha256)?;
                return Ok(bytes);
            }
            Ok(None) => return Err(crate::Error::Cancelled),
            Err(_) if cancelled.load(Ordering::SeqCst) => return Err(crate::Error::Cancelled),
            Err(Io(_) | Timeout(_) | HostNotFound | ConnectionFailed) if attempt < ATTEMPTS => {
                let failed = Instant::now();
                while failed.elapsed() < Duration::from_secs(attempt) {
                    if cancelled.load(Ordering::SeqCst) {
                        return Err(crate::Error::Cancelled);
                    }
                    std::thread::sleep(CANCEL_CHECK);
                }
                attempt += 1;
            }
            Err(e) => return Err(format!("Download failed: {e}").into()),
        }
    }
}

/// One attempt; `None` when cancelled.
fn fetch(
    url: &str,
    max_bytes: u64,
    cancelled: &AtomicBool,
    progress: &mut impl FnMut(u64, u64),
) -> Result<Option<Vec<u8>>, ureq::Error> {
    if cancelled.load(Ordering::SeqCst) {
        return Ok(None);
    }
    // On a thread of its own, because nothing can interrupt a connection being opened or a read.
    // After a cancel it is left behind, and ends at its next chunk or at its time limit.
    let (chunks, received) = sync_channel(1);
    let url = url.to_owned();
    std::thread::spawn(move || {
        if let Err(e) = receive(&url, max_bytes, |chunk| chunks.send(Ok(chunk)).is_ok()) {
            let _ = chunks.send(Err(e));
        }
    });
    let mut bytes = Vec::new();
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Ok(None);
        }
        match received.recv_timeout(CANCEL_CHECK) {
            Ok(chunk) => {
                let (chunk, total) = chunk?;
                bytes.extend_from_slice(&chunk);
                progress(bytes.len() as u64, total);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(Some(bytes)),
        }
    }
}

/// Hands every chunk of `url`, with the content length, to `wanted` until it says no.
fn receive(
    url: &str,
    max_bytes: u64,
    wanted: impl Fn((Vec<u8>, u64)) -> bool,
) -> Result<(), ureq::Error> {
    let resp = ureq::get(url)
        .config()
        .timeout_connect(Some(NO_ANSWER))
        .timeout_per_read(Some(NO_ANSWER))
        .build()
        .call()?;
    let total = resp.body().content_length().unwrap_or(0);
    let mut reader = resp
        .into_body()
        .into_with_config()
        .limit(max_bytes)
        .reader();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk)?;
        if n == 0 || !wanted((chunk[..n].to_vec(), total)) {
            return Ok(());
        }
    }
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

    /// Answers one connection with each of `answers` on a local port, then refuses the rest.
    fn serve(answers: Vec<Vec<u8>>) -> String {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for answer in answers {
                let (mut conn, _) = listener.accept().unwrap();
                let mut req = [0u8; 1024];
                let _ = conn.read(&mut req);
                let _ = conn.write_all(&answer);
            }
        });
        format!("http://{addr}/tool.tar.gz")
    }

    fn ok(body: &[u8]) -> Vec<u8> {
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
        [head.as_bytes(), body].concat()
    }

    #[test]
    fn fetch_refuses_a_body_over_the_limit() {
        let body = vec![7u8; 4096];
        let hash = sha256_hex(&body);
        let never = AtomicBool::new(false);
        let err = fetch_verified(&serve(vec![ok(&body)]), &hash, 1024, &never, |_, _| {});
        assert!(
            matches!(&err, Err(crate::Error::Failed(m)) if m.contains("larger than")),
            "{err:?}"
        );
        let got = fetch_verified(&serve(vec![ok(&body)]), &hash, 4096, &never, |_, _| {});
        assert_eq!(got.unwrap(), body);
    }

    #[test]
    fn a_cut_download_starts_again_and_its_progress_too() {
        let body = vec![7u8; 4096];
        let cut = ok(&body)[..1000].to_vec();
        let mut seen = Vec::new();
        let got = fetch_verified(
            &serve(vec![vec![], cut, ok(&body)]),
            &sha256_hex(&body),
            4096,
            &AtomicBool::new(false),
            |received, total| seen.push((received, total)),
        );
        assert_eq!(got.unwrap(), body);
        assert!(seen[0].0 < 1000, "{seen:?}");
        assert_eq!(seen.last(), Some(&(4096, 4096)), "{seen:?}");
    }

    /// A second attempt would find the port closed and say so.
    #[test]
    fn an_answer_from_the_server_is_not_asked_for_again() {
        let never = AtomicBool::new(false);
        let missing = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec();
        for (answer, says) in [(ok(b"not ours"), "tampered with"), (missing, "404")] {
            let err = fetch_verified(&serve(vec![answer]), "0", 4096, &never, |_, _| {});
            assert!(
                matches!(&err, Err(crate::Error::Failed(m)) if m.contains(says)),
                "{says}: {err:?}"
            );
        }
    }

    /// Every wait of a download, on a server that never sends the rest.
    #[test]
    fn cancel_ends_a_silent_download_at_once() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let silent = format!("http://{}/tool", listener.local_addr().unwrap());
        // Nobody listens here: the attempts fail at once, and the cancel lands in the pause.
        let refused = serve(vec![]);
        for url in [silent, refused] {
            let cancelled = AtomicBool::new(false);
            let start = Instant::now();
            let got = std::thread::scope(|s| {
                s.spawn(|| {
                    std::thread::sleep(Duration::from_millis(300));
                    cancelled.store(true, Ordering::SeqCst);
                });
                fetch_verified(&url, "0", 4096, &cancelled, |_, _| {})
            });
            assert_eq!(got.unwrap_err(), crate::Error::Cancelled, "{url}");
            assert!(start.elapsed() < Duration::from_secs(1), "{url}");
        }
    }

    #[test]
    fn a_slow_download_that_keeps_coming_is_not_cut() {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/tool", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            // Once only: a second attempt would find the port closed.
            let (mut conn, _) = listener.accept().unwrap();
            drop(listener);
            let _ = conn.read(&mut [0u8; 1024]);
            for part in ["HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n", "sl", "ow"] {
                std::thread::sleep(CANCEL_CHECK * 3);
                let _ = conn.write_all(part.as_bytes());
            }
        });
        let never = AtomicBool::new(false);
        let got = fetch_verified(&url, &sha256_hex(b"slow"), 4096, &never, |_, _| {});
        assert_eq!(got.unwrap(), b"slow");
    }
}
