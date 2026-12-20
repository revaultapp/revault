//! The tools, one module per family, and the input and output types they share.
//!
//! Every input field has a doc comment: it becomes the parameter's description, which
//! is how a model picks values (checked by `every_tool_and_parameter_is_described`).

mod duplicates;
mod images;
mod pdf;
mod privacy;
mod review;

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
        + ReVault::review_router()
}

fn yes() -> bool {
    true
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
            succeeded: ok().count(),
            failed: results.len() - ok().count(),
            saved_bytes: ok()
                .map(|r| r.input_bytes as i64 - r.output_bytes as i64)
                .sum(),
            results,
        })
    }
}
