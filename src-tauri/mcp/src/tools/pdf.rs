//! PDF tools.

use super::{yes, BatchOutput, FileResult};
use crate::server::ReVault;
use revault_core::pdf;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{tool, tool_router, Json};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

#[derive(Deserialize, JsonSchema)]
struct PdfOptimizeParams {
    /// Absolute paths of PDF files. At most 1000 per call.
    paths: Vec<String>,
    /// Re-encode embedded images to shrink the file.
    #[serde(default = "yes")]
    compress_images: bool,
    /// Remove author, title, producer and XMP metadata.
    #[serde(default = "yes")]
    strip_metadata: bool,
    /// Absolute path of a folder for the new files. Omit to write each next to its original.
    output_dir: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
struct PdfMergeParams {
    /// Absolute paths of the PDF files, in page order.
    paths: Vec<String>,
    /// Absolute path of a folder for the merged PDF. Omit to write it next to the first file.
    output_dir: Option<String>,
}

/// Page size of the PDF.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum PageSize {
    /// Each page takes its image's size.
    #[default]
    Fit,
    /// A4 paper, image centered.
    A4,
    /// US Letter paper, image centered.
    Letter,
}

#[derive(Deserialize, JsonSchema)]
struct ImagesToPdfParams {
    /// Absolute paths of image files or folders, in page order; a folder means the
    /// images inside it.
    paths: Vec<String>,
    /// For folders in `paths`: also take images in their subfolders.
    #[serde(default)]
    recursive: bool,
    /// Page size of the PDF.
    #[serde(default)]
    page_size: PageSize,
    /// Absolute path of a folder for the PDF. Omit to write it next to the first image.
    output_dir: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct PdfOutput {
    output: String,
    output_bytes: u64,
    pages: usize,
}

#[tool_router(router = pdf_router, vis = "pub(crate)")]
impl ReVault {
    /// Make PDFs smaller: recompress streams and embedded images, and strip document
    /// metadata. Writes new files; originals are never changed. Not for password-protected PDFs.
    #[tool(annotations(
        title = "Optimize PDFs",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn optimize_pdfs(
        &self,
        Parameters(p): Parameters<PdfOptimizeParams>,
        ct: CancellationToken,
    ) -> Result<Json<BatchOutput>, String> {
        let jail = self.jail.clone();
        self.job(ct, move |_| {
            let files = jail.paths(&p.paths)?;
            let output_dir = jail.output_dir(p.output_dir.as_deref())?;
            let options = pdf::optimize::PdfOptions {
                strip_metadata: p.strip_metadata,
                compress_streams: true,
                compress_images: p.compress_images,
            };
            let results = pdf::optimize::process_batch(&files, output_dir.as_deref(), options);
            Ok(BatchOutput::new(
                results
                    .into_iter()
                    .map(|r| {
                        FileResult::new(
                            r.input_path,
                            r.output_path,
                            r.original_size,
                            r.output_size,
                            r.error,
                        )
                    })
                    .collect(),
            ))
        })
        .await
    }

    /// Combine several PDFs into one new PDF, pages in the order of `paths`.
    #[tool(annotations(
        title = "Merge PDFs",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn merge_pdfs(
        &self,
        Parameters(p): Parameters<PdfMergeParams>,
        ct: CancellationToken,
    ) -> Result<Json<PdfOutput>, String> {
        let jail = self.jail.clone();
        self.job(ct, move |_| {
            let files = jail.paths(&p.paths)?;
            let output_dir = jail.output_dir(p.output_dir.as_deref())?;
            let r = pdf::merge_split::merge_pdfs(&files, output_dir.as_deref())
                .map_err(|e| e.to_string())?;
            Ok(Json(PdfOutput {
                output: r.output_path,
                output_bytes: r.output_size,
                pages: r.page_count,
            }))
        })
        .await
    }

    /// Make one new PDF from images, one page per image, in the order of `paths`.
    #[tool(annotations(
        title = "Images to PDF",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn images_to_pdf(
        &self,
        Parameters(p): Parameters<ImagesToPdfParams>,
        ct: CancellationToken,
    ) -> Result<Json<PdfOutput>, String> {
        let jail = self.jail.clone();
        self.job(ct, move |_| {
            let files = jail.images(&p.paths, p.recursive)?;
            let output_dir = jail.output_dir(p.output_dir.as_deref())?;
            let page_size = match p.page_size {
                PageSize::Fit => pdf::from_images::PageSize::Fit,
                PageSize::A4 => pdf::from_images::PageSize::A4,
                PageSize::Letter => pdf::from_images::PageSize::Letter,
            };
            let options = pdf::from_images::ImagesToPdfOptions {
                page_size,
                margin: pdf::from_images::PageMargin::None,
            };
            let r = pdf::from_images::images_to_pdf(&files, output_dir.as_deref(), options)
                .map_err(|e| e.to_string())?;
            Ok(Json(PdfOutput {
                output: r.output_path,
                output_bytes: r.output_size,
                pages: r.page_count,
            }))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::testing::{fixture, s};

    #[tokio::test]
    async fn pdf_tools_build_merge_and_optimize() {
        let f = fixture();
        let to_pdf = ImagesToPdfParams {
            paths: vec![s(&f.root.join("photos"))],
            recursive: false,
            page_size: PageSize::A4,
            output_dir: Some(s(&f.root)),
        };
        let Json(first) = f
            .server
            .images_to_pdf(Parameters(to_pdf), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(first.pages, 3);
        let merge = PdfMergeParams {
            paths: vec![first.output.clone(), first.output.clone()],
            output_dir: None,
        };
        let Json(merged) = f
            .server
            .merge_pdfs(Parameters(merge), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(merged.pages, 6);
        let optimize = PdfOptimizeParams {
            paths: vec![merged.output],
            compress_images: true,
            strip_metadata: true,
            output_dir: None,
        };
        let Json(out) = f
            .server
            .optimize_pdfs(Parameters(optimize), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out.succeeded, 1);
    }
}
