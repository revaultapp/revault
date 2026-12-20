//! Video: compress, trim, extract audio, export a GIF. They need FFmpeg (and gifski for
//! GIFs), which the app installs; see `engines`.

use super::{message, FileOutput, Preset};
use crate::engines;
use crate::plan::Plan;
use crate::server::{Progress, ReVault};
use revault_core::{gif, video};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, Json, RoleServer};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Which metadata the new file keeps.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum Privacy {
    /// Remove location, device and every other tag, data track and chapter; keep the
    /// recording date. The app's default.
    #[default]
    Smart,
    /// Remove only the location.
    GpsOnly,
    /// Remove everything, the recording date too.
    Full,
    /// Keep all metadata.
    Off,
}

impl Privacy {
    fn core(self) -> video::PrivacyMode {
        match self {
            Privacy::Smart => video::PrivacyMode::Smart,
            Privacy::GpsOnly => video::PrivacyMode::GpsOnly,
            Privacy::Full => video::PrivacyMode::Full,
            Privacy::Off => video::PrivacyMode::Off,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
struct CompressVideoParams {
    /// Absolute path of the video file (MP4, MOV, MKV, WebM, AVI, ...).
    path: String,
    /// Size and quality trade-off.
    #[serde(default)]
    preset: Preset,
    /// Which metadata the new file keeps.
    #[serde(default)]
    privacy: Privacy,
    /// Absolute path of a folder for the new file. Omit to write it next to the original.
    output_dir: Option<String>,
    /// Write nothing; return the file a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, JsonSchema)]
struct TrimVideoParams {
    /// Absolute path of the video file.
    path: String,
    /// Start of the part to keep, in seconds from the beginning, e.g. 12.5.
    start_sec: f64,
    /// End of the part to keep, in seconds. Omit to keep until the end.
    end_sec: Option<f64>,
    /// Which metadata the new file keeps.
    #[serde(default)]
    privacy: Privacy,
    /// Absolute path of a folder for the new file. Omit to write it next to the original.
    output_dir: Option<String>,
    /// Write nothing; return the file a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

/// Audio file type.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum AudioFormat {
    /// Copy the audio as is into .m4a when it is AAC (no quality loss); otherwise MP3.
    #[default]
    Auto,
    /// Always MP3 at `bitrate_kbps`.
    Mp3,
}

fn default_bitrate() -> u32 {
    192
}

#[derive(Deserialize, JsonSchema)]
struct ExtractAudioParams {
    /// Absolute path of the video file.
    path: String,
    /// Audio file type.
    #[serde(default)]
    format: AudioFormat,
    /// MP3 bitrate in kbps, 64 to 320. Ignored when the audio is copied as is.
    #[serde(default = "default_bitrate")]
    bitrate_kbps: u32,
    /// Which metadata the new file keeps.
    #[serde(default)]
    privacy: Privacy,
    /// Absolute path of a folder for the new file. Omit to write it next to the original.
    output_dir: Option<String>,
    /// Write nothing; return the file a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

fn default_fps() -> u32 {
    15
}
fn default_width() -> u32 {
    480
}
fn default_quality() -> u8 {
    80
}

#[derive(Deserialize, JsonSchema)]
struct ExportGifParams {
    /// Absolute path of the video file.
    path: String,
    /// Start of the clip, in seconds.
    start_sec: f32,
    /// End of the clip, in seconds; at most 15 seconds after `start_sec`.
    end_sec: f32,
    /// Frames per second: 10, 15 or 24.
    #[serde(default = "default_fps")]
    fps: u32,
    /// Width in pixels: 320, 480, 640, 720 or 1080; the height keeps the proportions.
    #[serde(default = "default_width")]
    width: u32,
    /// Quality from 1 to 100; lower is smaller.
    #[serde(default = "default_quality")]
    quality: u8,
    /// Absolute path of a folder for the GIF. Omit to write it next to the video.
    output_dir: Option<String>,
    /// Write nothing; return the file a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

/// The lowercase extension a stream copy keeps (core `resolve_video_output_path`); a
/// re-encode always writes MP4.
fn kept_ext(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map_or_else(|| "mp4".into(), str::to_lowercase)
}

#[tool_router(router = video_router, vis = "pub(crate)")]
impl ReVault {
    /// Make a video smaller (H.264/H.265 MP4) and remove its private metadata. Use it before
    /// sharing or to save space. Long: reports progress and stops when cancelled. Writes a
    /// new `_compressed.mp4`; if that would be larger, the original streams are kept in their
    /// own container instead (`_compressed.<original extension>`).
    /// Needs the video engine installed from the ReVault app.
    #[tool(annotations(
        title = "Compress a video",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn compress_video(
        &self,
        Parameters(p): Parameters<CompressVideoParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<Json<FileOutput>, String> {
        let progress = Progress::new(&ctx, "compressing video");
        let jail = self.jail.clone();
        self.job(ctx.ct, move |cancel| {
            let input = jail.path(&p.path)?;
            let dir = jail.output_dir(p.output_dir.as_deref())?;
            engines::require_ffmpeg()?;
            if p.dry_run {
                let mut out = FileOutput::planned(&input, dir.clone(), "_compressed", "mp4");
                let ext = kept_ext(&input);
                if ext != "mp4" {
                    let kept = FileOutput::planned(&input, dir, "_compressed", &ext).0.output;
                    out.0.note = Some(format!(
                        "if the MP4 would be larger than the original, the original streams are kept instead, as {kept}"
                    ));
                }
                return Ok(out);
            }
            let preset = match p.preset {
                Preset::Smallest => video::VideoPreset::Smallest,
                Preset::Balanced => video::VideoPreset::Balanced,
                Preset::HighQuality => video::VideoPreset::HighQuality,
            };
            let r = video::compress::compress_video(
                &input,
                preset,
                dir.as_deref(),
                p.privacy.core(),
                cancel.clone(),
                move |v| progress.report(v.percent as f64, 100.0),
            )
            .map_err(message)?;
            let note = r
                .kept_original
                .then(|| "the encode came out larger: the original streams were kept, with the chosen metadata removed".into());
            Ok(FileOutput::written(r.output_path, r.compressed_size, note))
        })
        .await
    }

    /// Cut a video to a start and end time without re-encoding (fast, no quality loss), and
    /// remove its private metadata. Writes a new `_trimmed` file in the same format.
    /// Needs the video engine installed from the ReVault app.
    #[tool(annotations(
        title = "Trim a video",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn trim_video(
        &self,
        Parameters(p): Parameters<TrimVideoParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<Json<FileOutput>, String> {
        let jail = self.jail.clone();
        self.job(ctx.ct, move |_| {
            let input = jail.path(&p.path)?;
            let dir = jail.output_dir(p.output_dir.as_deref())?;
            engines::require_ffmpeg()?;
            if p.dry_run {
                let ext = kept_ext(&input);
                return Ok(FileOutput::planned(&input, dir, "_trimmed", &ext));
            }
            let r = video::trim::trim_video(
                &input,
                p.start_sec,
                p.end_sec,
                p.privacy.core(),
                dir.as_deref(),
            )
            .map_err(message)?;
            let size = std::fs::metadata(&r.output_path).map_or(0, |m| m.len());
            Ok(FileOutput::written(r.output_path, size, None))
        })
        .await
    }

    /// Save a video's soundtrack as an audio file (.m4a copied as is when possible, else
    /// .mp3), without private metadata. Use it for music, talks or voice notes. Writes a new
    /// `_audio` file. Needs the video engine installed from the ReVault app.
    #[tool(annotations(
        title = "Extract the audio of a video",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn extract_audio(
        &self,
        Parameters(p): Parameters<ExtractAudioParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<Json<FileOutput>, String> {
        let progress = Progress::new(&ctx, "extracting audio");
        let jail = self.jail.clone();
        self.job(ctx.ct, move |cancel| {
            let input = jail.path(&p.path)?;
            let dir = jail.output_dir(p.output_dir.as_deref())?;
            engines::require_ffmpeg()?;
            let format = match p.format {
                AudioFormat::Auto => video::audio::AudioExtractFormat::Auto,
                AudioFormat::Mp3 => video::audio::AudioExtractFormat::Mp3,
            };
            if p.dry_run {
                let auto = matches!(p.format, AudioFormat::Auto);
                let mut out =
                    FileOutput::planned(&input, dir, "_audio", if auto { "m4a" } else { "mp3" });
                if auto {
                    out.0.note = Some("if the audio track is not AAC, the file is .mp3".into());
                }
                return Ok(out);
            }
            let options = video::audio::AudioExtractOptions {
                format,
                bitrate_kbps: p.bitrate_kbps,
                privacy: p.privacy.core(),
            };
            let r = video::audio::extract_audio(
                &input,
                dir.as_deref(),
                options,
                cancel.clone(),
                move |v| progress.report(v.percent as f64, 100.0),
            )
            .map_err(message)?;
            let note = r
                .was_lossless_copy
                .then(|| "audio copied as is, no quality loss".into());
            Ok(FileOutput::written(r.output_path, r.output_size, note))
        })
        .await
    }

    /// Make an animated GIF from up to 15 seconds of a video. Use it for short loops to
    /// share in chats or docs. Writes a new `_gif.gif` file. Needs the video and GIF engines
    /// installed from the ReVault app.
    #[tool(annotations(
        title = "Export a GIF from a video",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn export_gif(
        &self,
        Parameters(p): Parameters<ExportGifParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<Json<FileOutput>, String> {
        let progress = Progress::new(&ctx, "encoding GIF");
        let jail = self.jail.clone();
        self.job(ctx.ct, move |cancel| {
            let input = jail.path(&p.path)?;
            let dir = jail.output_dir(p.output_dir.as_deref())?;
            let options = gif::GifOptions {
                start_sec: p.start_sec,
                end_sec: p.end_sec,
                fps: p.fps,
                width: p.width,
                quality: p.quality,
            };
            options.validate()?;
            let app_data = engines::require_gifski()?;
            if p.dry_run {
                return Ok(FileOutput::planned(&input, dir, "_gif", "gif"));
            }
            let r = gif::export_gif(
                &app_data,
                &input,
                dir.as_deref(),
                options,
                cancel.clone(),
                move |g| progress.report(g.percent as f64, 100.0),
            )
            .map_err(message)?;
            let note = format!(
                "{}x{} px, {} fps, {:.1} s",
                r.width, r.height, r.fps, r.duration_sec
            );
            Ok(FileOutput::written(r.output_path, r.size_bytes, Some(note)))
        })
        .await
    }
}

impl FileOutput {
    /// The dry-run answer of a tool that writes one file named after its input.
    fn planned(input: &str, dir: Option<String>, suffix: &str, ext: &str) -> Json<Self> {
        Json(Self {
            dry_run: true,
            output: Plan::default().output(input, dir.as_deref(), suffix, ext),
            output_bytes: 0,
            note: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_copies_keep_the_lowercase_container() {
        assert_eq!(kept_ext("/v/clip.MOV"), "mov");
        assert_eq!(kept_ext("/v/clip.webm"), "webm");
        assert_eq!(kept_ext("/v/clip"), "mp4");
    }
}
