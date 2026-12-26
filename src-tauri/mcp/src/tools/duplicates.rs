//! Duplicate detection, exact and similar. Read-only: removing copies goes to the app.

use super::yes;
use crate::server::{Progress, ReVault};
use revault_core::dedupe;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, Json, RoleServer};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Duplicate groups returned per call; the app shows them all.
const MAX_GROUPS: usize = 200;

/// What counts as a duplicate.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default)]
#[serde(rename_all = "snake_case")]
enum DupMode {
    /// Byte-identical files (SHA-256).
    #[default]
    Exact,
    /// Visually similar photos too (perceptual hash), e.g. resized or re-saved copies.
    Similar,
}

#[derive(Deserialize, JsonSchema)]
struct DuplicatesParams {
    /// Absolute paths of the folders to search together.
    folders: Vec<String>,
    /// Also search subfolders.
    #[serde(default = "yes")]
    recursive: bool,
    /// What counts as a duplicate.
    #[serde(default)]
    mode: DupMode,
}

#[derive(Serialize, JsonSchema)]
struct DupFile {
    path: String,
    bytes: u64,
}

#[derive(Serialize, JsonSchema)]
struct DupGroup {
    /// 0 for identical files; higher means less alike.
    distance: u32,
    /// The file ReVault keeps comes first (best resolution, then sharpness, then size); the
    /// rest are its copies.
    files: Vec<DupFile>,
}

#[derive(Serialize, JsonSchema)]
struct DuplicatesOutput {
    files_scanned: usize,
    group_count: usize,
    /// Bytes freed by keeping only the first file of each group, over all groups.
    reclaimable_bytes: u64,
    /// At most 200 groups; `group_count` has the total.
    groups: Vec<DupGroup>,
    /// Not checked: could not be read or, with mode "similar", opened as images. A copy of one
    /// may not be in `groups`.
    unreadable_files: usize,
    not_downloaded: u32,
    skipped_libraries: u32,
    next_step: String,
}

impl DuplicatesOutput {
    fn new(r: dedupe::FindDuplicatesResult) -> Self {
        let reclaimable_bytes = r
            .groups
            .iter()
            .flat_map(|g| g.files.iter().skip(1)) // keeper first
            .map(|f| f.size)
            .sum();
        let next_step = if r.groups.is_empty() && !r.errors.is_empty() {
            "No duplicates found among the files that could be checked; `unreadable_files` could not."
                .into()
        } else if r.groups.is_empty() {
            "No duplicates found.".into()
        } else {
            "To remove copies, call review_in_revault with screen \"dedupe\" and the same folders: \
             the person reviews the groups and moves files to the Trash in the ReVault app. \
             Never delete files another way."
                .into()
        };
        Self {
            files_scanned: r.total_scanned,
            group_count: r.groups.len(),
            reclaimable_bytes,
            groups: r
                .groups
                .into_iter()
                .take(MAX_GROUPS)
                .map(|g| DupGroup {
                    distance: g.distance,
                    files: g
                        .files
                        .into_iter()
                        .map(|f| DupFile {
                            path: f.path,
                            bytes: f.size,
                        })
                        .collect(),
                })
                .collect(),
            unreadable_files: r.errors.len(),
            not_downloaded: r.not_downloaded,
            skipped_libraries: r.skipped_libraries,
            next_step,
        }
    }
}

#[tool_router(router = duplicates_router, vis = "pub(crate)")]
impl ReVault {
    /// Find duplicate images across folders: identical files, or with mode "similar" also
    /// resized or re-saved copies. Returns the groups, each with the file to keep first, and
    /// the space the other copies take. Read-only: to remove copies, call `review_in_revault`
    /// so the person chooses in the app.
    #[tool(annotations(
        title = "Find duplicate images",
        read_only_hint = true,
        open_world_hint = false
    ))]
    async fn find_duplicates(
        &self,
        Parameters(p): Parameters<DuplicatesParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<Json<DuplicatesOutput>, String> {
        let progress = Progress::new(&ctx, "hashing images");
        let jail = self.jail.clone();
        self.job(ctx.ct, move |cancel| {
            let folders = jail.paths(&p.folders)?;
            let mode = match p.mode {
                DupMode::Exact => dedupe::ScanMode::Exact,
                DupMode::Similar => dedupe::ScanMode::Similar,
            };
            let found = dedupe::find_duplicates_with_progress_and_cancel(
                &folders,
                p.recursive,
                mode,
                |done, total, _phase| progress.report(done as f64, total as f64),
                cancel,
            )
            .map_err(|e| e.to_string())?;
            Ok(Json(DuplicatesOutput::new(found)))
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicates_output_counts_reclaimable_bytes() {
        let file = |path: &str, size| dedupe::DuplicateFile {
            path: path.into(),
            size,
            modified: 0,
        };
        let found = dedupe::FindDuplicatesResult {
            groups: vec![dedupe::DuplicateGroup {
                hash: String::new(),
                distance: 0,
                max_distance: 0,
                files: vec![file("/a", 10), file("/b", 10), file("/c", 10)],
            }],
            total_scanned: 4,
            errors: vec![],
            not_downloaded: 0,
            skipped_libraries: 0,
        };
        let out = DuplicatesOutput::new(found);
        assert_eq!((out.group_count, out.reclaimable_bytes), (1, 20));
        assert!(out.next_step.contains("review_in_revault"));
    }

    #[test]
    fn a_photo_similar_mode_cannot_open_is_reported_as_not_checked() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("broken.jpg"), b"not a photo").unwrap();
        let search = |mode| {
            let found = dedupe::find_duplicates_with_progress_and_cancel(
                &[dir.path().to_str().unwrap().into()],
                false,
                mode,
                |_, _, _| {},
                &false.into(),
            )
            .unwrap();
            DuplicatesOutput::new(found)
        };
        let similar = search(dedupe::ScanMode::Similar);
        assert_eq!((similar.group_count, similar.unreadable_files), (0, 1));
        assert!(similar.next_step.contains("could be checked"));
        // Exact mode only needs the bytes.
        let exact = search(dedupe::ScanMode::Exact);
        assert_eq!(exact.unreadable_files, 0);
        assert_eq!(exact.next_step, "No duplicates found.");
    }

    #[test]
    fn reclaimable_bytes_leave_out_the_keeper_even_when_a_copy_is_larger() {
        let dir = tempfile::tempdir().unwrap();
        let save = |name: &str, w: u32, h: u32| {
            let path = dir.path().join(name);
            image::GrayImage::from_fn(w, h, |x, y| {
                image::Luma([(((x * 8 / w) ^ (y * 8 / h)) * 36) as u8])
            })
            .save(&path)
            .unwrap();
            path
        };
        save("original.png", 400, 300);
        let web = save("web.png", 200, 150);
        // Padding after the PNG's end: fewer pixels, yet more bytes than the original.
        let padded = [std::fs::read(&web).unwrap(), vec![0; 100_000]].concat();
        std::fs::write(&web, &padded).unwrap();

        let found = dedupe::find_duplicates_with_progress_and_cancel(
            &[dir.path().to_str().unwrap().into()],
            false,
            dedupe::ScanMode::Similar,
            |_, _, _| {},
            &false.into(),
        )
        .unwrap();
        let out = DuplicatesOutput::new(found);
        assert_eq!(out.group_count, 1);
        let kept = &out.groups[0].files[0];
        assert!(kept.path.ends_with("original.png"), "{}", kept.path);
        assert_eq!(out.reclaimable_bytes, padded.len() as u64);
    }
}
