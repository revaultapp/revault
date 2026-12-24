use ffmpeg_sidecar::command::FfmpegCommand;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::tools::ffmpeg::{ffprobe_path, get_ffmpeg_path};

use super::{
    privacy_tag_args, probe_video_stats, undecodable_audio, PrivacyMode, VideoProgress, VideoStats,
};

// ---------- Audio extraction ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioExtractFormat {
    /// Stream-copy AAC into .m4a when possible; otherwise transcode to MP3.
    Auto,
    /// Always transcode to MP3 at the requested bitrate.
    Mp3,
}

#[derive(Debug, Clone, Copy)]
pub struct AudioExtractOptions {
    pub format: AudioExtractFormat,
    pub bitrate_kbps: u32,
    pub privacy: PrivacyMode,
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioExtractResult {
    pub input_path: String,
    pub output_path: String,
    pub output_size: u64,
    pub was_lossless_copy: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct AudioProbe {
    has_audio: bool,
    /// Position of the track to extract, counting only audio.
    track: usize,
    codec_name: Option<String>,
    /// Absolute stream index + codec of a cover-art video stream
    /// (disposition.attached_pic == 1), if the container carries one.
    attached_pic_index: Option<u64>,
    attached_pic_codec: Option<String>,
}

/// The track to extract is the first one that is not in `undecodable`.
fn parse_audio_probe_from_json(json: &serde_json::Value, undecodable: &[usize]) -> AudioProbe {
    let empty = Vec::new();
    let streams = json
        .get("streams")
        .and_then(|s| s.as_array())
        .unwrap_or(&empty);

    let audio = streams
        .iter()
        .filter(|s| s.get("codec_type").and_then(|v| v.as_str()) == Some("audio"))
        .enumerate()
        .find(|(track, _)| !undecodable.contains(track));

    let attached_pic = streams.iter().find(|s| {
        s.get("codec_type").and_then(|v| v.as_str()) == Some("video")
            && s.get("disposition")
                .and_then(|d| d.get("attached_pic"))
                .and_then(|v| v.as_i64())
                == Some(1)
    });

    AudioProbe {
        has_audio: audio.is_some(),
        track: audio.map_or(0, |(track, _)| track),
        codec_name: audio
            .and_then(|(_, s)| s.get("codec_name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        attached_pic_index: attached_pic
            .and_then(|s| s.get("index"))
            .and_then(|v| v.as_u64()),
        attached_pic_codec: attached_pic
            .and_then(|s| s.get("codec_name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
    }
}

fn probe_audio_stream(path: &str, undecodable: &[usize]) -> Result<AudioProbe, String> {
    let probe_bin = ffprobe_path();
    let output = crate::tools::command(&probe_bin)
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_streams",
            path,
        ])
        .output()
        .map_err(|e| format!("ffprobe failed: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffprobe exited with error: {}", stderr));
    }

    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("ffprobe JSON parse: {}", e))?;
    Ok(parse_audio_probe_from_json(&json, undecodable))
}

/// Builds the output-side ffmpeg args for an extraction.
/// Returns `(extension, was_lossless_copy, args)`. Pure — unit-testable
/// without spawning ffmpeg (the FfmpegCommand builder isn't introspectable,
/// same reasoning as `trim_time_args`).
fn audio_extract_plan(
    probe: &AudioProbe,
    opts: AudioExtractOptions,
    stats: &VideoStats,
) -> Result<(&'static str, bool, Vec<String>), String> {
    if !probe.has_audio {
        return Err("This file has no audio track".to_string());
    }

    let lossless = matches!(opts.format, AudioExtractFormat::Auto)
        && probe.codec_name.as_deref() == Some("aac");
    let ext = if lossless { "m4a" } else { "mp3" };

    if !lossless && !(64..=320).contains(&opts.bitrate_kbps) {
        return Err(format!(
            "MP3 bitrate {} kbps is out of range (64-320)",
            opts.bitrate_kbps
        ));
    }

    // Explicit -map: ffmpeg's default stream selection picks the audio track
    // with the MOST channels, not the first — a dual-language or 5.1+commentary
    // MP4 would silently extract the wrong track without this.
    let mut args: Vec<String> = vec!["-map".into(), format!("0:a:{}", probe.track)];

    // Cover art lives in the container as a video stream with the attached_pic
    // disposition — a plain -vn would drop it. Only mjpeg/png covers are
    // stream-copyable into both mp3 (ID3 APIC) and m4a; anything else falls
    // back to -vn rather than failing the whole extraction.
    let cover = match (
        probe.attached_pic_index,
        probe.attached_pic_codec.as_deref(),
    ) {
        (Some(idx), Some("mjpeg" | "png")) => Some(idx),
        _ => None,
    };
    if let Some(idx) = cover {
        args.push("-map".into());
        args.push(format!("0:{}", idx));
        args.push("-c:v".into());
        args.push("copy".into());
        if lossless {
            args.push("-disposition:v:0".into());
            args.push("attached_pic".into());
        } else {
            args.push("-id3v2_version".into());
            args.push("3".into());
        }
    } else {
        args.push("-vn".into());
    }

    if lossless {
        args.push("-c:a".into());
        args.push("copy".into());
    } else {
        args.push("-c:a".into());
        args.push("libmp3lame".into());
        args.push("-b:a".into());
        args.push(format!("{}k", opts.bitrate_kbps));
    }

    // Container tags (title/artist, but also the location) follow the Video
    // page's privacy mode, as in compress and trim; ffmpeg copies them by default.
    // With a cover, no extension: the Keys atom for the camera tags takes the
    // place of the one that holds the picture, and the picture wins.
    let tags_ext = if cover.is_some() { "" } else { ext };
    args.extend(privacy_tag_args(opts.privacy, stats, tags_ext));

    Ok((ext, lossless, args))
}

/// `resolve_video_output_path` can't force an arbitrary extension (it only
/// conditionally remaps mov→mp4), so audio outputs get their own resolver:
/// `{stem}_audio.{ext}`, non-clobbering via `first_available_path`.
fn resolve_audio_output_path(
    input_path: &str,
    output_dir: Option<&str>,
    ext: &str,
) -> Result<String, String> {
    let input = Path::new(input_path);
    let out = crate::paths::output_path(input, output_dir, "_audio", ext, &mut HashSet::new())?;
    out.to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Output path contains invalid UTF-8".to_string())
}

pub fn extract_audio(
    input_path: &str,
    output_dir: Option<&str>,
    opts: AudioExtractOptions,
    cancelled: Arc<AtomicBool>,
    progress_cb: impl Fn(VideoProgress) + Send,
) -> Result<AudioExtractResult, crate::Error> {
    crate::paths::validate_input_path(input_path, false)?;
    // Duration for progress %; probe failure is a hard error (same policy as
    // compress_video: media we can't probe is media we can't reliably process).
    let stats = probe_video_stats(input_path)
        .map_err(|e| format!("Cannot read media metadata for '{}': {}", input_path, e))?;
    let probe = probe_audio_stream(input_path, &undecodable_audio(&stats)?)?;
    let (ext, was_lossless_copy, plan_args) = audio_extract_plan(&probe, opts, &stats)?;

    let output_path = resolve_audio_output_path(input_path, output_dir, ext)?;
    let output_file = PathBuf::from(&output_path);
    let temp_output = crate::paths::temporary_output_path(&output_file, "Output", "audio", ext)?;
    let temp_output_str = temp_output
        .to_str()
        .ok_or_else(|| "Temporary output path contains invalid UTF-8".to_string())?
        .to_string();

    if cancelled.load(Ordering::SeqCst) {
        return Err(crate::Error::Cancelled);
    }

    let total_duration = stats.duration_sec;
    let ffmpeg_bin = get_ffmpeg_path();
    let mut cmd = FfmpegCommand::new_with_path(ffmpeg_bin);
    // -fflags +genpts: same malformed-input tolerance as compress_video
    // (input-side option, must precede -i).
    cmd.arg("-fflags")
        .arg("+genpts")
        .input(input_path)
        .overwrite();
    for arg in &plan_args {
        cmd.arg(arg);
    }
    cmd.output(&temp_output_str);

    super::run_ffmpeg(
        cmd,
        input_path,
        total_duration,
        &cancelled,
        &temp_output,
        "a",
        progress_cb,
    )?;

    let output_size = std::fs::metadata(&temp_output)
        .map_err(|e| {
            format!(
                "FFmpeg produced no output — extraction likely failed: {}",
                e
            )
        })?
        .len();
    crate::paths::install_temp_output(&temp_output, &output_file, "output")?;

    Ok(AudioExtractResult {
        input_path: input_path.to_string(),
        output_path,
        output_size,
        was_lossless_copy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- audio extraction ----

    fn probe_from(streams: serde_json::Value) -> AudioProbe {
        parse_audio_probe_from_json(&serde_json::json!({ "streams": streams }), &[])
    }

    fn opts(format: AudioExtractFormat, bitrate_kbps: u32) -> AudioExtractOptions {
        AudioExtractOptions {
            format,
            bitrate_kbps,
            privacy: PrivacyMode::Off,
        }
    }

    fn untagged_plan(
        probe: &AudioProbe,
        opts: AudioExtractOptions,
    ) -> Result<(&'static str, bool, Vec<String>), String> {
        audio_extract_plan(probe, opts, &VideoStats::default())
    }

    #[test]
    fn parse_audio_probe_finds_aac_track() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "video", "codec_name": "h264",
              "disposition": { "attached_pic": 0 } },
            { "index": 1, "codec_type": "audio", "codec_name": "aac" }
        ]));
        assert!(probe.has_audio);
        assert_eq!(probe.codec_name.as_deref(), Some("aac"));
        assert_eq!(probe.attached_pic_index, None);
    }

    #[test]
    fn parse_audio_probe_detects_missing_audio() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "video", "codec_name": "h264" }
        ]));
        assert!(!probe.has_audio);
        assert_eq!(probe.codec_name, None);
    }

    #[test]
    fn parse_audio_probe_finds_attached_pic() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "video", "codec_name": "h264",
              "disposition": { "attached_pic": 0 } },
            { "index": 1, "codec_type": "audio", "codec_name": "aac" },
            { "index": 2, "codec_type": "video", "codec_name": "mjpeg",
              "disposition": { "attached_pic": 1 } }
        ]));
        assert_eq!(probe.attached_pic_index, Some(2));
        assert_eq!(probe.attached_pic_codec.as_deref(), Some("mjpeg"));
    }

    #[test]
    fn audio_plan_auto_aac_is_lossless_m4a_copy() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "audio", "codec_name": "aac" }
        ]));
        let (ext, lossless, args) =
            untagged_plan(&probe, opts(AudioExtractFormat::Auto, 192)).unwrap();
        let joined = args.join(" ");
        assert_eq!(ext, "m4a");
        assert!(lossless);
        assert!(joined.contains("-map 0:a:0"));
        assert!(joined.contains("-c:a copy"));
        assert!(joined.contains("-vn"), "no cover art → -vn expected");
        assert!(!joined.contains("libmp3lame"));
    }

    #[test]
    fn audio_plan_auto_opus_transcodes_to_mp3() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "audio", "codec_name": "opus" }
        ]));
        let (ext, lossless, args) =
            untagged_plan(&probe, opts(AudioExtractFormat::Auto, 192)).unwrap();
        let joined = args.join(" ");
        assert_eq!(ext, "mp3");
        assert!(!lossless);
        assert!(joined.contains("-c:a libmp3lame"));
        assert!(joined.contains("-b:a 192k"));
    }

    #[test]
    fn audio_plan_forced_mp3_transcodes_even_aac() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "audio", "codec_name": "aac" }
        ]));
        let (ext, lossless, args) =
            untagged_plan(&probe, opts(AudioExtractFormat::Mp3, 320)).unwrap();
        assert_eq!(ext, "mp3");
        assert!(!lossless);
        assert!(args.join(" ").contains("-b:a 320k"));
    }

    #[test]
    fn audio_plan_rejects_out_of_range_bitrate() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "audio", "codec_name": "mp3" }
        ]));
        let err = untagged_plan(&probe, opts(AudioExtractFormat::Mp3, 32)).unwrap_err();
        assert!(err.contains("out of range"), "got: {}", err);
    }

    #[test]
    fn audio_plan_errors_without_audio_track() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "video", "codec_name": "h264" }
        ]));
        let err = untagged_plan(&probe, opts(AudioExtractFormat::Auto, 192)).unwrap_err();
        assert!(err.contains("no audio track"), "got: {}", err);
    }

    #[test]
    fn audio_plan_maps_mjpeg_cover_art_for_mp3() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "audio", "codec_name": "opus" },
            { "index": 1, "codec_type": "video", "codec_name": "mjpeg",
              "disposition": { "attached_pic": 1 } }
        ]));
        let (_, _, args) = untagged_plan(&probe, opts(AudioExtractFormat::Mp3, 192)).unwrap();
        let joined = args.join(" ");
        assert!(joined.contains("-map 0:1"));
        assert!(joined.contains("-c:v copy"));
        assert!(joined.contains("-id3v2_version 3"));
        assert!(!joined.contains("-vn"));
    }

    #[test]
    fn audio_plan_m4a_cover_keeps_attached_pic_disposition() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "audio", "codec_name": "aac" },
            { "index": 1, "codec_type": "video", "codec_name": "png",
              "disposition": { "attached_pic": 1 } }
        ]));
        let (ext, _, args) = untagged_plan(&probe, opts(AudioExtractFormat::Auto, 192)).unwrap();
        assert_eq!(ext, "m4a");
        assert!(args.join(" ").contains("-disposition:v:0 attached_pic"));
    }

    /// The Keys atom takes the place of the one that holds the cover. Needs ffmpeg +
    /// ffprobe for the real file (it returns early without them), not for the args.
    #[test]
    fn m4a_keeps_the_cover_of_a_source_with_camera_tags() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "audio", "codec_name": "aac" },
            { "index": 1, "codec_type": "video", "codec_name": "mjpeg",
              "disposition": { "attached_pic": 1 } }
        ]));
        let stats = VideoStats {
            tags: vec![("com.android.version".into(), "14".into())],
            ..Default::default()
        };
        let modes = [PrivacyMode::Off, PrivacyMode::GpsOnly].map(|privacy| AudioExtractOptions {
            privacy,
            ..opts(AudioExtractFormat::Auto, 192)
        });
        for opts in modes {
            let args = audio_extract_plan(&probe, opts, &stats).unwrap().2;
            assert!(
                !args.contains(&"+use_metadata_tags".to_string()),
                "{args:?}"
            );
        }

        let run = |bin: PathBuf, args: &[&str], file: &Path| {
            let out = std::process::Command::new(bin)
                .args(args)
                .arg(file)
                .output();
            out.ok().filter(|o| o.status.success()).map(|o| o.stdout)
        };
        let dir = tempfile::tempdir().unwrap();
        let cover = dir.path().join("cover.jpg");
        let lavfi = ["-v", "error", "-f", "lavfi", "-i"];
        let one_frame = [&lavfi[..], &["color=red:size=64x64", "-frames:v", "1"]].concat();
        if run(ffprobe_path(), &["-version"], Path::new("")).is_none()
            || run(get_ffmpeg_path(), &one_frame, &cover).is_none()
        {
            return;
        }
        // Matroska, because ffmpeg writes no MP4 with both a cover and these tags.
        let input = dir.path().join("clip.mkv");
        let mut make = [&lavfi[..], &["sine", "-t", "1", "-c:a", "aac", "-attach"]].concat();
        make.extend([cover.to_str().unwrap(), "-metadata:s:t"]);
        make.extend(["mimetype=image/jpeg", "-metadata", "com.android.version=14"]);
        assert!(run(get_ffmpeg_path(), &make, &input).is_some());
        for opts in modes {
            let cancelled = Arc::new(AtomicBool::new(false));
            let input = input.to_str().unwrap();
            let out = extract_audio(input, None, opts, cancelled, |_| {}).unwrap();
            let probe = probe_audio_stream(&out.output_path, &[]).unwrap();
            assert_eq!(probe.attached_pic_codec.as_deref(), Some("mjpeg"));
        }
    }

    #[test]
    fn audio_plan_unsupported_cover_codec_falls_back_to_vn() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "audio", "codec_name": "aac" },
            { "index": 1, "codec_type": "video", "codec_name": "hevc",
              "disposition": { "attached_pic": 1 } }
        ]));
        let (_, _, args) = untagged_plan(&probe, opts(AudioExtractFormat::Auto, 192)).unwrap();
        let joined = args.join(" ");
        assert!(joined.contains("-vn"));
        assert!(!joined.contains("-c:v copy"));
    }

    #[test]
    fn audio_plan_container_tags_follow_privacy_mode() {
        let probe = probe_from(serde_json::json!([
            { "index": 0, "codec_type": "audio", "codec_name": "aac" }
        ]));
        let plan = |privacy| {
            let opts = AudioExtractOptions {
                privacy,
                ..opts(AudioExtractFormat::Auto, 192)
            };
            let stats = VideoStats {
                creation_time: Some("2024-03-15T10:30:00Z".into()),
                ..Default::default()
            };
            audio_extract_plan(&probe, opts, &stats)
                .unwrap()
                .2
                .join(" ")
        };
        assert!(!plan(PrivacyMode::Off).contains("-metadata"));
        assert!(plan(PrivacyMode::GpsOnly).contains("-map_metadata:g -1"));
        assert!(plan(PrivacyMode::Smart).contains("-map_metadata -1"));
        assert!(plan(PrivacyMode::Smart).contains("creation_time=2024-03-15T10:30:00Z"));
        assert!(!plan(PrivacyMode::Full).contains("creation_time="));
        // The explicit audio map stays; no `-map 0` pulls the video stream in.
        assert!(!plan(PrivacyMode::Full).contains("-map 0 "));
    }

    /// Needs ffmpeg + ffprobe, else it returns early (in CI only the `quality` job has them). MP3
    /// because its ID3 muxer writes every container tag, location included.
    #[test]
    fn extracted_mp3_has_location_only_when_privacy_is_off() {
        let ffmpeg = get_ffmpeg_path();
        let tools_run = |bin: PathBuf| {
            std::process::Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !tools_run(ffmpeg.clone()) || !tools_run(ffprobe_path()) {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("clip.mov");
        let made = std::process::Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=64x64:rate=10",
            ])
            .args([
                "-f", "lavfi", "-i", "sine", "-t", "1", "-c:v", "libx264", "-c:a", "aac",
            ])
            .args(["-movflags", "use_metadata_tags"])
            .args(["-metadata", "location=+40.4462-003.7083/"])
            .args([
                "-metadata",
                "com.apple.quicktime.location.ISO6709=+40.4462-003.7083/",
            ])
            .arg(&input)
            .status()
            .unwrap();
        assert!(made.success());

        for (privacy, leaks) in [
            (PrivacyMode::Off, true),
            (PrivacyMode::GpsOnly, false),
            (PrivacyMode::Smart, false),
            (PrivacyMode::Full, false),
        ] {
            let opts = AudioExtractOptions {
                privacy,
                ..opts(AudioExtractFormat::Mp3, 128)
            };
            let result = extract_audio(
                input.to_str().unwrap(),
                None,
                opts,
                Arc::new(AtomicBool::new(false)),
                |_| {},
            )
            .unwrap();
            let out = std::fs::read(&result.output_path).unwrap();
            let found = out.windows(8).any(|w| w == b"+40.4462");
            assert_eq!(found, leaks, "{privacy:?}");
        }
    }

    #[test]
    fn resolve_audio_output_path_uses_audio_suffix_and_forced_ext() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("clip.mp4");
        std::fs::write(&input, b"x").unwrap();
        let out = resolve_audio_output_path(input.to_str().unwrap(), None, "m4a").unwrap();
        assert!(out.ends_with("clip_audio.m4a"), "got: {}", out);
    }

    #[test]
    fn resolve_audio_output_path_does_not_clobber() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("clip.mp4");
        std::fs::write(&input, b"x").unwrap();
        std::fs::write(dir.path().join("clip_audio.mp3"), b"existing").unwrap();
        let out = resolve_audio_output_path(input.to_str().unwrap(), None, "mp3").unwrap();
        assert!(out.ends_with("clip_audio_2.mp3"), "got: {}", out);
    }

    #[test]
    fn resolve_audio_output_path_rejects_missing_output_dir() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("clip.mp4");
        std::fs::write(&input, b"x").unwrap();
        assert!(resolve_audio_output_path(
            input.to_str().unwrap(),
            Some("/nonexistent/dir"),
            "mp3"
        )
        .is_err());
    }
}
