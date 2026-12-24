//! `dry_run`: the file each writing tool would create, computed without writing.

use revault_core::paths::first_available_path;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

// Repeats how the core builds a name, `<stem><suffix>.<ext>` in the chosen folder; the core
// itself moves on from a taken one. Each tool's dry-run test runs the tool for real and compares.
#[derive(Default)]
pub(crate) struct Plan(HashSet<PathBuf>);

impl Plan {
    /// The output for `input`, in `dir` or next to `input`.
    pub(crate) fn output(
        &mut self,
        input: &str,
        dir: Option<&str>,
        suffix: &str,
        ext: &str,
    ) -> String {
        let input = Path::new(input);
        let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
        let dir = dir.map_or_else(|| input.parent().unwrap_or(Path::new(".")), Path::new);
        first_available_path(&dir.join(format!("{stem}{suffix}.{ext}")), &mut self.0)
            .to_string_lossy()
            .into_owned()
    }
}

/// Pages in a PDF, for the dry runs of tools that write one file per page.
pub(crate) fn page_count(pdf: &str) -> Result<u32, String> {
    Ok(revault_core::pdf::load(pdf)?.get_pages().len() as u32)
}

/// One file per page, `<stem>_page_<n>.<ext>`, as split and render name them.
pub(crate) fn per_page(
    input: &str,
    dir: Option<&str>,
    pages: std::ops::RangeInclusive<u32>,
    ext: &str,
) -> Vec<String> {
    let mut plan = Plan::default();
    pages
        .map(|n| plan.output(input, dir, &format!("_page_{n}"), ext))
        .collect()
}

/// The input's own extension, or `fallback`.
pub(crate) fn same_ext<'a>(path: &'a str, fallback: &'a str) -> &'a str {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taken_names_and_earlier_batch_entries_move_to_the_next_number() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().to_str().unwrap();
        std::fs::write(dir.path().join("a_x.png"), b"taken").unwrap();
        let mut plan = Plan::default();
        let a = format!("{d}/a.png");
        assert!(plan.output(&a, None, "_x", "png").ends_with("a_x_2.png"));
        assert!(plan.output(&a, None, "_x", "png").ends_with("a_x_3.png"));
        assert!(plan.output(&a, Some(d), "_y", "jpg").ends_with("a_y.jpg"));
        // Not on disk, where a case-sensitive system would tell the two apart.
        let upper = format!("{d}/A.png");
        assert!(plan
            .output(&upper, None, "_y", "jpg")
            .ends_with("A_y_2.jpg"));
    }
}
