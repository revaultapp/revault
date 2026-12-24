use ffmpeg_sidecar::command::FfmpegCommand;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use crate::tools::ffmpeg::get_ffmpeg_path;

use super::{
    avchd::stream_copy, probe_video_stats, resolve_video_output_path, trim_privacy_args,
    PrivacyMode,
};

#[derive(Debug, Serialize)]
pub struct VideoTrimResult {
    pub input_path: String,
    pub output_path: String,
}

/// Resolves and validates a trim range against the real media duration.
/// Returns the resolved end time (`duration_sec` when `end_sec` is `None`).
/// `duration_sec <= 0.0` means ffprobe couldn't determine a duration — range
/// checks against it are skipped (mirrors how `compress_video` treats an
/// unknown duration for progress reporting).
fn resolve_trim_range(
    start_sec: f64,
    end_sec: Option<f64>,
    duration_sec: f64,
) -> Result<f64, String> {
    if start_sec < 0.0 {
        return Err("Start time must be non-negative".to_string());
    }
    let end = end_sec.unwrap_or(duration_sec);
    if end <= start_sec {
        return Err(format!(
            "End time ({:.2}s) must be after start time ({:.2}s)",
            end, start_sec
        ));
    }
    if duration_sec > 0.0 {
        if start_sec >= duration_sec {
            return Err(format!(
                "Start time ({:.2}s) is beyond the video's duration ({:.2}s)",
                start_sec, duration_sec
            ));
        }
        if end > duration_sec {
            return Err(format!(
                "End time ({:.2}s) exceeds the video's duration ({:.2}s)",
                end, duration_sec
            ));
        }
    }
    Ok(end)
}

/// Formats `(start_sec, end_sec)` into the `-ss`/`-t` argument strings.
/// `-t` is a *duration* (end - start), not `-to` — as an input option `-to`
/// is interpreted relative to the input's own timeline, not to `-ss`, which
/// would silently produce the wrong cut. `-t` after `-ss` is unambiguous.
fn trim_time_args(start_sec: f64, end_sec: f64) -> (String, String) {
    (
        format!("{:.3}", start_sec),
        format!("{:.3}", end_sec - start_sec),
    )
}

pub fn trim_video(
    input_path: &str,
    start_sec: f64,
    end_sec: Option<f64>,
    privacy: PrivacyMode,
    output_dir: Option<&str>,
) -> Result<VideoTrimResult, crate::Error> {
    crate::paths::validate_input_path(input_path, false)?;

    let stats = probe_video_stats(input_path)
        .map_err(|e| format!("Cannot read video metadata for '{}': {}", input_path, e))?;
    let end = resolve_trim_range(start_sec, end_sec, stats.duration_sec)?;

    let output_path = resolve_video_output_path(input_path, output_dir, "_trimmed", false)?;
    let output_file = PathBuf::from(&output_path);
    let temp_output = crate::paths::temporary_output_path(&output_file, "Output", "video", "mp4")?;

    let (ss, duration) = trim_time_args(start_sec, end);
    let ext = output_file.extension().and_then(|e| e.to_str());
    let privacy_args = trim_privacy_args(privacy, &stats, ext.unwrap_or_default());
    let ffmpeg_bin = get_ffmpeg_path();
    let mut cmd = FfmpegCommand::new_with_path(ffmpeg_bin);
    // Fast/lossless trim: `-c copy` repackages the existing stream without
    // re-encoding, so the cut lands on the nearest keyframe at or before
    // `start_sec` rather than the exact requested frame. A frame-accurate
    // cut would require re-encoding (drop `-c copy`, add e.g. `-c:v libx264
    // -crf 20 -c:a aac`) — deliberately not implemented here; this is the
    // fast/lossless path only, matching what's needed today. Privacy args
    // are container-level (metadata/stream selection), so the copy stays
    // lossless in every mode; `avchd` then removes what the stream itself holds.
    cmd.arg("-ss")
        .arg(ss)
        .input(input_path)
        .overwrite()
        .arg("-t")
        .arg(duration)
        .arg("-c")
        .arg("copy");
    for arg in &privacy_args {
        cmd.arg(arg);
    }
    match ext {
        // AVCHD .mts is BDAV (192-byte packets), the only MPEG-TS flavour that
        // carries the camera's PGS subtitles: as plain TS they turned into a
        // bin_data stream. ffmpeg picks this mode by itself only for .m2ts.
        Some("mts") => {
            cmd.arg("-mpegts_m2ts_mode").arg("1");
        }
        // Compact cameras write the MPEG-1/2 sequence header only once, at the
        // start: a cut without it has no decodable video. Repeat it.
        Some("mpg" | "mpeg") => {
            cmd.arg("-bsf:v").arg("dump_extra=freq=keyframe");
        }
        _ => {}
    }
    // Normalizes the output's first timestamp to zero. Without this, a
    // copy-trim that lands mid-GOP can leave a non-zero starting PTS,
    // which some players render as a black flash / AV desync at the
    // start of playback.
    cmd.arg("-avoid_negative_ts").arg("make_zero");

    // A stream copy is quick and not cancellable: no progress, never cancelled.
    stream_copy(
        cmd,
        input_path,
        &temp_output,
        stats.h264,
        privacy,
        &AtomicBool::new(false),
    )?;

    crate::paths::install_temp_output(&temp_output, &output_file, "output")?;

    Ok(VideoTrimResult {
        input_path: input_path.to_string(),
        output_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_resolve_trim_output_path_uses_trimmed_suffix() {
        let result = resolve_video_output_path("/tmp/clip.mp4", None, "_trimmed", false).unwrap();
        let expected = Path::new("/tmp")
            .join("clip_trimmed.mp4")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);
    }

    #[test]
    fn test_resolve_trim_output_path_does_not_clobber_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("clip_trimmed.mp4");
        std::fs::write(&existing, b"existing").unwrap();

        let result = resolve_video_output_path(
            "/tmp/clip.mp4",
            Some(dir.path().to_str().unwrap()),
            "_trimmed",
            false,
        )
        .unwrap();
        let expected = std::fs::canonicalize(dir.path())
            .unwrap()
            .join("clip_trimmed_2.mp4")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);
        assert_eq!(std::fs::read(&existing).unwrap(), b"existing");
    }

    #[test]
    fn test_resolve_trim_output_path_preserves_mov_container() {
        // trim_video uses `-c copy` (no re-encode) — the mov→mp4 remux that
        // compress_video relies on must NOT apply here, since copying a
        // ProRes stream from .mov into an .mp4 muxer fails outright.
        let result = resolve_video_output_path("/tmp/clip.mov", None, "_trimmed", false).unwrap();
        let expected = Path::new("/tmp")
            .join("clip_trimmed.mov")
            .to_string_lossy()
            .to_string();
        assert_eq!(result, expected);
    }

    #[test]
    fn test_trim_time_args_formats_ss_and_duration() {
        let (ss, duration) = trim_time_args(5.0, 12.5);
        assert_eq!(ss, "5.000");
        assert_eq!(duration, "7.500");
    }

    #[test]
    fn test_resolve_trim_range_defaults_end_to_duration() {
        let end = resolve_trim_range(2.0, None, 30.0).unwrap();
        assert_eq!(end, 30.0);
    }

    #[test]
    fn test_resolve_trim_range_explicit_end_within_duration() {
        let end = resolve_trim_range(2.0, Some(10.0), 30.0).unwrap();
        assert_eq!(end, 10.0);
    }

    #[test]
    fn test_resolve_trim_range_rejects_negative_start() {
        let err = resolve_trim_range(-1.0, Some(10.0), 30.0).unwrap_err();
        assert!(err.contains("non-negative"));
    }

    #[test]
    fn test_resolve_trim_range_rejects_start_at_or_after_end() {
        let err = resolve_trim_range(10.0, Some(10.0), 30.0).unwrap_err();
        assert!(err.contains("must be after"));

        let err = resolve_trim_range(15.0, Some(10.0), 30.0).unwrap_err();
        assert!(err.contains("must be after"));
    }

    #[test]
    fn test_resolve_trim_range_rejects_start_beyond_duration() {
        let err = resolve_trim_range(40.0, Some(45.0), 30.0).unwrap_err();
        assert!(err.contains("beyond the video's duration"));
    }

    #[test]
    fn test_resolve_trim_range_rejects_end_beyond_duration() {
        let err = resolve_trim_range(2.0, Some(45.0), 30.0).unwrap_err();
        assert!(err.contains("exceeds the video's duration"));
    }

    #[test]
    fn test_resolve_trim_range_skips_duration_checks_when_duration_unknown() {
        // duration_sec == 0.0 means ffprobe couldn't determine it — only the
        // start < end invariant should still be enforced.
        let end = resolve_trim_range(5.0, Some(20.0), 0.0).unwrap();
        assert_eq!(end, 20.0);
    }

    fn ffmpeg_and_ffprobe_run() -> bool {
        [get_ffmpeg_path(), crate::tools::ffmpeg::ffprobe_path()]
            .iter()
            .all(|bin| {
                std::process::Command::new(bin)
                    .arg("-version")
                    .output()
                    .is_ok_and(|o| o.status.success())
            })
    }

    /// Needs ffmpeg + ffprobe, else it returns early (in CI only the `quality` job has them).
    #[test]
    fn trims_a_real_clip_and_cleans_up_a_failed_one() {
        if !ffmpeg_and_ffprobe_run() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("clip.mp4");
        let made = std::process::Command::new(get_ffmpeg_path())
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=64x64:rate=10",
            ])
            .args(["-t", "2", "-c:v", "libx264", "-preset", "ultrafast"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(made.success());

        let r = trim_video(
            input.to_str().unwrap(),
            0.5,
            Some(1.5),
            PrivacyMode::Off,
            None,
        )
        .unwrap();
        assert_eq!(
            Path::new(&r.output_path),
            dir.path().join("clip_trimmed.mp4")
        );
        assert!(std::fs::metadata(&r.output_path).unwrap().len() > 0);

        // Not a video: ffprobe finds no duration, ffmpeg fails, nothing is left behind.
        let bogus = dir.path().join("bogus.mp4");
        std::fs::write(&bogus, b"not a video").unwrap();
        assert!(trim_video(
            bogus.to_str().unwrap(),
            0.0,
            Some(1.0),
            PrivacyMode::Off,
            None
        )
        .is_err());
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left.len(), 3, "{left:?}"); // clip, clip_trimmed, bogus
    }

    /// An AVCHD-like clip whose MDPM messages hold a date and, in a tag nobody
    /// documents, a made-up location. In .mpg the pack headers cut some of them.
    /// Needs ffmpeg + ffprobe, else it returns early (in CI only the `quality` job has them).
    #[test]
    fn trim_removes_the_location_inside_an_avchd_stream() {
        if !ffmpeg_and_ffprobe_run() {
            return;
        }
        let ffmpeg = |args: &[&str]| {
            let run = std::process::Command::new(get_ffmpeg_path())
                .args(["-v", "error", "-y"])
                .args(args)
                .output()
                .unwrap();
            assert!(run.status.success(), "{run:?}");
        };
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
        let source = path("source.mts");
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=128x96:rate=25",
            "-t",
            "24",
            "-c:v",
            "libx264",
            "-g",
            "2",
            "-flags",
            "+ilme+ildct",
            "-bsf:v",
            concat!(
                "h264_metadata=aud=insert:sei_user_data=17ee8c60-f84d-11d9-8cd6-0800200c9a66",
                "+MDPM\x03\x18DATE\x19TIMEL40.4"
            ),
            "-mpegts_m2ts_mode",
            "1",
            &source,
        ]);

        for ext in ["mts", "mpg", "mp4", "wmv"] {
            let input = path(&format!("clip.{ext}"));
            ffmpeg(&["-i", &source, "-c", "copy", &input]);
            // The bare H.264 stream, free of the headers that can cut a message.
            let trimmed_stream = |privacy| {
                // Not from 0: a .mpg cut later can start on a frame without a timestamp.
                let r = trim_video(&input, 1.0, Some(21.0), privacy, None)?;
                let stream = format!("{}.h264", r.output_path);
                ffmpeg(&["-i", &r.output_path, "-c", "copy", &stream]);
                Ok::<_, crate::Error>(std::fs::read(stream).unwrap())
            };
            let count =
                |s: &[u8], text: &[u8]| s.windows(text.len()).filter(|w| *w == text).count();

            let off = trimmed_stream(PrivacyMode::Off).unwrap();
            let messages = count(&off, b"L40.4");
            assert!(messages > 200, "{ext}: {messages}");
            for (privacy, dates) in [
                (PrivacyMode::GpsOnly, messages),
                (PrivacyMode::Smart, messages),
                (PrivacyMode::Full, 0),
            ] {
                if ext == "wmv" {
                    // Refused, with nothing left behind.
                    assert!(trimmed_stream(privacy).is_err());
                    continue;
                }
                let out = trimmed_stream(privacy).unwrap();
                assert_eq!(
                    count(&out, b"40.4"),
                    0,
                    "{ext} {privacy:?} leaked the location"
                );
                assert_eq!(count(&out, b"\x18DATE\x19TIME"), dates, "{ext} {privacy:?}");
                assert_eq!(out.len(), off.len(), "{ext} {privacy:?}");
            }
        }
        let left = std::fs::read_dir(dir.path()).unwrap();
        let left = left.filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_str()
                .unwrap()
                .starts_with('.')
        });
        assert_eq!(left.count(), 0, "temporary files left");
    }
}
