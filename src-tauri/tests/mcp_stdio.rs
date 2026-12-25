//! Starts the real `revault` executable the way an assistant does, `revault mcp
//! --allow <dir>` with piped stdin/stdout, and checks it answers JSON-RPC. No window:
//! `main.rs` routes `mcp` away before Tauri starts.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

#[test]
fn mcp_answers_initialize_and_tools_list_over_pipes() {
    let dir = tempfile::tempdir().unwrap();
    // Not this machine's own app data folder, except on Windows, where no variable moves it.
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("Library/Application Support");
    let exe = as_installed(Path::new(env!("CARGO_BIN_EXE_revault")));
    let mut child = Command::new(&exe)
        .args(["mcp", "--allow"])
        .arg(dir.path())
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", &data)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    let mut stdin = child.stdin.take().unwrap();
    for message in [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
    ] {
        writeln!(stdin, "{message}").unwrap();
    }
    stdin.flush().unwrap();

    // Read on a thread so a server that never answers fails the test instead of hanging it.
    let (lines, received) = mpsc::channel();
    let stdout = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = lines.send(line);
        }
    });
    let mut reply = || {
        let line = received.recv_timeout(Duration::from_secs(30));
        let line = line.unwrap_or_else(|_| {
            let _ = child.kill();
            panic!("no reply from {}", exe.display())
        });
        serde_json::from_str::<serde_json::Value>(&line).unwrap()
    };
    let init = reply();
    assert_eq!(init["result"]["serverInfo"]["name"], "revault", "{init}");
    let list = reply();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "scan_folder"), "{list}");

    if cfg!(not(windows)) {
        // From this file the app knows that a server may be writing (`paths::join_session`).
        let lock = std::fs::File::open(data.join("com.revault.desktop/running.lock")).unwrap();
        let held = matches!(lock.try_lock(), Err(std::fs::TryLockError::WouldBlock));
        assert!(held, "the server holds its lock");
    }

    drop(stdin);
    assert!(
        child.wait().unwrap().success(),
        "the server exits cleanly at EOF"
    );
}

/// Debug builds are console programs; release builds are GUI programs
/// (`windows_subsystem = "windows"` in main.rs), whose stdio exists only when the
/// parent passes handles. Flip the PE subsystem field of a copy, so this test checks
/// what an assistant actually starts from the installer. Same folder, same DLL lookup.
#[cfg(windows)]
fn as_installed(exe: &Path) -> PathBuf {
    let mut bytes = std::fs::read(exe).unwrap();
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    // "PE\0\0" (4) + COFF header (20) + Subsystem's offset in the optional header (68).
    let subsystem = pe + 4 + 20 + 68;
    assert_eq!(
        bytes[subsystem], 3,
        "expected a console-subsystem debug build"
    );
    bytes[subsystem] = 2; // IMAGE_SUBSYSTEM_WINDOWS_GUI
    let copy = exe.with_file_name("revault-gui-subsystem.exe");
    std::fs::write(&copy, bytes).unwrap();
    copy
}

#[cfg(not(windows))]
fn as_installed(exe: &Path) -> PathBuf {
    exe.to_path_buf()
}
