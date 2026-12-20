//! `revault mcp --allow <folder>…`: ReVault's tools for MCP-compatible assistants,
//! over stdio. A thin adapter over `revault-core`, like the Tauri commands. Every
//! path is confined to the allowed folders by `revault_core::paths::confine`, and
//! no tool deletes or overwrites a file: deleting goes through the app.
//!
//! Layout: `server` (state, job runner, the MCP handler every result passes through),
//! `jail` (the allowed folders), `sanitize` (what the assistant may read), `tools/`
//! (one module per tool family) and `prompts`.

mod jail;
mod prompts;
mod sanitize;
mod server;
mod tools;

pub use server::ReVault;

use revault_core::paths;
use rmcp::ServiceExt;
use std::ffi::OsString;
use std::path::PathBuf;

const USAGE: &str = "usage: revault mcp --allow <folder> [--allow <folder>...]";

/// Runs the server on stdin/stdout until the host closes it. Logs go to stderr only:
/// stdout carries the protocol. `version` is the app's, reported to the host.
pub fn main(args: &[OsString], version: &'static str) -> i32 {
    let result = parse_allow(args).and_then(|roots| {
        let app = std::env::current_exe().map_err(|e| e.to_string())?;
        let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        eprintln!(
            "revault mcp: serving on stdio, {} allowed folder(s)",
            roots.len()
        );
        let served = runtime.block_on(async {
            let server = ReVault::new(roots, Some(app), version);
            let service = server
                .serve(rmcp::transport::stdio())
                .await
                .map_err(|e| e.to_string())?;
            service.waiting().await.map_err(|e| e.to_string())?;
            Ok(())
        });
        // A blocked stdin read must not hold the exit.
        runtime.shutdown_background();
        served
    });
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("revault mcp: {e}");
            2
        }
    }
}

fn parse_allow(args: &[OsString]) -> Result<Vec<PathBuf>, String> {
    let mut roots = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg.as_os_str() != "--allow" {
            return Err(format!("unexpected argument {arg:?}; {USAGE}"));
        }
        let dir = args.next().and_then(|d| d.to_str()).ok_or(USAGE)?;
        roots.push(paths::allowed_root(dir).map_err(|e| format!("--allow {dir}: {e}"))?);
    }
    if roots.is_empty() {
        return Err(USAGE.into());
    }
    Ok(roots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parse_allow_needs_folders_and_rejects_other_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let ok = parse_allow(&["--allow".into(), dir.path().into()]).unwrap();
        assert_eq!(ok, vec![fs::canonicalize(dir.path()).unwrap()]);
        assert!(parse_allow(&[]).is_err());
        assert!(parse_allow(&["--allow".into()]).is_err());
        assert!(parse_allow(&["--verbose".into()]).is_err());
        assert!(parse_allow(&["--allow".into(), "relative".into()]).is_err());
    }
}
