use ffmpeg_sidecar::command::FfmpegCommand;
use ffmpeg_sidecar::event::FfmpegEvent;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::paths::{install_temp_output, output_path, temporary_output_path, validate_input_path};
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

/// `{stem}_gif.gif` in the validated `output_dir`, or next to the input when
/// `None`; never an existing file (`first_available_path` adds `_2`, `_3`...).
fn resolve_gif_output_path(input_path: &str, output_dir: Option<&str>) -> Result<PathBuf, String> {
    output_path(
        Path::new(input_path),
        output_dir,
        "_gif",
        "gif",
        &mut HashSet::new(),
    )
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
    output_dir: Option<&str>,
    opts: GifOptions,
    cancelled: Arc<AtomicBool>,
    progress_cb: impl Fn(GifProgress) + Send,
) -> Result<GifResult, crate::Error> {
    opts.validate()?;
    validate_input_path(input_path, false)?;
    let output_path = resolve_gif_output_path(input_path, output_dir)?;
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
    let mut gifski_child = crate::tools::command(&gifski)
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
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("gifski spawn: {}", e))?;

    // Read gifski's messages all along: a full pipe would block it for ever.
    let gifski_stderr = gifski_child.stderr.take();
    let gifski_log = std::thread::spawn(move || {
        let mut log = Vec::new();
        if let Some(mut stderr) = gifski_stderr {
            let _ = stderr.read_to_end(&mut log);
        }
        log
    });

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

    for event in events.into_iter().flatten() {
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
            break;
        }
    }

    // Wait gifski FIRST (drains last frames + writes file). Reverse order deadlocks.
    let gifski_status = loop {
        if cancelled.load(Ordering::SeqCst) {
            // Kill gifski FIRST → ffmpeg gets EPIPE → exits on its own
            let _ = gifski_child.kill();
            let _ = child.kill();
            iter_err = Some(crate::Error::Cancelled);
        }
        if let Some(status) = gifski_child.try_wait().transpose() {
            break status;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let ffmpeg_exit = wait_ffmpeg(&mut child, &ffmpeg_errors);

    let result = (|| {
        if let Some(e) = iter_err {
            return Err(e);
        }
        let gifski_status = gifski_status.map_err(|e| format!("gifski wait: {}", e))?;
        if !gifski_status.success() {
            let log = gifski_log.join().unwrap_or_default();
            return Err(format!("gifski failed: {}", String::from_utf8_lossy(&log)).into());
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
    fn resolve_gif_output_path_names_next_to_input_or_in_output_dir() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("clip.mp4");
        let out = resolve_gif_output_path(input.to_str().unwrap(), None).unwrap();
        assert_eq!(out, dir.path().join("clip_gif.gif"));

        let dest = tempfile::tempdir().unwrap();
        let out = resolve_gif_output_path(input.to_str().unwrap(), dest.path().to_str()).unwrap();
        let dest_canon = std::fs::canonicalize(dest.path()).unwrap();
        assert_eq!(out, dest_canon.join("clip_gif.gif"));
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

    /// Exports a GIF from a 1 s clip with `script` in gifski's place, and returns
    /// the result with the names left in the clip's folder. `None` without ffmpeg
    /// and ffprobe (absent in CI).
    #[cfg(unix)]
    fn export_with_fake_gifski(
        script: &str,
        cancelled: Arc<AtomicBool>,
    ) -> Option<(Result<GifResult, crate::Error>, Vec<String>)> {
        use std::os::unix::fs::PermissionsExt;
        let runs = |bin: PathBuf| {
            std::process::Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !runs(get_ffmpeg_path()) || !runs(crate::tools::ffmpeg::ffprobe_path()) {
            return None;
        }
        let app_data = tempfile::tempdir().unwrap();
        let gifski = app_data.path().join("bin/gifski");
        std::fs::create_dir(app_data.path().join("bin")).unwrap();
        std::fs::write(&gifski, script).unwrap();
        std::fs::set_permissions(&gifski, std::fs::Permissions::from_mode(0o755)).unwrap();

        let clips = tempfile::tempdir().unwrap();
        let input = clips.path().join("clip.mp4");
        let made = std::process::Command::new(get_ffmpeg_path())
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg("testsrc2=size=64x64:rate=10:duration=1")
            .args(["-c:v", "libx264", "-preset", "ultrafast"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(made.success());

        let _g = crate::tools::gifski::tests::ENV_LOCK.lock().unwrap();
        std::env::remove_var("REVAULT_GIFSKI_PATH"); // it would win over the script
        let opts = GifOptions {
            end_sec: 1.0,
            ..base_opts()
        };
        let input = input.to_str().unwrap();
        let result = export_gif(app_data.path(), input, None, opts, cancelled, |_| {});
        let left = std::fs::read_dir(clips.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        Some((result, left))
    }

    /// Needs ffmpeg + ffprobe (absent in CI, where it returns early).
    #[cfg(unix)]
    #[test]
    fn cancel_while_gifski_writes_stops_the_export() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let marker = tempfile::tempdir().unwrap();
        let drained = marker.path().join("drained");
        // $8 is the output path. The marker comes 1 s after the last frame: ffmpeg is gone.
        let script = format!(
            "#!/bin/sh\ncat >/dev/null\necho GIF89a >\"$8\"\nsleep 1\n: >'{}'\nexec sleep 30\n",
            drained.display()
        );
        let seen = drained.clone();
        std::thread::spawn(move || {
            while !seen.exists() {
                std::thread::sleep(Duration::from_millis(50));
            }
            flag.store(true, Ordering::SeqCst);
        });

        let started = std::time::Instant::now();
        let Some((result, left)) = export_with_fake_gifski(&script, cancelled) else {
            return;
        };
        assert!(drained.exists(), "cancelled before gifski's last phase");
        assert_eq!(result.unwrap_err(), crate::Error::Cancelled);
        assert!(started.elapsed().as_secs() < 20, "waited for gifski");
        assert_eq!(left, ["clip.mp4"]);
    }

    /// Needs ffmpeg + ffprobe (absent in CI, where it returns early). The log is
    /// larger than a pipe buffer, so an unread stderr would hang the export.
    #[cfg(unix)]
    #[test]
    fn failing_gifski_reports_its_message() {
        let script = "#!/bin/sh\ncat >/dev/null\nhead -c 200000 /dev/zero | tr '\\0' . >&2\necho boom >&2\nexit 1\n";
        let Some((result, left)) =
            export_with_fake_gifski(script, Arc::new(AtomicBool::new(false)))
        else {
            return;
        };
        let crate::Error::Failed(message) = result.unwrap_err() else {
            panic!("not a failure");
        };
        assert!(message.starts_with("gifski failed: ...."));
        assert!(message.ends_with("boom\n"));
        assert_eq!(left, ["clip.mp4"]);
    }
}
