//! Duplicate detection, exact and similar. Read-only: removing copies goes to the app.

use super::yes;
use crate::server::ReVault;
use revault_core::dedupe;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::ProgressNotificationParam;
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
    files: Vec<DupFile>,
}

#[derive(Serialize, JsonSchema)]
struct DuplicatesOutput {
    files_scanned: usize,
    group_count: usize,
    /// Bytes freed by keeping the largest file of each group.
    reclaimable_bytes: u64,
    /// At most 200 groups; `group_count` has the total.
    groups: Vec<DupGroup>,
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
            .map(|g| {
                let sizes = g.files.iter().map(|f| f.size);
                sizes.clone().sum::<u64>() - sizes.max().unwrap_or(0)
            })
            .sum();
        let next_step = if r.groups.is_empty() {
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
    /// resized or re-saved copies. Returns the groups and the space they waste. Read-only:
    /// to remove copies, call `review_in_revault` so the person chooses in the app.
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
        let (progress, mut updates) = tokio::sync::mpsc::unbounded_channel::<(usize, usize)>();
        if let Some(token) = ctx.meta.get_progress_token() {
            let peer = ctx.peer.clone();
            tokio::spawn(async move {
                while let Some((done, total)) = updates.recv().await {
                    let update = ProgressNotificationParam::new(token.clone(), done as f64)
                        .with_total(total as f64)
                        .with_message("hashing images");
                    let _ = peer.notify_progress(update).await;
                }
            });
        }
        let jail = self.jail.clone();
        self.job(ctx.ct, move |cancel| {
            let folders = jail.paths(&p.folders)?;
            let mode = match p.mode {
                DupMode::Exact => dedupe::ScanMode::Exact,
                DupMode::Similar => dedupe::ScanMode::Similar,
            };
            // Progress must only grow; the core repeats the last count when it moves to grouping.
            let mut last = 0;
            let found = dedupe::find_duplicates_with_progress_and_cancel(
                &folders,
                p.recursive,
                mode,
                |done, total, _phase| {
                    if done > last {
                        last = done;
                        let _ = progress.send((done, total));
                    }
                },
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
}
