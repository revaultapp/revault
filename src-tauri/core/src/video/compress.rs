use ffmpeg_sidecar::command::FfmpegCommand;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::tools::ffmpeg::get_ffmpeg_path;

use super::{
    avchd::{can_copy, recording_date, stream_copy},
    privacy_tag_args, probe_video_stats, resolve_video_output_path, PrivacyMode, VideoPreset,
    VideoProgress,
};

#[derive(Debug, Serialize)]
pub struct VideoCompressionResult {
    pub input_path: String,
    pub output_path: String,
    pub original_size: u64,
    pub compressed_size: u64,
    /// The encode came out larger, so the original streams were copied
    /// instead (with the privacy mode's metadata removed).
    pub kept_original: bool,
}

/// HDR to SDR BT.709 on FFmpeg 8+ (the Apple Silicon sidecar has no zimg):
/// options of the scale filter, swscale's perceptual tone mapping.
const SWS_TONEMAP: &str =
    ":out_transfer=bt709:out_primaries=bt709:out_color_matrix=bt709:intent=perceptual";
/// The same on older builds with zimg (the Linux sidecar is FFmpeg 6.0.1).
const ZSCALE_TONEMAP: &str = ",zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p";

/// The tone-mapping step this ffmpeg can run, if any.
fn sdr_tonemap(ffmpeg: &Path) -> Option<&'static str> {
    let help = |filter: &str| {
        crate::tools::command(ffmpeg)
            .args(["-hide_banner", "-h", &format!("filter={filter}")])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    if help("scale").contains("perceptual") {
        Some(SWS_TONEMAP)
    } else if help("zscale").starts_with("Filter zscale") {
        Some(ZSCALE_TONEMAP)
    } else {
        None
    }
}

/// `-vf` of the encode: deinterlace field-coded sources, scale, then tone-map
/// HDR (`tonemap` from `sdr_tonemap`) when the output is 8-bit SDR.
pub(crate) fn build_video_filter(
    max_height: Option<u32>,
    interlaced: bool,
    tonemap: Option<&str>,
) -> String {
    // Note: lanczos is applied via -sws_flags in the caller, not here.
    // Embedding :flags= inside the filter chain fails on some FFmpeg builds.
    // The comma inside min() must be escaped as \, so FFmpeg's filter chain
    // parser doesn't treat it as a filter separator.
    // 4:2:0 encoders refuse odd sizes (a 161x121 clip fails in x264 and x265),
    // so both sides are rounded down to even, even when nothing is scaled.
    let scale = match max_height {
        Some(h) => format!("scale=-2:trunc(min({}\\,ih)/2)*2", h),
        None => "scale=trunc(iw/2)*2:trunc(ih/2)*2".to_string(),
    };
    // One frame per frame (25/30p from 1080i): field rate would double the size.
    let deinterlace = if interlaced {
        "bwdif=mode=send_frame,"
    } else {
        ""
    };
    format!("{deinterlace}{scale}{}", tonemap.unwrap_or(""))
}

pub fn compress_video(
    input_path: &str,
    preset: VideoPreset,
    output_dir: Option<&str>,
    privacy: PrivacyMode,
    cancelled: Arc<AtomicBool>,
    progress_cb: impl Fn(VideoProgress) + Send,
) -> Result<VideoCompressionResult, crate::Error> {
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
    // Single ffprobe call for both duration (progress %) and the tags to keep.
    // Probe failure is a hard error: a video we can't probe is one we can't reliably encode.
    let mut stats = probe_video_stats(input_path)
        .map_err(|e| format!("Cannot read video metadata for '{}': {}", input_path, e))?;
    // AVCHD cameras write the date only inside the H.264 stream, which the encode replaces.
    if stats.h264 && stats.creation_time.is_none() && privacy != PrivacyMode::Full {
        if let Some(date) = recording_date(Path::new(input_path)) {
            stats.tags.push(("creation_time".into(), date.clone()));
            stats.creation_time = Some(date);
        }
    }
    let total_duration = stats.duration_sec;

    if cancelled.load(Ordering::SeqCst) {
        return Err(crate::Error::Cancelled);
    }

    let ffmpeg_bin = get_ffmpeg_path();
    let mut cmd = FfmpegCommand::new_with_path(&ffmpeg_bin);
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

    // HDR (phone HLG, HDR10) in the 10-bit HEVC of High Quality stays HDR:
    // ffmpeg carries its PQ/HLG tags and mastering data over. The 8-bit H.264
    // presets cannot hold it, so they tone-map to SDR BT.709 and say so.
    let tonemap = if stats.hdr && !matches!(preset, VideoPreset::HighQuality) {
        // shortcut: an ffmpeg with neither (Homebrew's) keeps the old 8-bit
        // HDR-tagged encode; every pinned sidecar has one of the two.
        sdr_tonemap(&ffmpeg_bin)
    } else {
        None
    };
    if tonemap.is_some() {
        cmd.args(["-color_primaries", "bt709", "-color_trc", "bt709"]);
        cmd.args(["-colorspace", "bt709"]);
    }
    // -sws_flags must come before -vf to apply to the scale filter
    cmd.arg("-sws_flags").arg("lanczos");
    cmd.arg("-vf").arg(build_video_filter(
        preset.max_height(),
        stats.interlaced,
        tonemap,
    ));

    // Stream selection and privacy args, shared by the encode and by the
    // lossless copy that replaces an encode which came out larger.
    let add_privacy_args = |cmd: &mut FfmpegCommand, ext: &str| {
        cmd.args(["-map", "0:v:0", "-map", "0:a?"]); // audio is optional: videos without it won't fail
        cmd.args(privacy_tag_args(privacy, &stats, ext));
    };
    add_privacy_args(&mut cmd, "mp4");

    cmd.codec_audio("aac")
        .arg("-b:a")
        .arg(preset.audio_bitrate())
        .arg("-movflags")
        .arg("+faststart")
        .output(&temp_output_str);

    super::run_ffmpeg(
        cmd,
        input_path,
        total_duration,
        &cancelled,
        &temp_output,
        "v",
        progress_cb,
    )?;

    let compressed_size = std::fs::metadata(&temp_output)
        .map_err(|e| format!("FFmpeg produced no output — encoding likely failed: {}", e))?
        .len();

    // The original streams keep their own container: MP4 cannot carry every
    // camera codec (H.263, WMV3, DV), so the kept copy is never forced into it.
    let kept_path = resolve_video_output_path(input_path, output_dir, "_compressed", false)?;
    let kept_file = PathBuf::from(&kept_path);
    // The larger encode is delivered when the original could still hold a location.
    if compressed_size >= original_size && can_copy(&kept_file, stats.h264, privacy) {
        let _ = std::fs::remove_file(&temp_output);
        let (output_path, output_file) = (kept_path, kept_file);
        let temp_output =
            crate::paths::temporary_output_path(&output_file, "Output", "video", "mp4")?;
        // A byte copy only fits when the container stays (an input without extension ends in .mp4).
        let same_container = Path::new(input_path)
            .extension()
            .is_some_and(|e| output_file.extension() == Some(e));
        if matches!(privacy, PrivacyMode::Off) && same_container {
            std::fs::copy(input_path, &temp_output).map_err(|e| e.to_string())?;
        } else {
            // A byte copy would bring back the location and tags the user
            // asked to drop: copy the streams losslessly.
            let mut copy = FfmpegCommand::new_with_path(get_ffmpeg_path());
            copy.input(input_path).overwrite();
            let ext = output_file.extension().and_then(|e| e.to_str());
            add_privacy_args(&mut copy, ext.unwrap_or_default());
            copy.arg("-c").arg("copy");
            stream_copy(
                copy,
                input_path,
                &temp_output,
                stats.h264,
                privacy,
                &cancelled,
            )?;
        }
        let kept_size = std::fs::metadata(&temp_output)
            .map_err(|e| format!("FFmpeg produced no output — copy likely failed: {}", e))?
            .len();
        crate::paths::install_temp_output(&temp_output, &output_file, "output")?;
        return Ok(VideoCompressionResult {
            input_path: input_path.to_string(),
            output_path,
            original_size,
            compressed_size: kept_size,
            kept_original: true,
        });
    }

    crate::paths::install_temp_output(&temp_output, &output_file, "output")?;

    Ok(VideoCompressionResult {
        input_path: input_path.to_string(),
        output_path,
        original_size,
        compressed_size,
        kept_original: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_video_filter() {
        assert_eq!(
            build_video_filter(Some(720), false, None),
            "scale=-2:trunc(min(720\\,ih)/2)*2"
        );
        assert_eq!(
            build_video_filter(Some(1080), false, None),
            "scale=-2:trunc(min(1080\\,ih)/2)*2"
        );
        assert_eq!(
            build_video_filter(None, false, None),
            "scale=trunc(iw/2)*2:trunc(ih/2)*2"
        );
        // AVCHD 1080i: deinterlaced before scaling.
        assert_eq!(
            build_video_filter(Some(720), true, None),
            "bwdif=mode=send_frame,scale=-2:trunc(min(720\\,ih)/2)*2"
        );
        // HDR on FFmpeg 8: the scale filter itself tone-maps.
        assert_eq!(
            build_video_filter(None, false, Some(SWS_TONEMAP)),
            format!("scale=trunc(iw/2)*2:trunc(ih/2)*2{SWS_TONEMAP}")
        );
        // HDR on zimg builds: a zscale chain after the scale, ending 4:2:0.
        let f = build_video_filter(Some(1080), true, Some(ZSCALE_TONEMAP));
        assert!(f.starts_with("bwdif=mode=send_frame,scale=-2:"), "{f}");
        assert!(
            f.ends_with(",zscale=t=bt709:m=bt709:r=tv,format=yuv420p"),
            "{f}"
        );
    }

    /// Needs ffmpeg + ffprobe, else it returns early (in CI only the `quality` job has them).
    #[test]
    fn compress_video_odd_dimensions_encodes_at_even_size() {
        let ffmpeg = get_ffmpeg_path();
        let runs = |bin: PathBuf| {
            std::process::Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !runs(ffmpeg.clone()) || !runs(crate::tools::ffmpeg::ffprobe_path()) {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // Lossless FFV1 holds odd sizes and is big, so every preset really re-encodes.
        let input = dir.path().join("odd.mkv");
        let made = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg("testsrc2=size=161x121:rate=10")
            .args(["-t", "1", "-c:v", "ffv1"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(made.success());

        for preset in [VideoPreset::Balanced, VideoPreset::HighQuality] {
            let result = compress_video(
                input.to_str().unwrap(),
                preset,
                None,
                PrivacyMode::Off,
                Arc::new(AtomicBool::new(false)),
                |_| {},
            )
            .unwrap_or_else(|e| panic!("{preset:?}: {e:?}"));
            assert!(!result.kept_original, "{preset:?}");
            let stats = super::super::probe_video_stats(&result.output_path).unwrap();
            assert_eq!((stats.width, stats.height), (160, 120), "{preset:?}");
        }
    }

    /// Needs ffmpeg + ffprobe, else it returns early (in CI only the `quality` job has them).
    #[test]
    fn interlaced_hdr_source_is_tone_mapped_in_8_bit_and_stays_hdr_in_hevc() {
        let ffmpeg = get_ffmpeg_path();
        let runs = |bin: PathBuf| {
            std::process::Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !runs(ffmpeg.clone()) || !runs(crate::tools::ffmpeg::ffprobe_path()) {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // A 1080i-style HLG clip: lossless FFV1 so every preset really re-encodes.
        let input = dir.path().join("hlg_interlaced.mkv");
        let made = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg("testsrc2=size=320x240:rate=25")
            .args(["-t", "1", "-vf"])
            .arg("setparams=field_mode=tff:color_trc=arib-std-b67:color_primaries=bt2020:colorspace=bt2020nc")
            .args(["-c:v", "ffv1", "-pix_fmt", "yuv420p10le"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(made.success());
        let probe = |p: &str| super::super::probe_video_stats(p).unwrap();
        let source = probe(input.to_str().unwrap());
        assert!(source.hdr && source.interlaced);

        let compress = |preset| {
            let r = compress_video(
                input.to_str().unwrap(),
                preset,
                None,
                PrivacyMode::Off,
                Arc::new(AtomicBool::new(false)),
                |_| {},
            )
            .unwrap_or_else(|e| panic!("{preset:?}: {e:?}"));
            assert!(!r.kept_original, "{preset:?}");
            probe(&r.output_path)
        };
        // Both run the deinterlace + scale (+ tone map) chain: ffmpeg accepts it.
        let sdr = compress(VideoPreset::Balanced);
        // Homebrew's ffmpeg can do neither tone mapping; every pinned sidecar can one.
        if sdr_tonemap(&ffmpeg).is_some() {
            assert!(!sdr.hdr, "8-bit H.264 must come out SDR BT.709");
        }
        let hdr = compress(VideoPreset::HighQuality);
        assert!(hdr.hdr, "10-bit HEVC keeps HLG");
    }

    /// Needs ffmpeg + ffprobe, else it returns early (in CI only the `quality` job has them).
    #[test]
    fn kept_original_still_drops_location_when_privacy_is_on() {
        let tools_run = |bin: PathBuf| {
            std::process::Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !tools_run(get_ffmpeg_path()) || !tools_run(crate::tools::ffmpeg::ffprobe_path()) {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("tiny.mov"); // mov writes the location tag, like iPhones
                                                 // A worst-quality 1 s clip: any preset re-encodes it larger.
        let made = std::process::Command::new(get_ffmpeg_path())
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=128x128:rate=10",
            ])
            .args([
                "-t",
                "1",
                "-c:v",
                "libx264",
                "-crf",
                "51",
                "-preset",
                "ultrafast",
            ])
            .args(["-metadata", "location=+40.4462-003.7083/"])
            // ...and the one an AVCHD camera writes inside the H.264 stream.
            .args([
                "-bsf:v",
                concat!(
                    "h264_metadata=sei_user_data=17ee8c60-f84d-11d9-8cd6-0800200c9a66",
                    "+MDPM+41.3874+002.1686"
                ),
            ])
            .arg(&input)
            .status()
            .unwrap();
        assert!(made.success());
        let has = |file: &[u8], text: &[u8]| file.windows(text.len()).any(|w| w == text);
        let original = std::fs::read(&input).unwrap();
        assert!(has(&original, b"+40.4462") && has(&original, b"+41.3874"));

        let result = compress_video(
            input.to_str().unwrap(),
            VideoPreset::Balanced,
            None,
            PrivacyMode::Smart,
            Arc::new(AtomicBool::new(false)),
            |_| {},
        )
        .unwrap();

        assert!(result.kept_original);
        let out = std::fs::read(&result.output_path).unwrap();
        assert!(!has(&out, b"+40.4462"), "location leaked");
        assert!(!has(&out, b"+41.3874"), "location in the stream leaked");
        assert_eq!(result.compressed_size, out.len() as u64);
    }

    /// An AVCHD-like clip: its date is only in the camera's message inside the
    /// stream, next to a made-up location.
    /// Needs ffmpeg + ffprobe, else it returns early (in CI only the `quality` job has them).
    #[test]
    fn avchd_recording_date_reaches_the_encode_without_the_location() {
        let runs = |bin: PathBuf| {
            std::process::Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !runs(get_ffmpeg_path()) || !runs(crate::tools::ffmpeg::ffprobe_path()) {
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
        let (camera, dated) = (path("camera.mts"), path("dated.mov"));
        // Near-lossless, so the encode is smaller and is the one delivered.
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x240:rate=25",
            "-t",
            "1",
            "-c:v",
            "libx264",
            "-qp",
            "1",
            "-preset",
            "ultrafast",
            "-bsf:v",
            concat!(
                "h264_metadata=aud=insert:sei_user_data=17ee8c60-f84d-11d9-8cd6-0800200c9a66",
                "+MDPM\x03\x18\x12\x20\x13\x07\x19\x18\x01\x33\x35L40.4"
            ),
            "-mpegts_m2ts_mode",
            "1",
            &camera,
        ]);
        let date = "creation_time=2020-01-02T03:04:05Z";
        ffmpeg(&["-i", &camera, "-c", "copy", "-metadata", date, &dated]);

        let from_camera = Some("2013-07-17T16:33:35.000000Z");
        let from_container = Some("2020-01-02T03:04:05.000000Z");
        for privacy in [
            PrivacyMode::Off,
            PrivacyMode::GpsOnly,
            PrivacyMode::Smart,
            PrivacyMode::Full,
        ] {
            for (input, expected) in [(&camera, from_camera), (&dated, from_container)] {
                let source = std::fs::read(input).unwrap();
                assert!(source.windows(4).any(|w| w == b"40.4"));
                let result = compress_video(
                    input,
                    VideoPreset::Balanced,
                    None,
                    privacy,
                    Arc::new(AtomicBool::new(false)),
                    |_| {},
                )
                .unwrap();
                assert!(!result.kept_original);
                let out = probe_video_stats(&result.output_path).unwrap();
                let expected = expected.filter(|_| privacy != PrivacyMode::Full);
                assert_eq!(out.creation_time.as_deref(), expected, "{privacy:?}");
                let out = std::fs::read(&result.output_path).unwrap();
                assert!(!out.windows(4).any(|w| w == b"40.4"), "{privacy:?} leaked");
            }
        }
    }

    /// Needs ffmpeg + ffprobe, else it returns early (in CI only the `quality` job has them).
    #[test]
    fn kept_original_webm_stays_a_real_webm() {
        let ffmpeg = get_ffmpeg_path();
        let runs = |bin: PathBuf| {
            std::process::Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        if !runs(ffmpeg.clone()) || !runs(crate::tools::ffmpeg::ffprobe_path()) {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("tiny.webm");
        // A worst-quality VP9 clip: the H.264 encode comes out larger, so the original is kept.
        let made = std::process::Command::new(ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=128x128:rate=10",
            ])
            .args(["-t", "1", "-c:v", "libvpx-vp9", "-crf", "63", "-b:v", "0"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(made.success());

        let result = compress_video(
            input.to_str().unwrap(),
            VideoPreset::Balanced,
            None,
            PrivacyMode::Off,
            Arc::new(AtomicBool::new(false)),
            |_| {},
        )
        .unwrap();

        assert!(result.kept_original);
        assert!(result.output_path.ends_with("tiny_compressed.webm"));
        // The kept copy is the original WebM (EBML magic), not an MP4 rewrap.
        let out = std::fs::read(&result.output_path).unwrap();
        assert_eq!(&out[..4], [0x1A, 0x45, 0xDF, 0xA3]);
    }
}
