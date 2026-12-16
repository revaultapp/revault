use ffmpeg_sidecar::command::FfmpegCommand;
use ffmpeg_sidecar::event::FfmpegEvent;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::tools::ffmpeg::{get_ffmpeg_path, parse_time_to_secs, wait_ffmpeg};

use super::{
    build_strip_flags, probe_video_stats, resolve_video_output_path, sanitize_iso8601, PrivacyMode,
    VideoPreset, VideoProgress,
};

#[derive(Debug, Serialize)]
pub struct VideoCompressionResult {
    pub input_path: String,
    pub output_path: String,
    pub original_size: u64,
    pub compressed_size: u64,
    pub error: Option<String>,
}

pub fn build_scale_filter(max_height: Option<u32>) -> Option<String> {
    // Note: lanczos is applied via -sws_flags in the caller, not here.
    // Embedding :flags= inside the filter chain fails on some FFmpeg builds.
    // The comma inside min() must be escaped as \, so FFmpeg's filter chain
    // parser doesn't treat it as a filter separator.
    max_height.map(|h| format!("scale=-2:min({}\\,ih)", h))
}

pub fn compress_video(
    input_path: &str,
    preset: VideoPreset,
    output_dir: Option<&str>,
    privacy: PrivacyMode,
    cancelled: Arc<AtomicBool>,
    progress_cb: impl Fn(VideoProgress) + Send,
) -> Result<VideoCompressionResult, String> {
    crate::paths::validate_input_path(input_path, false)?;
    let output_path = resolve_video_output_path(input_path, output_dir, "_compressed", true)?;
    let output_file = PathBuf::from(&output_path);
    let temp_output = crate::paths::temporary_output_path(&output_file, "Output", "video", "mp4")?;
    let temp_output_str = temp_output
        .to_str()
        .ok_or_else(|| "Temporary output path contains invalid UTF-8".to_string())?
        .to_string();
    let original_size = std::fs::metadata(input_path)
        .map_err(|e| format!("Cannot read input file '{}': {}", input_path, e))?
        .len();
    // Single ffprobe call for both duration (progress %) and creation_time (Smart).
    // Probe failure is a hard error: a video we can't probe is one we can't reliably encode.
    let stats = probe_video_stats(input_path)
        .map_err(|e| format!("Cannot read video metadata for '{}': {}", input_path, e))?;
    let total_duration = stats.duration_sec;
    // Smart mode re-injects creation_time after -map_metadata -1 so chronological
    // order is preserved in file managers without leaking EXIF/GPS sidecar metadata.
    // Full mode strips without re-injection. Off and GpsOnly keep the original tag.
    let preserved_creation_time = if matches!(privacy, PrivacyMode::Smart) {
        stats.creation_time.clone()
    } else {
        None
    };

    if cancelled.load(Ordering::SeqCst) {
        return Err("cancelled".to_string());
    }

    let ffmpeg_bin = get_ffmpeg_path();
    let mut cmd = FfmpegCommand::new_with_path(ffmpeg_bin);
    // -fflags +genpts: reconstruct presentation timestamps for malformed inputs
    // (truncated MP4s, screen recorders that drop PTS). MUST come before -i to
    // apply as an input option. Note: this is INPUT-side; +bitexact in
    // build_strip_flags() is OUTPUT-side — different flags, do not conflate.
    cmd.arg("-fflags")
        .arg("+genpts")
        .input(input_path)
        .overwrite()
        .codec_video(preset.codec())
        .arg("-crf")
        .arg(preset.crf().to_string())
        .arg("-preset")
        .arg(preset.encoder_preset())
        .arg("-pix_fmt")
        .arg(preset.pix_fmt());

    // H.264 only: high profile + level 4.1 is the universal baseline for 1080p
    // playback on any device/browser from 2012 onward.
    if !matches!(preset, VideoPreset::HighQuality) {
        cmd.arg("-profile:v").arg("high").arg("-level").arg("4.1");
    }

    // H.264 only: psychovisual params improve sharpness in motion and eliminate
    // macroblocking in low-motion scenes. aq-mode=2 distributes bits better than
    // the default mode=1. no-fast-pskip=1 removes a quality shortcut that causes
    // blocking artefacts on talking-head / screencast content.
    if !matches!(preset, VideoPreset::HighQuality) {
        cmd.arg("-x264-params")
            .arg("aq-mode=2:psy-rd=1.0:no-fast-pskip=1");
    }

    // H.265 only: QuickTime requires hvc1 tag — without it the video stream
    // is undecodable and only audio plays back.
    // psy-rdoq=2.0: community consensus is 1-2; at 5.0 it forces the encoder to
    // double the bitrate in some regions which makes CRF raise global QP — net loss.
    // limit-sao=1: lighter than no-sao, prevents SAO from blurring grain.
    // no-open-gop=1: closed GOP improves seeking and editing compatibility.
    // strong-intra-smoothing=0: prevents blurring of solid-colour keyframe blocks.
    if matches!(preset, VideoPreset::HighQuality) {
        cmd.arg("-tag:v").arg("hvc1");
        cmd.arg("-x265-params")
            .arg("aq-mode=3:psy-rd=1.5:psy-rdoq=2.0:rdoq-level=2:limit-sao=1:no-open-gop=1:strong-intra-smoothing=0");
    }

    if let Some(filter) = build_scale_filter(preset.max_height()) {
        // -sws_flags must come before -vf to apply to the scale filter
        cmd.arg("-sws_flags").arg("lanczos");
        cmd.arg("-vf").arg(filter);
    }

    // Smart/Full wipe all container tags via -map_metadata -1. GpsOnly keeps
    // the original tags and wipes only the location fields below. Off passes
    // through untouched.
    if matches!(privacy, PrivacyMode::Smart | PrivacyMode::Full) {
        cmd.arg("-map_metadata").arg("-1");
    }
    cmd.arg("-map").arg("0:v:0").arg("-map").arg("0:a?"); // audio is optional — videos without audio tracks won't fail

    // Re-inject creation_time AFTER -map_metadata -1 so it's the only surviving tag.
    // Guard with a strict ISO 8601 check to avoid injecting untrusted probe output.
    if let Some(ref ct) = preserved_creation_time {
        if let Some(valid) = sanitize_iso8601(ct) {
            cmd.arg("-metadata").arg(format!("creation_time={}", valid));
        }
    }

    // GpsOnly: wipe the location tags Apple/Android write, keep everything else.
    if matches!(privacy, PrivacyMode::GpsOnly) {
        cmd.arg("-metadata").arg("location=");
        cmd.arg("-metadata").arg("location-eng=");
    }

    // Hardened strip flags: drop data streams (iPhone GPS tracks), chapters,
    // and encoder fingerprint bits. Only applied for Smart/Full.
    for flag in build_strip_flags(privacy) {
        cmd.arg(flag);
    }

    cmd.codec_audio("aac")
        .arg("-b:a")
        .arg(preset.audio_bitrate())
        .arg("-movflags")
        .arg("+faststart")
        .output(&temp_output_str);

    let mut child = cmd.spawn().map_err(|e| e.to_string())?;

    let encode_result: Result<(), String> = (|| {
        let mut ffmpeg_errors: Vec<String> = Vec::new();
        for event in child.iter().map_err(|e| e.to_string())? {
            match event {
                FfmpegEvent::Progress(p) => {
                    let current_secs = parse_time_to_secs(&p.time).unwrap_or(0.0);
                    let percent = if total_duration > 0.0 {
                        ((current_secs / total_duration) * 100.0).min(100.0) as f32
                    } else {
                        0.0
                    };
                    progress_cb(VideoProgress {
                        input_path: input_path.to_string(),
                        percent,
                        fps: p.fps,
                        size_kb: p.size_kb,
                        speed: p.speed,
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
                let _ = child.kill();
                let _ = std::fs::remove_file(&temp_output);
                return Err("cancelled".to_string());
            }
        }
        if !ffmpeg_errors.is_empty() {
            return Err(ffmpeg_errors.join("; "));
        }
        Ok(())
    })();
    // Always reap the child — success, error, or cancel-kill — to avoid
    // zombie ffmpeg processes (the PR #71 bug class).
    let exit = wait_ffmpeg(&mut child);

    if let Err(e) = encode_result.and(exit) {
        let _ = std::fs::remove_file(&temp_output);
        return Err(e);
    }

    let compressed_size = std::fs::metadata(&temp_output)
        .map_err(|e| format!("FFmpeg produced no output — encoding likely failed: {}", e))?
        .len();

    if compressed_size >= original_size {
        let _ = std::fs::remove_file(&temp_output);
        std::fs::copy(input_path, &temp_output).map_err(|e| e.to_string())?;
        crate::paths::install_temp_output(&temp_output, &output_file, "output")?;
        return Ok(VideoCompressionResult {
            input_path: input_path.to_string(),
            output_path,
            original_size,
            compressed_size: original_size,
            error: Some("Output was larger — original copied".to_string()),
        });
    }

    crate::paths::install_temp_output(&temp_output, &output_file, "output")?;

    Ok(VideoCompressionResult {
        input_path: input_path.to_string(),
        output_path,
        original_size,
        compressed_size,
        error: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_scale_filter() {
        assert_eq!(
            build_scale_filter(Some(720)),
            Some("scale=-2:min(720\\,ih)".to_string())
        );
        assert_eq!(
            build_scale_filter(Some(1080)),
            Some("scale=-2:min(1080\\,ih)".to_string())
        );
        assert_eq!(build_scale_filter(None), None);
    }
}
