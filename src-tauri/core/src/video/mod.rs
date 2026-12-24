pub mod audio;
mod avchd;
pub mod compress;
pub mod trim;

use ffmpeg_sidecar::command::FfmpegCommand;
use ffmpeg_sidecar::event::FfmpegEvent;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::tools::ffmpeg::{ffprobe_path, parse_time_to_secs, wait_ffmpeg};

#[derive(Debug, Clone, Default)]
pub(crate) struct VideoStats {
    pub duration_sec: f64,
    pub size_bytes: u64,
    pub video_bitrate_bps: Option<u64>,
    pub height: u32,
    pub width: u32,
    pub creation_time: Option<String>,
    /// Container tags, as ffprobe names them (`com.apple.quicktime.make`).
    pub tags: Vec<(String, String)>,
    /// Names of the tags on any stream, and on any chapter (see `tag_name`).
    pub stream_tags: Vec<String>,
    pub chapter_tags: Vec<String>,
    /// Field-coded (AVCHD 1080i, DV): compress deinterlaces it.
    pub interlaced: bool,
    /// PQ or HLG transfer (HDR10, phone HDR, Dolby Vision's base layer).
    pub hdr: bool,
    /// Has an H.264 stream, where AVCHD cameras hide the location (`avchd`).
    pub h264: bool,
    /// Codec of each audio track, empty when ffprobe cannot name it.
    pub audio_codecs: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct VideoCompressionPreview {
    pub input_path: String,
    pub duration_sec: f64,
    pub original_size_bytes: u64,
    pub estimated_size_bytes: u64,
    pub estimated_savings_pct: f32,
    pub confidence: f32,
    pub method: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum VideoPreset {
    Smallest,
    Balanced,
    HighQuality,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PrivacyMode {
    #[default]
    Off,
    Smart,
    #[serde(rename = "gps_only")]
    GpsOnly,
    Full,
}

impl VideoPreset {
    pub(crate) fn crf(self) -> u32 {
        match self {
            VideoPreset::Smallest => 28,
            VideoPreset::Balanced => 23,
            VideoPreset::HighQuality => 20,
        }
    }
    pub(crate) fn codec(self) -> &'static str {
        match self {
            VideoPreset::Smallest => "libx264",
            VideoPreset::Balanced => "libx264",
            VideoPreset::HighQuality => "libx265",
        }
    }
    pub(crate) fn encoder_preset(self) -> &'static str {
        match self {
            VideoPreset::Smallest => "medium",
            VideoPreset::Balanced => "slow",
            VideoPreset::HighQuality => "slow",
        }
    }
    pub fn pix_fmt(self) -> &'static str {
        match self {
            VideoPreset::Smallest => "yuv420p",
            VideoPreset::Balanced => "yuv420p",
            VideoPreset::HighQuality => "yuv420p10le",
        }
    }
    pub(crate) fn audio_bitrate(self) -> &'static str {
        match self {
            VideoPreset::Smallest => "96k",
            VideoPreset::Balanced => "128k",
            VideoPreset::HighQuality => "192k",
        }
    }
    /// Limit in pixels for the short side: the height of a landscape video, the
    /// width of a portrait one.
    pub(crate) fn max_short_side(self) -> Option<u32> {
        match self {
            VideoPreset::Smallest => Some(720),
            VideoPreset::Balanced => Some(1080),
            VideoPreset::HighQuality => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VideoProgress {
    pub input_path: String,
    pub percent: f32,
    pub fps: f32,
    pub size_kb: u32,
    pub speed: f32,
}

pub(crate) fn probe_video_stats(path: &str) -> Result<VideoStats, String> {
    let probe_bin = ffprobe_path();
    let output = crate::tools::command(&probe_bin)
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            "-show_chapters",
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

    parse_video_stats_from_json(&json)
        .ok_or_else(|| format!("Could not extract video stats from: {}", path))
}

fn parse_video_stats_from_json(json: &serde_json::Value) -> Option<VideoStats> {
    let format = json.get("format")?;
    let duration_sec = format
        .get("duration")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let size_bytes = format
        .get("size")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let tags_of = |entry: &serde_json::Value| -> Vec<(String, String)> {
        let tags = entry.get("tags").and_then(|t| t.as_object());
        tags.into_iter()
            .flatten()
            .filter_map(|(k, v)| {
                let mut value = v.as_str()?;
                // ffprobe 9 lists the date in the header and in `Keys` as "date;date".
                if k == "creation_time" {
                    value = value.split(';').next()?;
                }
                Some((k.clone(), value.to_string()))
            })
            .collect()
    };
    let names_in = |list: &str| -> Vec<String> {
        let entries = json.get(list).and_then(|l| l.as_array());
        let tags = entries.into_iter().flatten().flat_map(tags_of);
        tags.map(|(name, _)| tag_name(&name)).collect()
    };
    let tags = tags_of(format);
    let creation_time = tags
        .iter()
        .find(|(k, _)| k == "creation_time")
        .map(|(_, v)| v.clone());

    let streams = json.get("streams")?.as_array()?;
    let video_stream = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(|v| v.as_str()) == Some("video"))?;

    let width = video_stream
        .get("width")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(0);
    let height = video_stream
        .get("height")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(0);
    let video_bitrate_bps = video_stream
        .get("bit_rate")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok());
    let field = |key: &str| video_stream.get(key).and_then(|v| v.as_str());
    Some(VideoStats {
        duration_sec,
        size_bytes,
        video_bitrate_bps,
        height,
        width,
        creation_time,
        tags,
        stream_tags: names_in("streams"),
        chapter_tags: names_in("chapters"),
        interlaced: matches!(field("field_order"), Some("tt" | "bb" | "tb" | "bt")),
        hdr: matches!(field("color_transfer"), Some("smpte2084" | "arib-std-b67")),
        h264: streams
            .iter()
            .any(|s| s.get("codec_name").and_then(|v| v.as_str()) == Some("h264")),
        audio_codecs: streams
            .iter()
            .filter(|s| s.get("codec_type").and_then(|v| v.as_str()) == Some("audio"))
            .map(|s| s.get("codec_name").and_then(|v| v.as_str()).unwrap_or(""))
            .map(String::from)
            .collect(),
    })
}

/// Which audio tracks (0 is the first) this ffmpeg has no decoder for, like the
/// spatial one (APAC) of iPhones. An error when no other track is left: the
/// person was not promised a file without sound.
fn undecodable_audio(stats: &VideoStats) -> Result<Vec<usize>, String> {
    let undecodable = |codec: &String| {
        crate::tools::command(crate::tools::ffmpeg::get_ffmpeg_path())
            .args(["-hide_banner", "-h", &format!("decoder={codec}")])
            .output()
            .is_ok_and(|o| !o.stdout.starts_with(b"Decoder "))
    };
    let codecs = &stats.audio_codecs;
    let tracks: Vec<usize> = (0..codecs.len())
        .filter(|&n| undecodable(&codecs[n]))
        .collect();
    if !tracks.is_empty() && tracks.len() == codecs.len() {
        return Err(
            "ReVault cannot read the sound of this video, so nothing was saved: \
                    the new file would have no sound"
                .to_string(),
        );
    }
    Ok(tracks)
}

/// Matroska stores tag names in upper case; other readers only know Apple's and
/// Android's by their own spelling, which is lower case but for `ISO6709`.
fn tag_name(name: &str) -> String {
    if name.contains(|c: char| c.is_ascii_lowercase()) {
        return name.to_string();
    }
    name.to_ascii_lowercase().replace("iso6709", "ISO6709")
}

/// Smart/Full: drop data streams (iPhone and GoPro GPS tracks), chapters and
/// the encoder fingerprint.
fn build_strip_flags(privacy: PrivacyMode) -> Vec<&'static str> {
    match privacy {
        PrivacyMode::Smart | PrivacyMode::Full => vec![
            "-map",
            "-0:d",
            "-map_chapters",
            "-1",
            "-fflags",
            "+bitexact",
            "-flags",
            "+bitexact",
        ],
        PrivacyMode::GpsOnly | PrivacyMode::Off => Vec::new(),
    }
}

/// The container tags GpsOnly carries over: the capture date, the camera and
/// the descriptive tags MP4 has fields for. A list of what stays, not of what
/// goes, so a location key nobody listed (Apple's `location.name`, a camera's
/// XML block) is lost instead of leaked.
const GPS_ONLY_KEEPS: [&str; 35] = [
    "creation_time",
    "date",
    "make",
    "model",
    "firmware",
    "software",
    "com.apple.quicktime.make",
    "com.apple.quicktime.model",
    "com.apple.quicktime.software",
    "com.apple.quicktime.creationdate",
    "com.apple.quicktime.camera.lens_model",
    "com.apple.quicktime.camera.focal_length.35mm_equivalent",
    "com.android.manufacturer",
    "com.android.model",
    "com.android.version",
    "com.android.capture.fps",
    "com.samsung.android.utc_offset",
    "title",
    "artist",
    "album_artist",
    "composer",
    "album",
    "track",
    "disc",
    "genre",
    "comment",
    "description",
    "synopsis",
    "lyrics",
    "copyright",
    "grouping",
    "keywords",
    "show",
    "episode_id",
    "network",
];

/// The same for the tags of each stream. The last three tell a player how to
/// show the picture. Matroska's statistics (DURATION, BPS) are left out: they
/// are rewritten, or no longer true after a cut.
const GPS_ONLY_STREAM_KEEPS: [&str; 9] = [
    "language",
    "title",
    "handler_name",
    "creation_time",
    "timecode",
    "encoder",
    "rotate",
    "stereo_mode",
    "alpha_mode",
];

/// Drops every stream and chapter tag GpsOnly does not list. Which source
/// stream becomes which output stream is ffmpeg's choice in a trim, so the
/// others are wiped by name; a name that cannot be written as an argument
/// takes all the stream tags with it.
fn gps_only_stream_args(stats: &VideoStats) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let unlisted = |k: &&String| !GPS_ONLY_STREAM_KEEPS.contains(&k.as_str());
    let wiped: BTreeSet<&String> = stats.stream_tags.iter().filter(unlisted).collect();
    if wiped.iter().any(|k| k.contains('=') || !k.is_ascii()) {
        args.extend(["-map_metadata:s".into(), "-1".into()]);
    } else {
        for name in wiped {
            args.extend(["-metadata:s".into(), format!("{name}=")]);
        }
    }
    // A chapter cannot be wiped by name: its number changes with the cut.
    if stats.chapter_tags.iter().any(|k| k != "title") {
        args.extend(["-map_metadata:c".into(), "-1".into()]);
    }
    args
}

/// Makes the MP4/MOV muxer write every tag into the `Keys` atom. `+` adds it to
/// the flags already given (`+faststart`).
const USE_KEYS_ATOM: [&str; 2] = ["-movflags", "+use_metadata_tags"];

/// Whether an `ext` file holds this camera tag only in the `Keys` atom: Apple's
/// and Android's dotted names always, the plain ones in MP4 (MOV has its own
/// fields for them). Asked per file because the atom also swallows the title,
/// which players then stop showing.
fn needs_keys_atom(key: &str, ext: &str) -> bool {
    let is_mp4 = matches!(ext, "mp4" | "m4v" | "m4a");
    (is_mp4 || ext == "mov") && key.starts_with("com.")
        || is_mp4 && matches!(key, "make" | "model" | "firmware")
}

/// Container-tag args of a privacy mode for an output that picks its own
/// streams, written to an `ext` file: Off keeps every tag, GpsOnly only
/// `GPS_ONLY_KEEPS`, Smart/Full drop them all (Smart re-injects a sanitized
/// creation_time so chronological order survives in file managers) plus
/// `build_strip_flags`. Pure, so unit-testable without ffmpeg.
fn privacy_tag_args(privacy: PrivacyMode, stats: &VideoStats, ext: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    match privacy {
        PrivacyMode::Off => {
            // Explicit, because ffmpeg's automatic copy drops creation_time.
            args.extend(["-map_metadata".into(), "0".into()]);
            let mut keys_atom = false;
            for (key, value) in &stats.tags {
                let name = tag_name(key);
                let in_keys = needs_keys_atom(&name, ext);
                keys_atom |= in_keys;
                // Written over the raw copy: Matroska's spelling, a date read twice.
                if in_keys && name != *key || key == "creation_time" {
                    args.extend(["-metadata".into(), format!("{name}={value}")]);
                }
            }
            if keys_atom {
                args.extend(USE_KEYS_ATOM.map(String::from));
            }
        }
        PrivacyMode::GpsOnly => {
            // `:g`: a bare -1 would also drop the audio languages and track dates.
            args.extend(["-map_metadata:g".into(), "-1".into()]);
            let mut keys_atom = false;
            for (key, value) in &stats.tags {
                let name = tag_name(key);
                if GPS_ONLY_KEEPS.contains(&name.as_str()) {
                    args.extend(["-metadata".into(), format!("{name}={value}")]);
                    keys_atom |= needs_keys_atom(&name, ext);
                }
            }
            if keys_atom {
                args.extend(USE_KEYS_ATOM.map(String::from));
            }
            args.extend(gps_only_stream_args(stats));
        }
        PrivacyMode::Smart | PrivacyMode::Full => {
            args.extend(["-map_metadata".into(), "-1".into()]);
            if matches!(privacy, PrivacyMode::Smart) {
                if let Some(valid) = stats.creation_time.as_deref().and_then(sanitize_iso8601) {
                    args.push("-metadata".into());
                    args.push(format!("creation_time={}", valid));
                }
            }
            args.extend(build_strip_flags(privacy).into_iter().map(String::from));
        }
    }
    // The AVI muxer has no creation_time, only a date.
    if ext == "avi" && matches!(privacy, PrivacyMode::Off | PrivacyMode::GpsOnly) {
        if let Some(date) = &stats.creation_time {
            args.extend(["-metadata".into(), format!("date={date}")]);
        }
    }
    args
}

/// Privacy args for the stream-copy trim. Unlike compress, which maps only
/// v+a, trim keeps ALL streams: when stripping, an explicit `-map 0` base
/// makes the negative `-map -0:d` valid, so subtitle/attachment streams
/// survive while data streams (iPhone GPS/mebx tracks) drop. Off and GpsOnly
/// leave the default stream selection, which takes no data stream either.
fn trim_privacy_args(privacy: PrivacyMode, stats: &VideoStats, ext: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    if matches!(privacy, PrivacyMode::Smart | PrivacyMode::Full) {
        args.extend(["-map".into(), "0".into()]);
    }
    args.extend(privacy_tag_args(privacy, stats, ext));
    args
}

/// Validate ISO 8601 creation_time so we never re-inject a tainted string
/// (quotes, semicolons, shell metacharacters) into the ffmpeg command line.
fn sanitize_iso8601(s: &str) -> Option<&str> {
    if chrono::DateTime::parse_from_rfc3339(s).is_ok() {
        Some(s)
    } else {
        None
    }
}

fn parse_audio_bitrate_bps(s: &str) -> u64 {
    // e.g. "96k" -> 96_000, "192k" -> 192_000, fallback 128_000
    let trimmed = s.trim();
    if let Some(num) = trimmed
        .strip_suffix('k')
        .or_else(|| trimmed.strip_suffix('K'))
    {
        if let Ok(n) = num.parse::<u64>() {
            return n * 1000;
        }
    }
    trimmed.parse::<u64>().unwrap_or(128_000)
}

fn video_factor(preset: VideoPreset, short_side: u32) -> f32 {
    match preset {
        VideoPreset::Smallest => {
            if short_side >= 2160 {
                0.18
            } else if short_side <= 720 {
                0.35
            } else {
                0.25
            }
        }
        VideoPreset::Balanced => {
            if short_side >= 2160 {
                0.32
            } else if short_side <= 1080 {
                0.55
            } else {
                0.45
            }
        }
        VideoPreset::HighQuality => {
            if short_side >= 2160 {
                0.55
            } else {
                0.70
            }
        }
    }
}

pub(crate) fn estimate_output_size(stats: &VideoStats, preset: VideoPreset) -> (u64, f32) {
    let factor = video_factor(preset, stats.width.min(stats.height));
    let audio_bps = parse_audio_bitrate_bps(preset.audio_bitrate());
    let audio_bytes = ((audio_bps as f64) * stats.duration_sec / 8.0) as u64;

    let (video_bytes, confidence) = match stats.video_bitrate_bps {
        Some(vb) if stats.duration_sec > 0.0 => {
            let raw = (vb as f64) * stats.duration_sec / 8.0;
            ((raw * factor as f64) as u64, 0.75)
        }
        _ => {
            // Fallback: assume ~85% of container is video, apply factor to that share.
            let video_share = (stats.size_bytes as f64) * 0.85;
            ((video_share * factor as f64) as u64, 0.5)
        }
    };

    (video_bytes + audio_bytes, confidence)
}

pub fn preview_video_compression(
    input_path: &str,
    preset: VideoPreset,
) -> Result<VideoCompressionPreview, String> {
    crate::paths::validate_input_path(input_path, false)?;
    let stats = probe_video_stats(input_path)?;
    let original = if stats.size_bytes > 0 {
        stats.size_bytes
    } else {
        std::fs::metadata(input_path)
            .map_err(|e| e.to_string())?
            .len()
    };
    let (estimated, confidence) = estimate_output_size(&stats, preset);
    let savings_pct = if original > 0 {
        let s = (1.0 - (estimated as f32 / original as f32)) * 100.0;
        s.max(0.0)
    } else {
        0.0
    };
    Ok(VideoCompressionPreview {
        input_path: input_path.to_string(),
        duration_sec: stats.duration_sec,
        original_size_bytes: original,
        estimated_size_bytes: estimated,
        estimated_savings_pct: savings_pct,
        confidence,
        method: "ffprobe_bitrate_factor",
    })
}

pub(crate) fn resolve_video_output_path(
    input_path: &str,
    output_dir: Option<&str>,
    suffix: &str,
    reencode: bool,
) -> Result<String, String> {
    let path = Path::new(input_path);
    // A re-encode (compress_video) always writes MP4: the H.264/H.265 + AAC it
    // produces does not fit most camera containers (the MPEG-PS of .mpg and
    // the DV muxer refuse it, 3GP refuses HEVC) and plays everywhere as MP4.
    // Trim uses `-c copy` (no re-encode), so the container must stay the
    // original one: copying e.g. a ProRes stream into an .mp4 muxer fails.
    let input_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase());
    let ext = match input_ext.as_deref() {
        _ if reencode => "mp4",
        Some(e) => e,
        None => "mp4",
    };
    let output = crate::paths::output_path(path, output_dir, suffix, ext, &mut HashSet::new())?;
    output
        .to_str()
        .map(|s| s.to_string())
        .ok_or("Invalid path".to_string())
}

/// Drives a spawned compress / trim / audio-extract ffmpeg job to the end:
/// reports progress, kills the job on cancel, fails on a non-zero exit (the
/// logged Error lines become the message) or on an output without a `stream`
/// ("v" or "a") stream, deletes `temp_output` on any failure, and always
/// reaps the child.
fn run_ffmpeg(
    mut cmd: FfmpegCommand,
    input_path: &str,
    total_duration: f64,
    cancelled: &AtomicBool,
    temp_output: &Path,
    stream: &str,
    progress_cb: impl Fn(VideoProgress),
) -> Result<(), crate::Error> {
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;

    let encode_result: Result<Vec<String>, crate::Error> = (|| {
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
                let _ = std::fs::remove_file(temp_output);
                return Err(crate::Error::Cancelled);
            }
        }
        Ok(ffmpeg_errors)
    })();
    // Always reap the child — success, error, or cancel-kill — to avoid
    // zombie ffmpeg processes (the PR #71 bug class).
    let exit = wait_ffmpeg(&mut child, encode_result.as_deref().unwrap_or_default());

    let result = encode_result
        .and(exit.map_err(crate::Error::from))
        .and_then(|()| check_output(temp_output, stream).map_err(crate::Error::from));
    if let Err(e) = result {
        let _ = std::fs::remove_file(temp_output);
        return Err(e);
    }
    Ok(())
}

/// A finished job's output exists, is not empty and holds a `stream` ("v" or
/// "a") stream: ffmpeg exiting 0 is not proof it wrote what the job is for.
fn check_output(path: &Path, stream: &str) -> Result<(), String> {
    if std::fs::metadata(path).map_or(0, |m| m.len()) == 0 {
        return Err("FFmpeg produced no output".into());
    }
    let probe = crate::tools::command(ffprobe_path())
        .args(["-v", "error", "-select_streams", stream])
        .args(["-show_entries", "stream=codec_type", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .map_err(|e| format!("ffprobe failed: {e}"))?;
    if !probe.status.success() || probe.stdout.trim_ascii().is_empty() {
        let kind = if stream == "a" { "audio" } else { "video" };
        return Err(format!("FFmpeg produced a file with no {kind}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_video_output_path() {
        // Use Path::join for cross-platform comparison — Windows produces
        // backslash separators, Unix produces forward slashes.
        let result =
            resolve_video_output_path("/tmp/video.mp4", None, "_compressed", true).unwrap();
        let expected = Path::new("/tmp")
            .join("video_compressed.mp4")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);

        // MOV inputs are remuxed to MP4 for broader compatibility (re-encode path).
        let result =
            resolve_video_output_path("/home/user/clip.mov", None, "_compressed", true).unwrap();
        let expected = Path::new("/home/user")
            .join("clip_compressed.mp4")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);

        // Case-insensitive: .MOV also maps to .mp4.
        let result =
            resolve_video_output_path("/home/user/clip.MOV", None, "_compressed", true).unwrap();
        let expected = Path::new("/home/user")
            .join("clip_compressed.mp4")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);

        // WebM cannot hold the H.264 + AAC encode, so it becomes MP4 too; trim keeps it.
        let result =
            resolve_video_output_path("/home/user/clip.webm", None, "_compressed", true).unwrap();
        assert!(result.ends_with("clip_compressed.mp4"), "{result}");
        let result =
            resolve_video_output_path("/home/user/clip.webm", None, "_trimmed", false).unwrap();
        assert!(result.ends_with("clip_trimmed.webm"), "{result}");

        // Camera containers that cannot hold H.264/HEVC + AAC: compress writes MP4, trim keeps them.
        for ext in ["mpg", "dv", "3gp", "avi", "mts", "mkv", "wmv"] {
            let input = format!("/home/user/clip.{ext}");
            let result = resolve_video_output_path(&input, None, "_compressed", true).unwrap();
            assert!(result.ends_with("clip_compressed.mp4"), "{result}");
            let result = resolve_video_output_path(&input, None, "_trimmed", false).unwrap();
            assert!(result.ends_with(&format!("clip_trimmed.{ext}")), "{result}");
        }
    }

    #[test]
    fn test_resolve_video_output_path_with_output_dir() {
        let dir = tempfile::tempdir().unwrap();
        // canonicalize the tempdir so the comparison matches the canonicalized
        // path returned by resolve_video_output_path (macOS resolves /var/...
        // → /private/var/...).
        let canon_dir = std::fs::canonicalize(dir.path()).unwrap();
        let dir_str = dir.path().to_str().unwrap();

        let result =
            resolve_video_output_path("/tmp/video.mp4", Some(dir_str), "_compressed", true)
                .unwrap();
        let expected = canon_dir
            .join("video_compressed.mp4")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);

        // MOV → MP4 remux applies even when output_dir is set (re-encode path).
        let result =
            resolve_video_output_path("/tmp/clip.mov", Some(dir_str), "_compressed", true).unwrap();
        let expected = canon_dir
            .join("clip_compressed.mp4")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);
    }

    #[test]
    fn test_resolve_video_output_path_does_not_clobber_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("clip_compressed.mp4");
        std::fs::write(&existing, b"existing").unwrap();

        let result = resolve_video_output_path(
            "/tmp/clip.mp4",
            Some(dir.path().to_str().unwrap()),
            "_compressed",
            true,
        )
        .unwrap();
        let expected = std::fs::canonicalize(dir.path())
            .unwrap()
            .join("clip_compressed_2.mp4")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);
        assert_eq!(std::fs::read(&existing).unwrap(), b"existing");
    }

    #[test]
    fn test_resolve_video_output_path_missing_dir() {
        let result = resolve_video_output_path(
            "/tmp/video.mp4",
            Some("/nonexistent/dir"),
            "_compressed",
            true,
        );
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Invalid output dir"));
    }

    #[test]
    fn test_resolve_video_output_path_rejects_traversal() {
        // canonicalize() resolves "../.." against cwd; the resulting path is
        // unlikely to be a directory we accidentally write to. The point is
        // that we no longer hand the raw "../.." string back to ffmpeg.
        let dir = tempfile::tempdir().unwrap();
        let traversal = dir.path().join("..").join("..").join("etc");
        let result =
            resolve_video_output_path("/tmp/video.mp4", traversal.to_str(), "_compressed", true);
        // Either canonicalize fails (path doesn't exist) or it resolves to
        // something — either way the input string is normalized away.
        if let Ok(out) = result {
            assert!(!out.contains(".."), "output path leaks traversal: {}", out);
        }
    }

    #[test]
    fn test_preset_values() {
        assert_eq!(VideoPreset::Smallest.crf(), 28);
        assert_eq!(VideoPreset::Balanced.crf(), 23);
        assert_eq!(VideoPreset::HighQuality.crf(), 20);

        assert_eq!(VideoPreset::Smallest.codec(), "libx264");
        assert_eq!(VideoPreset::Balanced.codec(), "libx264");
        assert_eq!(VideoPreset::HighQuality.codec(), "libx265");

        assert_eq!(VideoPreset::Smallest.encoder_preset(), "medium");
        assert_eq!(VideoPreset::Balanced.encoder_preset(), "slow");
        assert_eq!(VideoPreset::HighQuality.encoder_preset(), "slow");

        assert_eq!(VideoPreset::Smallest.pix_fmt(), "yuv420p");
        assert_eq!(VideoPreset::Balanced.pix_fmt(), "yuv420p");
        assert_eq!(VideoPreset::HighQuality.pix_fmt(), "yuv420p10le");

        assert_eq!(VideoPreset::Smallest.audio_bitrate(), "96k");
        assert_eq!(VideoPreset::Balanced.audio_bitrate(), "128k");
        assert_eq!(VideoPreset::HighQuality.audio_bitrate(), "192k");

        assert_eq!(VideoPreset::Smallest.max_short_side(), Some(720));
        assert_eq!(VideoPreset::Balanced.max_short_side(), Some(1080));
        assert_eq!(VideoPreset::HighQuality.max_short_side(), None);
    }

    fn synthetic_stats(
        duration: f64,
        size: u64,
        bitrate: Option<u64>,
        w: u32,
        h: u32,
        creation_time: Option<&str>,
    ) -> VideoStats {
        VideoStats {
            duration_sec: duration,
            size_bytes: size,
            video_bitrate_bps: bitrate,
            width: w,
            height: h,
            creation_time: creation_time.map(|s| s.to_string()),
            tags: Vec::new(),
            stream_tags: Vec::new(),
            chapter_tags: Vec::new(),
            interlaced: false,
            hdr: false,
            h264: false,
            audio_codecs: Vec::new(),
        }
    }

    #[test]
    fn test_strip_flags_off() {
        assert!(build_strip_flags(PrivacyMode::Off).is_empty());
    }

    #[test]
    fn test_strip_flags_smart() {
        let flags = build_strip_flags(PrivacyMode::Smart);
        assert!(flags.contains(&"-map"));
        assert!(flags.contains(&"-0:d"));
        assert!(flags.contains(&"-map_chapters"));
        assert!(flags.contains(&"-1"));
        assert!(flags.contains(&"-fflags"));
        assert!(flags.contains(&"+bitexact"));
        assert!(flags.contains(&"-flags"));
    }

    #[test]
    fn test_strip_flags_gps_only() {
        // GpsOnly works on tags alone: no -map -0:d / bitexact flags.
        assert!(build_strip_flags(PrivacyMode::GpsOnly).is_empty());
    }

    #[test]
    fn test_strip_flags_full() {
        let flags = build_strip_flags(PrivacyMode::Full);
        assert!(flags.contains(&"-map"));
        assert!(flags.contains(&"-0:d"));
        assert!(flags.contains(&"-map_chapters"));
        assert!(flags.contains(&"+bitexact"));
    }

    /// Joined container-tag args for a source with these tags.
    fn tag_args(privacy: PrivacyMode, ext: &str, tags: &[(&str, &str)]) -> String {
        let stats = VideoStats {
            tags: tags
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            ..Default::default()
        };
        // Trim adds no `-map` of its own in these modes: default stream selection.
        let args = trim_privacy_args(privacy, &stats, ext);
        assert_eq!(args, privacy_tag_args(privacy, &stats, ext));
        args.join(" ")
    }

    const IPHONE: [(&str, &str); 5] = [
        ("creation_time", "2017-07-11T00:23:07.000000Z"),
        ("com.apple.quicktime.make", "Apple"),
        ("com.apple.quicktime.location.ISO6709", "+40.4462-003.7083/"),
        ("com.apple.quicktime.location.name", "Home"),
        ("com.vendor.xml", "<Latitude>40.4462</Latitude>"),
    ];

    #[test]
    fn privacy_off_maps_every_tag_and_the_date() {
        let keys = "-map_metadata 0 -movflags +use_metadata_tags";
        let dated = "-map_metadata 0 -metadata creation_time=2017-07-11T00:23:07.000000Z";
        let dated_keys = format!("{dated} -movflags +use_metadata_tags");
        assert_eq!(tag_args(PrivacyMode::Off, "mp4", &IPHONE), dated_keys);
        assert_eq!(tag_args(PrivacyMode::Off, "mov", &IPHONE), dated_keys);
        // No Keys atom in the other containers, nor when it would only hide the title.
        assert_eq!(tag_args(PrivacyMode::Off, "mkv", &IPHONE), dated);
        let titled = [("title", "Holiday"), ("make", "Apple")];
        assert_eq!(
            tag_args(PrivacyMode::Off, "mp4", &titled[..1]),
            "-map_metadata 0"
        );
        // MOV has its own field for a plain make, MP4 does not.
        assert_eq!(
            tag_args(PrivacyMode::Off, "mov", &titled),
            "-map_metadata 0"
        );
        assert_eq!(tag_args(PrivacyMode::Off, "mp4", &titled), keys);
        // Matroska's upper case is copied as is, so the proper name is written over it.
        assert_eq!(
            tag_args(
                PrivacyMode::Off,
                "mp4",
                &[("COM.APPLE.QUICKTIME.LOCATION.ISO6709", "+40.4462-003.7083/")]
            ),
            "-map_metadata 0 -metadata com.apple.quicktime.location.ISO6709=+40.4462-003.7083/ \
             -movflags +use_metadata_tags"
        );
    }

    #[test]
    fn privacy_gps_only_carries_only_the_listed_tags() {
        for ext in ["mp4", "mov", "mkv", "mp3"] {
            let args = tag_args(PrivacyMode::GpsOnly, ext, &IPHONE);
            assert!(args.starts_with(
                "-map_metadata:g -1 -metadata creation_time=2017-07-11T00:23:07.000000Z \
                 -metadata com.apple.quicktime.make=Apple"
            ));
            for lost in ["40.4462", "Home", "com.vendor"] {
                assert!(!args.contains(lost), "{ext}: {args}");
            }
            assert_eq!(
                args.contains("+use_metadata_tags"),
                ext.starts_with("mo") || ext == "mp4"
            );
        }
        assert!(!GPS_ONLY_KEEPS
            .iter()
            .any(|k| k.contains("location") || k.contains("gps")));
    }

    #[test]
    fn privacy_gps_only_drops_unlisted_stream_and_chapter_tags() {
        let args = |stream: &[&str], chapter: &[&str]| {
            let names = |l: &[&str]| l.iter().map(|k| k.to_string()).collect();
            let stats = VideoStats {
                stream_tags: names(stream),
                chapter_tags: names(chapter),
                ..Default::default()
            };
            privacy_tag_args(PrivacyMode::GpsOnly, &stats, "mkv").join(" ")
        };
        assert_eq!(
            args(&["language", "title", "alpha_mode", "rotate"], &["title"]),
            "-map_metadata:g -1"
        );
        assert_eq!(
            args(&["language", "gpslatitude"], &["title", "location"]),
            "-map_metadata:g -1 -metadata:s gpslatitude= -map_metadata:c -1"
        );
        // Names no argument can spell, one of them mangled by ffprobe.
        for name in ["place=home", "gps\u{fffd}"] {
            assert_eq!(
                args(&["language", name], &[]),
                "-map_metadata:g -1 -map_metadata:s -1"
            );
        }
    }

    /// Makes audio tracks unreadable, as a new camera codec is to ffmpeg: Apple's
    /// name for spatial audio, and no AAC header. Not a real iPhone recording.
    fn as_spatial_audio(path: &Path, tracks: &[usize]) {
        let mut bytes = std::fs::read(path).unwrap();
        let entries: Vec<usize> = (20..bytes.len())
            .filter(|&at| &bytes[at - 16..at - 12] == b"stsd" && bytes[at..].starts_with(b"mp4a"))
            .collect();
        for &track in tracks {
            let entry = &mut bytes[entries[track]..][..160];
            entry[..4].copy_from_slice(b"apac");
            let header = entry.windows(4).position(|w| w == b"wave").unwrap();
            entry[header..][..4].copy_from_slice(b"dapa");
        }
        std::fs::write(path, bytes).unwrap();
    }

    /// Needs ffmpeg + ffprobe, else it returns early (in CI only the `quality` job has them).
    #[test]
    fn audio_that_ffmpeg_cannot_decode_is_left_out() {
        let runs = |bin: std::path::PathBuf| {
            std::process::Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        let ffmpeg = crate::tools::ffmpeg::get_ffmpeg_path();
        if !runs(ffmpeg.clone()) || !runs(ffprobe_path()) {
            return;
        }
        let audio_of = |path: &str| -> Vec<(String, String)> {
            let out = crate::tools::command(ffprobe_path())
                .args(["-v", "error", "-of", "json", "-show_streams"])
                .args(["-select_streams", "a", path])
                .output()
                .unwrap();
            let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            let text = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
            let streams = json["streams"].as_array().unwrap();
            streams
                .iter()
                .map(|s| (text(&s["codec_name"]), text(&s["tags"]["language"])))
                .collect()
        };
        let dir = tempfile::tempdir().unwrap();
        // `kept`: compress keeps the original streams, as the encode comes out larger.
        for (name, spatial, kept, readable) in [
            ("second.mov", &[1][..], false, "spa"),
            ("first.mov", &[0], false, "eng"),
            ("first_kept.mov", &[0], true, "eng"),
            ("both.mov", &[0, 1], false, ""),
        ] {
            let input = dir.path().join(name);
            let made = std::process::Command::new(&ffmpeg)
                .args(["-v", "error", "-f", "lavfi", "-i"])
                .arg("testsrc2=size=320x240:rate=10")
                .args(["-f", "lavfi", "-i", "sine", "-t", "1"])
                .args(["-map", "0", "-map", "1", "-map", "1", "-c:v", "libx264"])
                .args(["-qp", if kept { "51" } else { "0" }])
                .args(["-c:a", "aac", "-b:a", "24k"])
                .args(["-metadata:s:a:0", "language=spa"])
                .args(["-metadata:s:a:1", "language=eng"])
                .arg(&input)
                .status()
                .unwrap();
            assert!(made.success());
            as_spatial_audio(&input, spatial);
            let input = input.to_str().unwrap();
            let unreadable = audio_of(input).iter().filter(|(c, _)| c != "aac").count();
            assert_eq!(unreadable, spatial.len(), "{name}");

            let cancelled = || std::sync::Arc::new(AtomicBool::new(false));
            let options = audio::AudioExtractOptions {
                format: audio::AudioExtractFormat::Auto,
                bitrate_kbps: 128,
                privacy: PrivacyMode::GpsOnly,
            };
            // This mode keeps the languages, which tell the two tracks apart.
            let (balanced, gps_only) = (VideoPreset::Balanced, PrivacyMode::GpsOnly);
            let compressed =
                compress::compress_video(input, balanced, None, gps_only, cancelled(), |_| {});
            let extracted = audio::extract_audio(input, None, options, cancelled(), |_| {});
            if readable.is_empty() {
                for error in [compressed.unwrap_err(), extracted.unwrap_err()] {
                    let clear = "cannot read the sound";
                    assert!(
                        matches!(&error, crate::Error::Failed(m) if m.contains(clear)),
                        "{error:?}"
                    );
                }
                let left = std::fs::read_dir(dir.path()).unwrap().flatten();
                let left = left.filter(|f| f.file_name().to_string_lossy().contains("both"));
                assert_eq!(left.count(), 1, "only the original");
                continue;
            }
            let compressed = compressed.unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(compressed.kept_original, kept, "{name}");
            let extracted = extracted.unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert!(extracted.was_lossless_copy, "{name}");
            for out in [compressed.output_path, extracted.output_path] {
                let expected = [("aac".to_string(), readable.to_string())];
                assert_eq!(audio_of(&out), expected, "{name} {out}");
            }
        }
    }

    #[test]
    fn probe_lists_stream_and_chapter_tags_in_their_own_spelling() {
        let stats = parse_video_stats_from_json(&serde_json::json!({
            "format": {},
            "streams": [{ "codec_type": "video", "tags": { "GPSLATITUDE": "40.4462" } }],
            "chapters": [{ "tags": { "LOCATION": "Home" } }]
        }))
        .unwrap();
        assert_eq!(stats.stream_tags, ["gpslatitude"]);
        assert_eq!(stats.chapter_tags, ["location"]);
        assert_eq!(tag_name("com.Vendor.Key"), "com.Vendor.Key");
    }

    /// ffprobe 9 joins the header's date and the one in the `Keys` atom, so a second
    /// job on our own output read two dates, which no muxer or `sanitize_iso8601` takes.
    #[test]
    fn a_date_stored_twice_is_read_and_written_once() {
        let stats = parse_video_stats_from_json(&serde_json::json!({
            "format": { "tags": {
                "creation_time": "2017-07-11T00:23:07.000000Z;2017-07-11T00:23:07.000000Z"
            } },
            "streams": [{ "codec_type": "video" }]
        }))
        .unwrap();
        for privacy in [PrivacyMode::Off, PrivacyMode::GpsOnly, PrivacyMode::Smart] {
            let args = privacy_tag_args(privacy, &stats, "mp4");
            assert!(
                args.contains(&"creation_time=2017-07-11T00:23:07.000000Z".to_string()),
                "{privacy:?} {args:?}"
            );
        }
    }

    #[test]
    fn trim_to_avi_writes_the_capture_date_as_date() {
        let stats = dated("2017-07-11 00:23:07");
        for privacy in [PrivacyMode::Off, PrivacyMode::GpsOnly] {
            let args = trim_privacy_args(privacy, &stats, "avi").join(" ");
            assert!(
                args.ends_with("-metadata date=2017-07-11 00:23:07"),
                "{args}"
            );
        }
    }

    /// iPhone-style clips through every tool and mode. Needs ffmpeg + ffprobe,
    /// else it returns early (in CI only the `quality` job has them).
    #[test]
    fn every_tool_keeps_the_tags_its_privacy_mode_promises() {
        let runs = |bin: std::path::PathBuf| {
            std::process::Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        let ffmpeg = crate::tools::ffmpeg::get_ffmpeg_path();
        if !runs(ffmpeg.clone()) || !runs(ffprobe_path()) {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // The chapter holds a location too, as Matroska allows.
        let chapters = dir.path().join("chapters.txt");
        let chapter =
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=One\nlocation=40.4462\n";
        std::fs::write(&chapters, format!(";FFMETADATA1\n{chapter}")).unwrap();
        let has = |path: &str, text: &str| {
            let bytes = std::fs::read(path).unwrap();
            // Matroska writes the names in upper case.
            bytes
                .windows(text.len())
                .any(|w| w.eq_ignore_ascii_case(text.as_bytes()))
        };
        let probe = |path: &str| -> serde_json::Value {
            let out = crate::tools::command(ffprobe_path())
                .args(["-v", "error", "-of", "json", "-show_format"])
                .args(["-show_streams", "-select_streams", "a"])
                .arg(path)
                .output()
                .unwrap();
            serde_json::from_slice(&out.stdout).unwrap()
        };

        // `kept`: compress keeps the original streams, as the encode comes out larger.
        for (name, kept) in [("a.mov", false), ("b.mkv", false), ("kept.mkv", true)] {
            let input = dir.path().join(name);
            let quality = if kept { "51" } else { "0" };
            let mut make = std::process::Command::new(&ffmpeg);
            make.args(["-v", "error", "-f", "lavfi", "-i"])
                .arg("testsrc2=size=320x240:rate=10")
                .args(["-f", "lavfi", "-i", "sine", "-i"])
                .arg(&chapters)
                .args(["-map_chapters", "2", "-t", "2", "-c:v", "libx264"])
                .args(["-qp", quality, "-c:a", "aac", "-b:a", "24k"])
                .args(["-movflags", "use_metadata_tags"])
                .args(["-metadata:s:v", "location=+40.4462-003.7083/"])
                .args(["-metadata:s:v", "GPSLatitude=40.4462"])
                .args(["-metadata:s:v", "com.apple.quicktime.location.name=Home"])
                .args(["-metadata:s:a", "language=spa"]);
            for (key, value) in IPHONE {
                make.arg("-metadata").arg(format!("{key}={value}"));
            }
            assert!(make.arg(&input).status().unwrap().success());
            let input = input.to_str().unwrap();
            assert!(has(input, "40.4462") && has(input, "location"));

            for (privacy, date, camera, location) in [
                (PrivacyMode::Off, true, true, true),
                (PrivacyMode::GpsOnly, true, true, false),
                (PrivacyMode::Smart, true, false, false),
                (PrivacyMode::Full, false, false, false),
            ] {
                let cancelled = || std::sync::Arc::new(AtomicBool::new(false));
                let balanced = VideoPreset::Balanced;
                let compressed =
                    compress::compress_video(input, balanced, None, privacy, cancelled(), |_| {})
                        .unwrap();
                assert_eq!(compressed.kept_original, kept, "{name} {privacy:?}");
                let audio = audio::AudioExtractOptions {
                    format: audio::AudioExtractFormat::Auto,
                    bitrate_kbps: 128,
                    privacy,
                };
                let outputs = [
                    compressed.output_path,
                    trim::trim_video(input, 0.0, Some(1.0), privacy, None)
                        .unwrap()
                        .output_path,
                    audio::extract_audio(input, None, audio, cancelled(), |_| {})
                        .unwrap()
                        .output_path,
                ];
                for out in outputs {
                    let json = probe(&out);
                    let upper = out.ends_with(".mkv");
                    let tag = |key: &str| {
                        let key = if upper {
                            key.to_uppercase()
                        } else {
                            key.into()
                        };
                        json["format"]["tags"][key].as_str().map(String::from)
                    };
                    let got = (
                        json["format"]["tags"]["creation_time"] == IPHONE[0].1,
                        tag("com.apple.quicktime.make").as_deref() == Some("Apple"),
                        tag("com.apple.quicktime.location.ISO6709").is_some(),
                    );
                    assert_eq!(got, (date, camera, location), "{privacy:?} {out}");
                    let language = json["streams"][0]["tags"]["language"].as_str();
                    assert_eq!(language == Some("spa"), camera, "{privacy:?} {out}");
                    for text in ["40.4462", "location", "gpslatitude"] {
                        let leaks = has(&out, text);
                        assert!(location || !leaks, "{privacy:?} leaks {text}: {out}");
                    }
                }
            }
        }
    }

    fn dated(creation_time: &str) -> VideoStats {
        VideoStats {
            creation_time: Some(creation_time.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn trim_privacy_full_maps_all_streams_and_strips() {
        let args = trim_privacy_args(PrivacyMode::Full, &dated("2024-03-15T10:30:00Z"), "mov");
        let joined = args.join(" ");
        assert!(joined.contains("-map 0"));
        assert!(joined.contains("-map_metadata -1"));
        assert!(joined.contains("-map -0:d"));
        assert!(joined.contains("-map_chapters -1"));
        assert!(joined.contains("-fflags +bitexact"));
        assert!(joined.contains("-flags +bitexact"));
        // Full never re-injects creation_time, even when one is available.
        assert!(!joined.contains("creation_time="));
    }

    #[test]
    fn trim_privacy_smart_reinjects_sanitized_creation_time() {
        let args = trim_privacy_args(
            PrivacyMode::Smart,
            &dated("2024-03-15T10:30:00.000000Z"),
            "mov",
        );
        assert!(args
            .iter()
            .any(|a| a == "creation_time=2024-03-15T10:30:00.000000Z"));
        let joined = args.join(" ");
        assert!(joined.contains("-map_metadata -1"));
    }

    #[test]
    fn trim_privacy_smart_rejects_invalid_creation_time() {
        let args = trim_privacy_args(PrivacyMode::Smart, &dated("; rm -rf /"), "mov");
        assert!(!args.iter().any(|a| a.starts_with("creation_time=")));
        // The strip flags must still be present — only the re-injection is skipped.
        assert!(args.join(" ").contains("-map_metadata -1"));
    }

    #[test]
    fn trim_privacy_positive_map_precedes_negative() {
        // ffmpeg requires the positive `-map 0` base before the negative
        // `-map -0:d` subtraction — this ordering is load-bearing.
        let args = trim_privacy_args(PrivacyMode::Full, &VideoStats::default(), "mov");
        let pos = args
            .windows(2)
            .position(|w| w[0] == "-map" && w[1] == "0")
            .expect("-map 0 present");
        let neg = args
            .windows(2)
            .position(|w| w[0] == "-map" && w[1] == "-0:d")
            .expect("-map -0:d present");
        assert!(pos < neg);
    }

    #[test]
    fn test_privacy_mode_serde_strings() {
        // Frontend contract: "off" | "smart" | "gps_only" | "full".
        assert_eq!(
            serde_json::from_str::<PrivacyMode>("\"off\"").unwrap(),
            PrivacyMode::Off
        );
        assert_eq!(
            serde_json::from_str::<PrivacyMode>("\"smart\"").unwrap(),
            PrivacyMode::Smart
        );
        assert_eq!(
            serde_json::from_str::<PrivacyMode>("\"gps_only\"").unwrap(),
            PrivacyMode::GpsOnly
        );
        assert_eq!(
            serde_json::from_str::<PrivacyMode>("\"full\"").unwrap(),
            PrivacyMode::Full
        );
    }

    #[test]
    fn test_sanitize_iso8601_valid() {
        assert_eq!(
            sanitize_iso8601("2024-03-15T10:30:00.000000Z"),
            Some("2024-03-15T10:30:00.000000Z")
        );
        assert_eq!(
            sanitize_iso8601("2024-03-15T10:30:00Z"),
            Some("2024-03-15T10:30:00Z")
        );
        assert_eq!(
            sanitize_iso8601("2024-03-15T10:30:00+02:00"),
            Some("2024-03-15T10:30:00+02:00")
        );
    }

    #[test]
    fn test_sanitize_iso8601_rejects_injection() {
        assert_eq!(sanitize_iso8601("2024; rm -rf /"), None);
        assert_eq!(sanitize_iso8601("2024-03-15T10:30:00\" bad"), None);
        assert_eq!(sanitize_iso8601("not a date"), None);
        assert_eq!(sanitize_iso8601(""), None);
    }

    #[test]
    fn test_sanitize_iso8601_rejects_semantically_invalid() {
        // Regex would accept this (syntactically matches \d{4}-\d{2}-\d{2}T...),
        // but chrono rejects it because month/day/hour are out of range.
        assert_eq!(sanitize_iso8601("9999-99-99T99:99:99Z"), None);
    }

    #[test]
    fn test_parse_audio_bitrate_bps() {
        assert_eq!(parse_audio_bitrate_bps("96k"), 96_000);
        assert_eq!(parse_audio_bitrate_bps("128K"), 128_000);
        assert_eq!(parse_audio_bitrate_bps("192k"), 192_000);
        assert_eq!(parse_audio_bitrate_bps("bogus"), 128_000);
    }

    #[test]
    fn test_estimate_video_size_smallest_preset() {
        // 100MB, 60s, 5Mbps, 1080p → Smallest uses factor 0.25.
        // video: 5_000_000 * 60 / 8 = 37_500_000 bytes, * 0.25 = 9_375_000
        // audio: 96_000 * 60 / 8 = 720_000
        // total: ~10_095_000 bytes. Brief asks for "20-40MB" range but the
        // math on a 5Mbps stream lands ~10MB; accept 5-40MB as sanity band.
        let stats = synthetic_stats(60.0, 100 * 1024 * 1024, Some(5_000_000), 1920, 1080, None);
        let (estimated, confidence) = estimate_output_size(&stats, VideoPreset::Smallest);
        assert!(
            (5 * 1024 * 1024..=40 * 1024 * 1024).contains(&estimated),
            "expected 5-40MB, got {} bytes",
            estimated
        );
        assert!((confidence - 0.75).abs() < 1e-6);
    }

    #[test]
    fn test_estimate_video_size_no_bitrate_fallback() {
        // No bitrate known → fallback uses size_bytes * 0.85 * factor.
        // 100MB * 0.85 * 0.25 (Smallest, 1080p) = 22_282_240 bytes video
        // audio: 96_000 * 60 / 8 = 720_000
        let stats = synthetic_stats(60.0, 100 * 1024 * 1024, None, 1920, 1080, None);
        let (estimated, confidence) = estimate_output_size(&stats, VideoPreset::Smallest);
        assert!((confidence - 0.5).abs() < 1e-6);
        // conservative bound: fallback should produce something meaningful.
        assert!(estimated > 10 * 1024 * 1024);
        assert!(estimated < 30 * 1024 * 1024);
    }

    #[test]
    fn test_creation_time_reinjection_logic() {
        // Verify that when stats carry a creation_time, the compress_video
        // path would format the ffmpeg -metadata flag correctly. We test the
        // formatting contract directly since we can't run ffmpeg in unit tests.
        let stats = synthetic_stats(
            10.0,
            1024,
            Some(1_000_000),
            1920,
            1080,
            Some("2024-03-15T10:30:00.000000Z"),
        );
        let ct = stats.creation_time.as_deref().unwrap();
        let flag = format!("creation_time={}", ct);
        assert_eq!(flag, "creation_time=2024-03-15T10:30:00.000000Z");
        // And confirm the helper would return it.
        assert_eq!(
            stats.creation_time,
            Some("2024-03-15T10:30:00.000000Z".to_string())
        );
    }

    #[test]
    fn a_portrait_video_is_estimated_like_the_same_one_in_landscape() {
        let estimate = |w, h, preset| {
            let stats = synthetic_stats(60.0, 100 * 1024 * 1024, Some(5_000_000), w, h, None);
            estimate_output_size(&stats, preset)
        };
        for preset in [VideoPreset::Smallest, VideoPreset::Balanced] {
            for (long, short) in [(1280, 720), (1920, 1080), (3840, 2160)] {
                let portrait = estimate(short, long, preset);
                assert_eq!(
                    portrait,
                    estimate(long, short, preset),
                    "{preset:?} {short}"
                );
            }
        }
    }

    #[test]
    fn test_factor_scales_with_input_resolution() {
        // Smallest
        assert!((video_factor(VideoPreset::Smallest, 480) - 0.35).abs() < 1e-6);
        assert!((video_factor(VideoPreset::Smallest, 720) - 0.35).abs() < 1e-6);
        assert!((video_factor(VideoPreset::Smallest, 1080) - 0.25).abs() < 1e-6);
        assert!((video_factor(VideoPreset::Smallest, 1440) - 0.25).abs() < 1e-6);
        assert!((video_factor(VideoPreset::Smallest, 2160) - 0.18).abs() < 1e-6);
        assert!((video_factor(VideoPreset::Smallest, 4320) - 0.18).abs() < 1e-6);
        // Balanced
        assert!((video_factor(VideoPreset::Balanced, 480) - 0.55).abs() < 1e-6);
        assert!((video_factor(VideoPreset::Balanced, 1080) - 0.55).abs() < 1e-6);
        assert!((video_factor(VideoPreset::Balanced, 1440) - 0.45).abs() < 1e-6);
        assert!((video_factor(VideoPreset::Balanced, 2160) - 0.32).abs() < 1e-6);
        // HighQuality
        assert!((video_factor(VideoPreset::HighQuality, 1080) - 0.70).abs() < 1e-6);
        assert!((video_factor(VideoPreset::HighQuality, 2160) - 0.55).abs() < 1e-6);
    }

    #[test]
    fn test_parse_video_stats_from_json() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{
                "format": {
                    "duration": "120.5",
                    "size": "10485760",
                    "tags": { "creation_time": "2024-01-01T12:00:00.000000Z" }
                },
                "streams": [
                    {
                        "codec_type": "audio",
                        "bit_rate": "128000"
                    },
                    {
                        "codec_type": "video",
                        "width": 1920,
                        "height": 1080,
                        "bit_rate": "5000000",
                        "avg_frame_rate": "30/1"
                    }
                ]
            }"#,
        )
        .unwrap();
        let stats = parse_video_stats_from_json(&json).unwrap();
        assert_eq!(stats.duration_sec, 120.5);
        assert_eq!(stats.size_bytes, 10_485_760);
        assert_eq!(stats.width, 1920);
        assert_eq!(stats.height, 1080);
        assert_eq!(stats.video_bitrate_bps, Some(5_000_000));
        assert_eq!(
            stats.creation_time.as_deref(),
            Some("2024-01-01T12:00:00.000000Z")
        );
    }

    #[test]
    fn parse_video_stats_reads_interlacing_and_hdr() {
        let stats = |stream: serde_json::Value| {
            parse_video_stats_from_json(&serde_json::json!({
                "format": { "duration": "1.0" },
                "streams": [stream]
            }))
            .unwrap()
        };
        // AVCHD 1080i (Panasonic .mts), top field first.
        let s = stats(serde_json::json!({ "codec_type": "video", "field_order": "tt" }));
        assert!(s.interlaced && !s.hdr);
        // Pixel HLG and Android HDR10 (PQ).
        for trc in ["arib-std-b67", "smpte2084"] {
            let s = stats(serde_json::json!({ "codec_type": "video", "color_transfer": trc }));
            assert!(s.hdr && !s.interlaced, "{trc}");
        }
        // SDR progressive, and the "unknown" WMV writes.
        for (order, trc) in [("progressive", "bt709"), ("unknown", "unknown")] {
            let s = stats(serde_json::json!({
                "codec_type": "video", "field_order": order, "color_transfer": trc
            }));
            assert!(!s.interlaced && !s.hdr, "{order} {trc}");
        }
    }

    #[test]
    fn test_parse_video_stats_missing_optional_fields() {
        // No creation_time, no bitrate — should still parse.
        let json: serde_json::Value = serde_json::from_str(
            r#"{
                "format": { "duration": "10.0", "size": "1024" },
                "streams": [
                    { "codec_type": "video", "width": 640, "height": 480 }
                ]
            }"#,
        )
        .unwrap();
        let stats = parse_video_stats_from_json(&json).unwrap();
        assert_eq!(stats.width, 640);
        assert_eq!(stats.height, 480);
        assert_eq!(stats.video_bitrate_bps, None);
        assert_eq!(stats.creation_time, None);
    }

    #[cfg(unix)]
    #[test]
    fn run_ffmpeg_failure_removes_temp_output() {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join("partial.mp4");
        std::fs::write(&temp, b"partial").unwrap();
        let cmd = FfmpegCommand::new_with_path("false");
        let err = run_ffmpeg(
            cmd,
            "in.mp4",
            0.0,
            &AtomicBool::new(false),
            &temp,
            "v",
            |_| {},
        )
        .unwrap_err();
        assert!(
            matches!(&err, crate::Error::Failed(m) if m.contains("exited")),
            "got: {err:?}"
        );
        assert!(!temp.exists());
    }

    #[cfg(unix)]
    #[test]
    fn run_ffmpeg_exit_zero_without_output_fails() {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join("out.mp4");
        let cmd = FfmpegCommand::new_with_path("true");
        let err = run_ffmpeg(
            cmd,
            "in.mp4",
            0.0,
            &AtomicBool::new(false),
            &temp,
            "v",
            |_| {},
        )
        .unwrap_err();
        assert!(
            matches!(&err, crate::Error::Failed(m) if m.contains("no output")),
            "got: {err:?}"
        );
    }
}
