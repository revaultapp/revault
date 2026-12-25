//! `revault mcp --allow <folder>…`: ReVault's tools for MCP-compatible assistants,
//! over stdio. A thin adapter over `revault-core`, like the Tauri commands. Every
//! path is confined to the allowed folders by `revault_core::paths::confine`, and
//! no tool deletes or overwrites a file: deleting goes through the app.
//!
//! Layout: `server` (state, job runner, the MCP handler every result passes through),
//! `jail` (the allowed folders), `sanitize` (what the assistant may read), `tools/`
//! (one module per tool family) and `prompts`.

mod engines;
mod jail;
mod plan;
mod prompts;
mod resources;
mod sanitize;
mod server;
mod tools;

pub use server::ReVault;

use revault_core::paths;
use rmcp::ServiceExt;
use std::ffi::OsString;
use std::path::PathBuf;

const USAGE: &str =
    "usage: revault mcp --allow <folder>... [--allow <folder>...] [--read-only] [--log <file>]";

#[derive(Debug, Default)]
struct Args {
    roots: Vec<PathBuf>,
    read_only: bool,
    log: Option<PathBuf>,
}

/// Runs the server on stdin/stdout until the host closes it. Logs go to stderr only:
/// stdout carries the protocol. `version` is the app's, reported to the host.
pub fn main(args: &[OsString], version: &'static str) -> i32 {
    let result = parse_args(args).and_then(|args| {
        let app = std::env::current_exe().map_err(|e| e.to_string())?;
        let log = args
            .log
            .as_ref()
            .map(|path| {
                // Append only: an existing log is never truncated.
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .map_err(|e| format!("--log {}: {e}", path.display()))
            })
            .transpose()?;
        // Read-only writes nothing, not even this.
        if let (false, Some(dir)) = (args.read_only, dirs::data_local_dir()) {
            // The same folder as the app (`app_local_data_dir`), so that each sees the other running.
            paths::join_session(&dir.join("com.revault.desktop"), false);
        }
        let roots = args.roots;
        let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        eprintln!(
            "revault mcp: serving on stdio, {} allowed folder(s){}",
            roots.len(),
            if args.read_only { ", read-only" } else { "" }
        );
        let served = runtime.block_on(async {
            let mut server = ReVault::new(roots, Some(app), version);
            if args.read_only {
                server = server.read_only();
            }
            if let Some(file) = log {
                server = server.log_to(file);
            }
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

fn parse_args(args: &[OsString]) -> Result<Args, String> {
    let root = |dir: &str| paths::allowed_root(dir).map_err(|e| format!("--allow {dir}: {e}"));
    let mut parsed = Args::default();
    // `--allow a b` as well as `--allow a --allow b`: an MCPB bundle expands a list of folders
    // into consecutive arguments after one `--allow`.
    let mut more_folders = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().and_then(|v| v.to_str()).ok_or(USAGE);
        match arg.to_str() {
            Some("--allow") => {
                parsed.roots.push(root(value()?)?);
                more_folders = true;
                continue;
            }
            Some("--read-only") => parsed.read_only = true,
            Some("--log") => parsed.log = Some(PathBuf::from(value()?)),
            Some(dir) if more_folders && !dir.starts_with("--") => {
                parsed.roots.push(root(dir)?);
                continue;
            }
            _ => return Err(format!("unexpected argument {arg:?}; {USAGE}")),
        }
        more_folders = false;
    }
    if parsed.roots.is_empty() {
        return Err(USAGE.into());
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parse_args_needs_folders_and_rejects_other_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let allow = || ["--allow".into(), dir.path().into()];
        let ok = parse_args(&allow()).unwrap();
        assert_eq!(ok.roots, vec![fs::canonicalize(dir.path()).unwrap()]);
        assert!(!ok.read_only && ok.log.is_none());
        let all = [
            &allow()[..],
            &["--read-only".into(), "--log".into(), "a.jsonl".into()],
        ]
        .concat();
        let ok = parse_args(&all).unwrap();
        assert!(ok.read_only && ok.log == Some(PathBuf::from("a.jsonl")));
        assert!(parse_args(&[]).is_err());
        assert!(parse_args(&["--read-only".into()]).is_err(), "no folder");
        assert!(parse_args(&["--allow".into()]).is_err());
        assert!(parse_args(&[&allow()[..], &["--log".into()]].concat()).is_err());
        assert!(parse_args(&["--verbose".into()]).is_err());
        let other = tempfile::tempdir().unwrap();
        let two = [&allow()[..], &[other.path().into()]].concat();
        assert_eq!(parse_args(&two).unwrap().roots.len(), 2, "--allow a b");
        let stray = [&allow()[..], &["--read-only".into(), other.path().into()]].concat();
        assert!(
            parse_args(&stray).is_err(),
            "a folder needs --allow before it"
        );
        assert!(parse_args(&["--allow".into(), "relative".into()]).is_err());
    }
}
