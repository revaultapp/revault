//! The tools, one module per family, and the input and output types they share.
//!
//! Every input field has a doc comment: it becomes the parameter's description, which
//! is how a model picks values (checked by `every_tool_and_parameter_is_described`).

mod duplicates;
mod images;
mod pdf;
mod pdf_pages;
mod privacy;
mod review;
mod video;

use crate::plan::Plan;
use crate::server::ReVault;
use revault_core::image::compress;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::Json;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Every tool. rmcp lists them sorted by name, the deterministic order the spec asks for.
pub(crate) fn router() -> ToolRouter<ReVault> {
    ReVault::images_router()
        + ReVault::duplicates_router()
        + ReVault::privacy_router()
        + ReVault::pdf_router()
        + ReVault::pdf_pages_router()
        + ReVault::review_router()
        + ReVault::video_router()
}

fn yes() -> bool {
    true
}

/// The message of a cancellable core job's error.
fn message(e: revault_core::Error) -> String {
    match e {
        revault_core::Error::Cancelled => "cancelled".into(),
        revault_core::Error::Failed(m) => m,
    }
}

/// Size and quality trade-off.
// Serialize, on this and the other input enums, only lets the schema show the default.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum Preset {
    /// Smallest files; visible loss on close inspection.
    Smallest,
    /// Good for sharing and the web.
    #[default]
    Balanced,
    /// Close to the original; larger files.
    HighQuality,
}

impl Preset {
    fn core(self) -> compress::QualityPreset {
        match self {
            Preset::Smallest => compress::QualityPreset::Smallest,
            Preset::Balanced => compress::QualityPreset::Balanced,
            Preset::HighQuality => compress::QualityPreset::HighQuality,
        }
    }
}

#[derive(Serialize, JsonSchema)]
struct FileResult {
    input: String,
    /// The new file. Absent when this file failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<String>,
    input_bytes: u64,
    output_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

impl FileResult {
    fn new(
        input: String,
        output: String,
        input_bytes: u64,
        output_bytes: u64,
        error: Option<String>,
    ) -> Self {
        Self {
            output: error.is_none().then_some(output),
            input,
            input_bytes,
            output_bytes,
            note: None,
            error,
        }
    }
}

#[derive(Serialize, JsonSchema)]
struct BatchOutput {
    /// True when nothing was written: each result's `output` is the file a real run would create.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dry_run: bool,
    succeeded: usize,
    failed: usize,
    /// Bytes saved over the files that succeeded (negative if they grew).
    saved_bytes: i64,
    results: Vec<FileResult>,
}

impl BatchOutput {
    fn new(results: Vec<FileResult>) -> Json<Self> {
        let ok = || results.iter().filter(|r| r.error.is_none());
        Json(Self {
            dry_run: false,
            succeeded: ok().count(),
            failed: results.len() - ok().count(),
            saved_bytes: ok()
                .map(|r| r.input_bytes as i64 - r.output_bytes as i64)
                .sum(),
            results,
        })
    }

    /// The dry-run answer: for each input, the file `output` names (one `Plan` per call).
    fn planned(files: &[String], mut output: impl FnMut(&mut Plan, &str) -> String) -> Json<Self> {
        Self::try_planned(files, |plan, f| Ok(output(plan, f)))
    }

    /// `planned` for a tool that refuses some files: `output` gives the real run's error.
    fn try_planned(
        files: &[String],
        mut output: impl FnMut(&mut Plan, &str) -> Result<String, String>,
    ) -> Json<Self> {
        let mut plan = Plan::default();
        let results: Vec<_> = files
            .iter()
            .map(|f| {
                let (output, error) = match output(&mut plan, f) {
                    Ok(output) => (output, None),
                    Err(e) => (String::new(), Some(e)),
                };
                let size = std::fs::metadata(f).map_or(0, |m| m.len());
                FileResult::new(f.clone(), output, size, 0, error)
            })
            .collect();
        Json(Self {
            dry_run: true,
            succeeded: 0,
            failed: results.iter().filter(|r| r.error.is_some()).count(),
            saved_bytes: 0,
            results,
        })
    }
}

/// The result of a tool that writes one file.
#[derive(Serialize, JsonSchema)]
struct FileOutput {
    /// True when nothing was written: `output` is the file a real run would create.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dry_run: bool,
    /// The new file.
    output: String,
    output_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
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

    fn written(output: String, output_bytes: u64, note: Option<String>) -> Json<Self> {
        Json(Self {
            dry_run: false,
            output,
            output_bytes,
            note,
        })
    }
}

/// The result of a tool that writes several files (one per page).
#[derive(Serialize, JsonSchema)]
struct FilesOutput {
    /// True when nothing was written: `outputs` are the files a real run would create.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dry_run: bool,
    /// The new files, in page order.
    outputs: Vec<String>,
}
