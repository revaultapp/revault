//! Video and PDF page tools through the protocol (their handlers take the request context, for progress
//! and cancellation). Each dry run must name exactly the file the real run then writes.

use revault_mcp::ReVault;
use rmcp::model::CallToolRequestParams;
use rmcp::service::{RoleClient, RunningService};
use rmcp::ServiceExt;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

async fn serve(root: PathBuf) -> RunningService<RoleClient, ()> {
    let (server_io, client_io) = tokio::io::duplex(64 * 1024);
    let server = ReVault::new(vec![root], None, "test");
    tokio::spawn(async move { server.serve(server_io).await.unwrap().waiting().await });
    ().serve(client_io).await.unwrap()
}

async fn call(
    client: &RunningService<RoleClient, ()>,
    tool: &str,
    args: Value,
) -> Result<Value, String> {
    let call = CallToolRequestParams::new(tool.to_owned())
        .with_arguments(args.as_object().unwrap().clone());
    let result = client.call_tool(call).await.map_err(|e| e.to_string())?;
    let text = result.content[0].as_text().unwrap().text.clone();
    match result.is_error {
        Some(true) => Err(text),
        _ => Ok(result.structured_content.unwrap()),
    }
}

#[tokio::test]
async fn gif_options_are_checked_before_any_engine() {
    let dir = tempfile::tempdir().unwrap();
    let root = revault_core::paths::allowed_root(dir.path().to_str().unwrap()).unwrap();
    std::fs::write(root.join("clip.mp4"), b"not a video").unwrap();
    let client = serve(root.clone()).await;
    let args =
        json!({ "path": root.join("clip.mp4"), "start_sec": 0, "end_sec": 30, "dry_run": true });
    let err = call(&client, "export_gif", args).await.unwrap_err();
    assert!(err.contains("15 second"), "{err}");
    client.cancel().await.unwrap();
}

/// Needs ffmpeg, else it returns early (in CI only the `quality` job has it), like the core's video tests.
#[tokio::test]
async fn video_dry_runs_name_what_the_real_runs_write() {
    if !revault_core::tools::ffmpeg::ffmpeg_is_available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = revault_core::paths::allowed_root(dir.path().to_str().unwrap()).unwrap();
    // Lossless FFV1 in Matroska is big, so the MP4 encode is always smaller (a kept
    // original would keep .mkv; the dry run says so in its note).
    let clip = root.join("clip.mkv");
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=duration=1:size=160x120:rate=10",
        ])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=duration=1",
            "-c:v",
            "ffv1",
            "-c:a",
            "aac",
        ])
        .arg(&clip)
        .status()
        .unwrap();
    assert!(made.success());
    std::fs::write(root.join("clip_trimmed.mkv"), b"taken").unwrap();
    let client = serve(root.clone()).await;
    let mut runs = Vec::new();
    for dry_run in [true, false] {
        let common = json!({ "path": clip, "privacy": "full", "dry_run": dry_run });
        let mut names = Vec::new();
        for (tool, extra) in [
            ("compress_video", json!({ "preset": "smallest" })),
            ("trim_video", json!({ "start_sec": 0, "end_sec": 0.5 })),
            ("extract_audio", json!({})),
        ] {
            let mut args = common.clone();
            args.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let out = call(&client, tool, args).await.unwrap();
            assert_eq!(
                out["dry_run"].as_bool().unwrap_or(false),
                dry_run,
                "{tool}: {out}"
            );
            if dry_run && tool == "compress_video" {
                let note = out["note"].as_str().unwrap_or_default();
                assert!(note.contains("clip_compressed.mkv"), "{out}");
            }
            let output = out["output"].as_str().unwrap();
            assert_eq!(Path::new(output).exists(), !dry_run, "{tool}");
            names.push(Path::new(output).file_name().unwrap().to_owned());
        }
        runs.push(names);
    }
    assert_eq!(
        runs[0],
        [
            "clip_compressed.mp4",
            "clip_trimmed_2.mkv",
            "clip_audio.m4a"
        ]
    );
    assert_eq!(runs[0], runs[1]);
    client.cancel().await.unwrap();
}

/// The PDF page tools find pdfium in the app bundle; next to a test binary there is none,
/// and the error says what is missing instead of failing later. Skipped when a dev build
/// points REVAULT_PDFIUM_PATH at a real library.
#[tokio::test]
async fn pdf_page_tools_say_when_the_bundled_engine_is_missing() {
    if std::env::var_os("REVAULT_PDFIUM_PATH").is_some() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = revault_core::paths::allowed_root(dir.path().to_str().unwrap()).unwrap();
    std::fs::write(root.join("doc.pdf"), b"%PDF-1.4").unwrap();
    let client = serve(root.clone()).await;
    let args = json!({ "path": root.join("doc.pdf"), "dry_run": true });
    let err = call(&client, "pdf_to_images", args).await.unwrap_err();
    assert!(err.contains("pdfium"), "{err}");
    client.cancel().await.unwrap();
}
