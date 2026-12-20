//! PDF tools.

use super::{yes, BatchOutput, FileResult, FilesOutput};
use crate::plan::{page_count, per_page, same_ext, Plan};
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
    /// Write nothing; return the files a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, JsonSchema)]
struct PdfMergeParams {
    /// Absolute paths of the PDF files, in page order.
    paths: Vec<String>,
    /// Absolute path of a folder for the merged PDF. Omit to write it next to the first file.
    output_dir: Option<String>,
    /// Write nothing; return the files a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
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
    /// Write nothing; return the files a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, JsonSchema)]
struct OnePdfParams {
    /// Absolute path of the file.
    path: String,
    /// Absolute path of a folder for the new files. Omit to write them next to the original.
    output_dir: Option<String>,
    /// Write nothing; return the files a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

#[derive(Deserialize, JsonSchema)]
struct ExtractPagesParams {
    /// Absolute path of the PDF.
    path: String,
    /// First page to keep, counting from 1.
    start: u32,
    /// Last page to keep (inclusive).
    end: u32,
    /// Absolute path of a folder for the new PDF. Omit to write it next to the original.
    output_dir: Option<String>,
    /// Write nothing; return the file a real run would create, after the same checks.
    #[serde(default)]
    dry_run: bool,
}

#[derive(Serialize, JsonSchema)]
struct PdfOutput {
    /// True when nothing was written: `output` is the file a real run would create.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dry_run: bool,
    output: String,
    output_bytes: u64,
    pages: usize,
}

impl PdfOutput {
    /// The dry-run answer of a tool that makes one PDF named after the first input.
    fn planned(files: &[String], dir: Option<String>, suffix: &str, pages: usize) -> Json<Self> {
        Json(Self {
            dry_run: true,
            output: Plan::default().output(&files[0], dir.as_deref(), suffix, "pdf"),
            output_bytes: 0,
            pages,
        })
    }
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
            if p.dry_run {
                let dir = output_dir.as_deref();
                return Ok(BatchOutput::planned(&files, |plan, f| {
                    plan.output(f, dir, "_private", same_ext(f, "pdf"))
                }));
            }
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
            if p.dry_run {
                return Ok(PdfOutput::planned(&files, output_dir, "_merged", 0));
            }
            let r = pdf::merge_split::merge_pdfs(&files, output_dir.as_deref())
                .map_err(|e| e.to_string())?;
            Ok(Json(PdfOutput {
                dry_run: false,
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
            if p.dry_run {
                return Ok(PdfOutput::planned(&files, output_dir, "_scan", files.len()));
            }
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
                dry_run: false,
                output: r.output_path,
                output_bytes: r.output_size,
                pages: r.page_count,
            }))
        })
        .await
    }
    /// Turn a Word document (.docx) into a PDF, on this computer. Use it to share or print a
    /// document as PDF. Writes `<name>.pdf` (a free name if taken); the .docx is not changed.
    #[tool(annotations(
        title = "Word to PDF",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn docx_to_pdf(
        &self,
        Parameters(p): Parameters<OnePdfParams>,
        ct: CancellationToken,
    ) -> Result<Json<PdfOutput>, String> {
        let jail = self.jail.clone();
        self.job(ct, move |_| {
            let input = jail.path(&p.path)?;
            let dir = jail.output_dir(p.output_dir.as_deref())?;
            if p.dry_run {
                return Ok(PdfOutput::planned(&[input], dir, "", 0));
            }
            let r =
                pdf::from_docx::docx_to_pdf(&input, dir.as_deref()).map_err(|e| e.to_string())?;
            Ok(Json(PdfOutput {
                dry_run: false,
                output: r.output_path,
                output_bytes: r.output_size,
                pages: r.page_count,
            }))
        })
        .await
    }

    /// Split a PDF into one new PDF per page (`<name>_page_<n>.pdf`). The original is not
    /// changed. To keep only some pages in one file, use extract_pdf_pages.
    #[tool(annotations(
        title = "Split a PDF into pages",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn split_pdf(
        &self,
        Parameters(p): Parameters<OnePdfParams>,
        ct: CancellationToken,
    ) -> Result<Json<FilesOutput>, String> {
        let jail = self.jail.clone();
        self.job(ct, move |_| {
            let input = jail.path(&p.path)?;
            let dir = jail.output_dir(p.output_dir.as_deref())?;
            let outputs = if p.dry_run {
                per_page(&input, dir.as_deref(), 1..=page_count(&input)?, "pdf")
            } else {
                let mode = pdf::merge_split::SplitMode::EachPage;
                pdf::merge_split::split_pdf(&input, mode, dir.as_deref())
                    .map_err(|e| e.to_string())?
            };
            Ok(Json(FilesOutput {
                dry_run: p.dry_run,
                outputs,
            }))
        })
        .await
    }

    /// Copy a range of pages of a PDF into one new PDF (`<name>_pages_<start>-<end>.pdf`).
    /// The original is not changed. To drop, reorder or rotate pages, use organize_pdf.
    #[tool(annotations(
        title = "Extract PDF pages",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    async fn extract_pdf_pages(
        &self,
        Parameters(p): Parameters<ExtractPagesParams>,
        ct: CancellationToken,
    ) -> Result<Json<PdfOutput>, String> {
        let jail = self.jail.clone();
        self.job(ct, move |_| {
            let input = jail.path(&p.path)?;
            let dir = jail.output_dir(p.output_dir.as_deref())?;
            let pages = (p.end + 1).saturating_sub(p.start) as usize;
            if p.dry_run {
                let count = page_count(&input)?;
                if p.start < 1 || p.end < p.start || p.end > count {
                    return Err(format!(
                        "page range {}-{} out of bounds (document has {count} pages)",
                        p.start, p.end
                    ));
                }
                let suffix = format!("_pages_{}-{}", p.start, p.end);
                return Ok(PdfOutput::planned(&[input], dir, &suffix, pages));
            }
            let mode = pdf::merge_split::SplitMode::Range {
                start: p.start,
                end: p.end,
            };
            let output = pdf::merge_split::split_pdf(&input, mode, dir.as_deref())
                .map_err(|e| e.to_string())?
                .remove(0);
            let output_bytes = std::fs::metadata(&output).map_or(0, |m| m.len());
            Ok(Json(PdfOutput {
                dry_run: false,
                output,
                output_bytes,
                pages,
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
            dry_run: false,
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
            dry_run: false,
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
            dry_run: false,
        };
        let Json(out) = f
            .server
            .optimize_pdfs(Parameters(optimize), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out.succeeded, 1);
    }

    #[tokio::test]
    async fn pdf_dry_runs_name_what_the_real_runs_write() {
        let f = fixture();
        let photos = f.root.join("photos");
        std::fs::write(photos.join("a_scan.pdf"), b"taken").unwrap();
        let mut seen = Vec::new();
        for dry_run in [true, false] {
            let to_pdf = ImagesToPdfParams {
                paths: vec![s(&photos.join("a.png")), s(&photos.join("b.png"))],
                recursive: false,
                page_size: PageSize::Fit,
                output_dir: None,
                dry_run,
            };
            let Json(pdf) = f
                .server
                .images_to_pdf(Parameters(to_pdf), CancellationToken::new())
                .await
                .unwrap();
            let input = s(&photos.join("a_scan.pdf"));
            let merge = PdfMergeParams {
                paths: vec![input.clone(), input.clone()],
                output_dir: Some(s(&f.root)),
                dry_run,
            };
            let optimize = PdfOptimizeParams {
                paths: vec![input],
                compress_images: true,
                strip_metadata: true,
                output_dir: Some(s(&f.root)),
                dry_run,
            };
            let ct = CancellationToken::new;
            // a_scan.pdf is not a real PDF: merge and optimize fail for real, so only
            // their dry runs are checked here; images_to_pdf is checked both ways.
            if dry_run {
                let Json(m) = f.server.merge_pdfs(Parameters(merge), ct()).await.unwrap();
                let Json(o) = f
                    .server
                    .optimize_pdfs(Parameters(optimize), ct())
                    .await
                    .unwrap();
                assert!(m.output.ends_with("a_scan_merged.pdf"), "{}", m.output);
                let out = o.results[0].output.as_deref().unwrap();
                assert!(out.ends_with("a_scan_private.pdf"), "{out}");
                assert!(!std::path::Path::new(&m.output).exists());
            }
            assert_eq!((pdf.dry_run, pdf.pages), (dry_run, 2));
            seen.push(pdf.output);
        }
        assert!(seen[0].ends_with("a_scan_2.pdf"), "{seen:?}");
        assert_eq!(seen[0], seen[1]);
    }

    /// Builds a 3-page PDF from the fixture's photos.
    async fn three_pages(f: &crate::server::testing::Fixture) -> String {
        let to_pdf = ImagesToPdfParams {
            paths: vec![s(&f.root.join("photos"))],
            recursive: false,
            page_size: PageSize::Fit,
            output_dir: Some(s(&f.root)),
            dry_run: false,
        };
        let ct = CancellationToken::new();
        let Json(pdf) = f
            .server
            .images_to_pdf(Parameters(to_pdf), ct)
            .await
            .unwrap();
        pdf.output
    }

    #[tokio::test]
    async fn split_extract_and_docx_dry_runs_match_the_real_runs() {
        let f = fixture();
        let input = three_pages(&f).await;
        let stem = std::path::Path::new(&input)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        std::fs::write(f.root.join(format!("{stem}_page_2.pdf")), b"taken").unwrap();
        let name = |p: &str| {
            std::path::Path::new(p)
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        };
        let mut runs = Vec::new();
        for dry_run in [true, false] {
            let one = || OnePdfParams {
                path: input.clone(),
                output_dir: None,
                dry_run,
            };
            let ct = CancellationToken::new;
            let Json(split) = f.server.split_pdf(Parameters(one()), ct()).await.unwrap();
            let range = ExtractPagesParams {
                path: input.clone(),
                start: 2,
                end: 3,
                output_dir: None,
                dry_run,
            };
            let Json(part) = f
                .server
                .extract_pdf_pages(Parameters(range), ct())
                .await
                .unwrap();
            assert_eq!(
                (split.dry_run, part.dry_run, part.pages),
                (dry_run, dry_run, 2)
            );
            let mut names: Vec<_> = split.outputs.iter().map(|o| name(o)).collect();
            names.push(name(&part.output));
            runs.push(names);
        }
        assert_eq!(runs[0], runs[1]);
        assert_eq!(runs[0][1], format!("{stem}_page_2_2.pdf"));
        assert_eq!(runs[0][3], format!("{stem}_pages_2-3.pdf"));

        let docx = OnePdfParams {
            path: s(&f.root.join("photos/a.png")),
            output_dir: None,
            dry_run: true,
        };
        std::fs::write(f.root.join("photos/a.pdf"), b"taken").unwrap();
        let Json(plan) = f
            .server
            .docx_to_pdf(Parameters(docx), CancellationToken::new())
            .await
            .unwrap();
        assert!(plan.output.ends_with("a_2.pdf"), "{}", plan.output);
        let bad = ExtractPagesParams {
            path: input,
            start: 2,
            end: 9,
            output_dir: None,
            dry_run: true,
        };
        let err = f
            .server
            .extract_pdf_pages(Parameters(bad), CancellationToken::new())
            .await;
        assert!(err.err().unwrap().contains("out of bounds"));
    }
}
