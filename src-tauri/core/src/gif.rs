use ffmpeg_sidecar::command::FfmpegCommand;
use ffmpeg_sidecar::event::FfmpegEvent;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::paths::{
    first_available_path, install_temp_output, temporary_output_path, validate_input_path,
};
use crate::tools::ffmpeg::{get_ffmpeg_path, parse_time_to_secs, wait_ffmpeg};
use crate::tools::gifski::gifski_binary_path;
use crate::video::probe_video_stats;

const MAX_RANGE_SEC: f32 = 15.0;

const ALLOWED_FPS: [u32; 3] = [10, 15, 24];

const ALLOWED_WIDTH: [u32; 5] = [320, 480, 640, 720, 1080];

#[derive(Debug, Serialize)]
pub struct GifResult {
    pub output_path: String,
    pub size_bytes: u64,
    pub duration_sec: f32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GifOptions {
    pub start_sec: f32,
    pub end_sec: f32,
    pub fps: u32,
    pub width: u32,
    pub quality: u8,
}

impl GifOptions {
    pub fn validate(&self) -> Result<(), String> {
        if !ALLOWED_FPS.contains(&self.fps) {
            return Err(format!(
                "invalid fps {}: allowed {:?}",
                self.fps, ALLOWED_FPS
            ));
        }
        if !ALLOWED_WIDTH.contains(&self.width) {
            return Err(format!(
                "invalid width {}: allowed {:?}",
                self.width, ALLOWED_WIDTH
            ));
        }
        if self.quality < 1 || self.quality > 100 {
            return Err(format!("invalid quality {}: must be 1-100", self.quality));
        }
        if !(self.start_sec.is_finite() && self.end_sec.is_finite()) {
            return Err("start/end must be finite".to_string());
        }
        if self.start_sec < 0.0 {
            return Err("start_sec must be >= 0".to_string());
        }
        if self.end_sec <= self.start_sec {
            return Err("end_sec must be > start_sec".to_string());
        }
        if self.end_sec - self.start_sec > MAX_RANGE_SEC {
            return Err(format!("range exceeds {} second cap", MAX_RANGE_SEC as u32));
        }
        Ok(())
    }
}

#[cfg(test)]
fn resolve_gif_output_path(input_path: &str, output_dir: Option<&str>) -> Result<String, String> {
    let path = Path::new(input_path);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Invalid filename")?;
    let dir = match output_dir {
        Some(d) => crate::paths::validate_output_dir(d)?,
        None => path.parent().ok_or("No parent directory")?.to_path_buf(),
    };
    let mut reserved = std::collections::HashSet::new();
    let output = first_available_path(&dir.join(format!("{}_gif.gif", stem)), &mut reserved);
    output
        .to_str()
        .map(|s| s.to_string())
        .ok_or("Invalid path".to_string())
}

fn validate_gif_output_path(output_path: &str) -> Result<PathBuf, String> {
    let requested = Path::new(output_path);
    if requested
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| !e.eq_ignore_ascii_case("gif"))
        .unwrap_or(true)
    {
        return Err("GIF output path must end in .gif".to_string());
    }

    let filename = requested
        .file_name()
        .ok_or_else(|| "Invalid GIF output filename".to_string())?;
    let parent = requested
        .parent()
        .ok_or_else(|| "GIF output path has no parent directory".to_string())?;
    let parent = std::fs::canonicalize(parent)
        .map_err(|e| format!("Invalid GIF output directory '{}': {}", parent.display(), e))?;
    if !parent.is_dir() {
        return Err(format!(
            "GIF output parent is not a directory: {}",
            parent.display()
        ));
    }

    let mut reserved = std::collections::HashSet::new();
    Ok(first_available_path(&parent.join(filename), &mut reserved))
}

/// Heuristic only — for UI preview before encoding. Assumes ~50KB/frame at
/// default resolutions/quality. Real output varies ±50% based on content entropy.
pub fn estimate_gif_size(opts: &GifOptions) -> u64 {
    let duration = (opts.end_sec - opts.start_sec).max(0.0);
    let frames = (duration * opts.fps as f32) as u64;
    let width_factor = opts.width as f32 / 480.0;
    let quality_factor = opts.quality as f32 / 85.0;
    let per_frame = (50_000.0 * width_factor * quality_factor) as u64;
    frames * per_frame
}

#[derive(Debug, Clone, Serialize)]
pub struct GifProgress {
    pub percent: f32,
    pub phase: String, // "encoding" | "complete"
}

/// Returns (pre_seek, inner_seek, duration) for hybrid seeking.
/// pre_seek goes BEFORE -i (fast, keyframe-based).
/// inner_seek goes AFTER -i (frame-accurate, decodes only the gap).
/// duration goes after -i as -t.
pub fn build_gif_seek_args(opts: &GifOptions) -> (f32, f32, f32) {
    let pre_seek = (opts.start_sec - 2.0).max(0.0);
    let inner_seek = opts.start_sec - pre_seek; // 0..=2.0
    let duration = opts.end_sec - opts.start_sec;
    (pre_seek, inner_seek, duration)
}

pub fn export_gif(
    app_data_dir: &Path,
    input_path: &str,
    output_path: &str,
    opts: GifOptions,
    cancelled: Arc<AtomicBool>,
    progress_cb: impl Fn(GifProgress) + Send,
) -> Result<GifResult, crate::Error> {
    opts.validate()?;
    validate_input_path(input_path, false)?;
    let output_path = validate_gif_output_path(output_path)?;
    let temp_output = temporary_output_path(&output_path, "GIF output", "gif", "gif")?;
    let gifski = gifski_binary_path(app_data_dir)?;

    // Probe input ONCE — for clip duration (progress denom) + dimensions (output height calc)
    let stats =
        probe_video_stats(input_path).map_err(|e| format!("Cannot read video metadata: {}", e))?;
    let (pre_seek, inner_seek, duration) = build_gif_seek_args(&opts);

    if cancelled.load(Ordering::SeqCst) {
        return Err(crate::Error::Cancelled);
    }

    let filter = format!("fps={},scale={}:-1:flags=lanczos", opts.fps, opts.width);
    let mut ff = FfmpegCommand::new_with_path(get_ffmpeg_path());
    ff.arg("-fflags")
        .arg("+genpts")
        .arg("-ss")
        .arg(format!("{}", pre_seek))
        .input(input_path)
        .arg("-ss")
        .arg(format!("{}", inner_seek))
        .arg("-t")
        .arg(format!("{}", duration))
        .arg("-vf")
        .arg(&filter)
        .arg("-f")
        .arg("yuv4mpegpipe")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .pipe_stdout();

    let mut child = ff.spawn().map_err(|e| format!("ffmpeg spawn: {}", e))?;

    // CRITICAL: take_stdout BEFORE child.iter() — iter constructor consumes stdout otherwise
    let stdout = child
        .take_stdout()
        .ok_or_else(|| "could not access ffmpeg stdout pipe".to_string())?;

    // Spawn gifski BEFORE the event loop — otherwise ffmpeg deadlocks on full pipe buffer
    let mut gifski_child = std::process::Command::new(&gifski)
        .arg("--fps")
        .arg(opts.fps.to_string())
        .arg("--width")
        .arg(opts.width.to_string())
        .arg("--quality")
        .arg(opts.quality.to_string())
        .arg("-o")
        .arg(&temp_output)
        .arg("-")
        .stdin(Stdio::from(stdout))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("gifski spawn: {}", e))?;

    let mut ffmpeg_errors: Vec<String> = Vec::new();
    let mut iter_err: Option<crate::Error> = None;

    // An iter() failure must not return early: both children still need reaping.
    let events = match child.iter() {
        Ok(events) => Some(events),
        Err(e) => {
            let _ = gifski_child.kill();
            let _ = child.kill();
            iter_err = Some(e.to_string().into());
            None
        }
    };

    'event_loop: for event in events.into_iter().flatten() {
        match event {
            FfmpegEvent::Progress(p) => {
                let current_secs = parse_time_to_secs(&p.time).unwrap_or(0.0);
                let percent = if duration > 0.0 {
                    ((current_secs / duration as f64) * 95.0).min(95.0) as f32
                } else {
                    0.0
                };
                progress_cb(GifProgress {
                    percent,
                    phase: "encoding".to_string(),
                });
            }
            FfmpegEvent::Log(level, msg) => {
                use ffmpeg_sidecar::event::LogLevel;
                if matches!(level, LogLevel::Fatal | LogLevel::Error) {
                    ffmpeg_errors.push(msg);
                }
            }
            _ => {}
        }
        if cancelled.load(Ordering::SeqCst) {
            // Kill gifski FIRST → ffmpeg gets EPIPE → exits on its own
            let _ = gifski_child.kill();
            let _ = child.kill();
            iter_err = Some(crate::Error::Cancelled);
            break 'event_loop;
        }
    }

    // Wait gifski FIRST (drains last frames + writes file). Reverse order deadlocks.
    let gifski_out = gifski_child.wait_with_output();
    let ffmpeg_exit = wait_ffmpeg(&mut child);

    let result = (|| {
        if let Some(e) = iter_err {
            return Err(e);
        }
        if !ffmpeg_errors.is_empty() {
            return Err(format!("ffmpeg failed: {}", ffmpeg_errors.join("; ")).into());
        }
        let gifski_out = gifski_out.map_err(|e| format!("gifski wait: {}", e))?;
        if !gifski_out.status.success() {
            let stderr = String::from_utf8_lossy(&gifski_out.stderr);
            return Err(format!("gifski failed: {}", stderr).into());
        }
        Ok(ffmpeg_exit.map_err(|e| format!("ffmpeg failed: {e}"))?)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&temp_output);
        return Err(e);
    }

    progress_cb(GifProgress {
        percent: 100.0,
        phase: "complete".to_string(),
    });

    let size_bytes = std::fs::metadata(&temp_output)
        .map(|m| m.len())
        .map_err(|e| format!("gifski produced no output: {}", e))?;

    install_temp_output(&temp_output, &output_path, "GIF")?;

    // Compute output height deterministically — avoids post-encode probe
    let output_height: u32 = if stats.width > 0 {
        let h = (opts.width as u64 * stats.height as u64) / stats.width as u64;
        ((h + 1) & !1) as u32 // round to even
    } else {
        0
    };

    Ok(GifResult {
        output_path: output_path.to_string_lossy().to_string(),
        size_bytes,
        duration_sec: duration,
        width: opts.width,
        height: output_height,
        fps: opts.fps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_opts() -> GifOptions {
        GifOptions {
            start_sec: 0.0,
            end_sec: 3.0,
            fps: 15,
            width: 480,
            quality: 85,
        }
    }

    #[test]
    fn resolve_gif_output_path_default_dir() {
        let result = resolve_gif_output_path("/tmp/clip.mp4", None).unwrap();
        let expected = Path::new("/tmp")
            .join("clip_gif.gif")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);
    }

    #[test]
    fn resolve_gif_output_path_with_output_dir() {
        let dir = tempfile::tempdir().unwrap();
        let dir_str = dir.path().to_str().unwrap();
        let result = resolve_gif_output_path("/tmp/clip.mov", Some(dir_str)).unwrap();
        let expected = std::fs::canonicalize(dir.path())
            .unwrap()
            .join("clip_gif.gif")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);
    }

    #[test]
    fn resolve_gif_output_path_does_not_clobber_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("clip_gif.gif");
        std::fs::write(&existing, b"old").unwrap();

        let result =
            resolve_gif_output_path("/tmp/clip.mov", Some(dir.path().to_str().unwrap())).unwrap();
        let expected = std::fs::canonicalize(dir.path())
            .unwrap()
            .join("clip_gif_2.gif")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);
        assert_eq!(std::fs::read(&existing).unwrap(), b"old");
    }

    #[test]
    fn validate_gif_output_path_rejects_non_gif_and_missing_parent() {
        let dir = tempfile::tempdir().unwrap();
        let not_gif = dir.path().join("clip.png");
        let err = validate_gif_output_path(not_gif.to_str().unwrap()).unwrap_err();
        assert!(err.contains(".gif"));

        let missing_parent = dir.path().join("missing").join("clip.gif");
        let err = validate_gif_output_path(missing_parent.to_str().unwrap()).unwrap_err();
        assert!(err.contains("Invalid GIF output directory"));
    }

    #[test]
    fn install_temp_output_refuses_existing_final() {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join(".clip.revault-tmp.gif");
        let final_path = dir.path().join("clip.gif");
        std::fs::write(&temp, b"new").unwrap();
        std::fs::write(&final_path, b"old").unwrap();

        let err = install_temp_output(&temp, &final_path, "GIF").unwrap_err();
        assert!(err.contains("refusing to overwrite"));
        assert_eq!(std::fs::read(&final_path).unwrap(), b"old");
        assert!(!temp.exists());
    }

    #[test]
    fn install_temp_output_moves_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join(".clip.revault-tmp.gif");
        let final_path = dir.path().join("clip.gif");
        std::fs::write(&temp, b"new").unwrap();

        install_temp_output(&temp, &final_path, "GIF").unwrap();

        assert_eq!(std::fs::read(&final_path).unwrap(), b"new");
        assert!(!temp.exists());
    }

    #[test]
    fn resolve_gif_output_path_rejects_missing_dir() {
        let err = resolve_gif_output_path("/tmp/clip.mp4", Some("/nonexistent/xyz")).unwrap_err();
        assert!(err.contains("Invalid output dir"), "got: {}", err);
    }

    #[test]
    fn gif_result_serializes_expected_fields() {
        let r = GifResult {
            output_path: "/tmp/clip.gif".to_string(),
            size_bytes: 1234,
            duration_sec: 3.5,
            width: 480,
            height: 270,
            fps: 15,
        };
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["output_path"], "/tmp/clip.gif");
        assert_eq!(json["size_bytes"], 1234);
        assert_eq!(json["duration_sec"], 3.5);
        assert_eq!(json["width"], 480);
        assert_eq!(json["height"], 270);
        assert_eq!(json["fps"], 15);
    }

    #[test]
    fn estimate_gif_size_returns_positive_for_valid_opts() {
        let size = estimate_gif_size(&base_opts());
        assert!(size > 0, "expected >0, got {}", size);
    }

    #[test]
    fn estimate_gif_size_scales_with_duration_and_width() {
        let small = estimate_gif_size(&GifOptions {
            end_sec: 2.0,
            width: 320,
            ..base_opts()
        });
        let large = estimate_gif_size(&GifOptions {
            end_sec: 10.0,
            width: 720,
            ..base_opts()
        });
        assert!(small > 0);
        assert!(
            large > small * 4,
            "expected large >> small, got {} vs {}",
            large,
            small
        );
    }

    #[test]
    fn validate_rejects_bad_fps() {
        let err = GifOptions {
            fps: 30,
            ..base_opts()
        }
        .validate()
        .unwrap_err();
        assert!(err.contains("fps"));
    }

    #[test]
    fn validate_rejects_bad_width() {
        let err = GifOptions {
            width: 500,
            ..base_opts()
        }
        .validate()
        .unwrap_err();
        assert!(err.contains("width"));
    }

    #[test]
    fn validate_rejects_bad_quality() {
        assert!(GifOptions {
            quality: 0,
            ..base_opts()
        }
        .validate()
        .is_err());
        assert!(GifOptions {
            quality: 101,
            ..base_opts()
        }
        .validate()
        .is_err());
    }

    #[test]
    fn validate_rejects_inverted_range() {
        let err = GifOptions {
            start_sec: 5.0,
            end_sec: 5.0,
            ..base_opts()
        }
        .validate()
        .unwrap_err();
        assert!(err.contains("end_sec"));
    }

    #[test]
    fn build_gif_seek_args_zero_start() {
        let opts = GifOptions {
            start_sec: 0.0,
            end_sec: 3.0,
            ..base_opts()
        };
        let (pre, inner, dur) = build_gif_seek_args(&opts);
        assert!((pre - 0.0).abs() < 1e-6);
        assert!((inner - 0.0).abs() < 1e-6);
        assert!((dur - 3.0).abs() < 1e-6);
    }

    #[test]
    fn build_gif_seek_args_under_two_seconds() {
        let opts = GifOptions {
            start_sec: 1.0,
            end_sec: 4.0,
            ..base_opts()
        };
        let (pre, inner, dur) = build_gif_seek_args(&opts);
        assert!((pre - 0.0).abs() < 1e-6);
        assert!((inner - 1.0).abs() < 1e-6);
        assert!((dur - 3.0).abs() < 1e-6);
    }

    #[test]
    fn build_gif_seek_args_far_into_clip() {
        let opts = GifOptions {
            start_sec: 10.0,
            end_sec: 13.0,
            ..base_opts()
        };
        let (pre, inner, dur) = build_gif_seek_args(&opts);
        assert!((pre - 8.0).abs() < 1e-6);
        assert!((inner - 2.0).abs() < 1e-6);
        assert!((dur - 3.0).abs() < 1e-6);
    }

    #[test]
    fn build_gif_seek_args_fractional_start() {
        let opts = GifOptions {
            start_sec: 2.5,
            end_sec: 5.5,
            ..base_opts()
        };
        let (pre, inner, dur) = build_gif_seek_args(&opts);
        assert!((pre - 0.5).abs() < 1e-6);
        assert!((inner - 2.0).abs() < 1e-6);
        assert!((dur - 3.0).abs() < 1e-6);
    }

    #[test]
    fn validate_rejects_over_cap() {
        let err = GifOptions {
            start_sec: 0.0,
            end_sec: 20.0,
            ..base_opts()
        }
        .validate()
        .unwrap_err();
        assert!(err.contains("cap"));
    }
}
