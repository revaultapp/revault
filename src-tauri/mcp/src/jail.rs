//! The allowed folders. Every path a tool touches goes through [`Jail`] first.

use crate::sanitize::unescape;
use revault_core::{open, paths, scanner};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct Jail(pub(crate) Arc<[PathBuf]>);

impl Jail {
    // shortcut: the canonical path is checked here and opened later by the core, so a local
    // process that swaps a folder for a symlink in between can redirect one call (TOCTOU).
    // Closing it needs handle-based (openat) I/O through the core; see MCP.md, Security model.
    pub(crate) fn path(&self, path: &str) -> Result<String, String> {
        let canonical = paths::confine(&unescape(path), &self.0)?;
        canonical
            .into_os_string()
            .into_string()
            .map_err(|p| format!("path is not valid UTF-8: {}", p.to_string_lossy()))
    }

    pub(crate) fn paths(&self, list: &[String]) -> Result<Vec<String>, String> {
        if list.is_empty() {
            return Err("no paths given".into());
        }
        check_count(list.len())?;
        let paths = list
            .iter()
            .map(|p| self.path(p))
            .collect::<Result<Vec<_>, _>>()?;
        check_bytes(&paths)?;
        Ok(paths)
    }

    pub(crate) fn output_dir(&self, dir: Option<&str>) -> Result<Option<String>, String> {
        dir.map(|d| self.path(d)).transpose()
    }

    /// Files as given; folders expand to the images inside them.
    pub(crate) fn images(&self, list: &[String], recursive: bool) -> Result<Vec<String>, String> {
        let mut files = Vec::new();
        for path in self.paths(list)? {
            if Path::new(&path).is_dir() {
                let scan = scanner::scan_folder(&path, recursive).map_err(|e| e.to_string())?;
                for image in scan.images {
                    files.push(self.path(&image.path)?);
                }
            } else {
                files.push(path);
            }
            check_count(files.len())?;
        }
        if files.is_empty() {
            return Err("no images found in the given paths".into());
        }
        check_bytes(&files)?;
        Ok(files)
    }
}

/// Most bytes of input one call may process (a folder given to a read-only scan counts
/// only its own entry, not its contents).
pub(crate) const MAX_CALL_BYTES: u64 = 20 << 30;

fn check_bytes(files: &[String]) -> Result<(), String> {
    let total: u64 = files
        .iter()
        .filter_map(|f| std::fs::metadata(f).ok())
        .map(|m| m.len())
        .sum();
    if total > MAX_CALL_BYTES {
        return Err(format!(
            "{} GB of input is over the limit of {} GB per call; pass fewer files",
            total >> 30,
            MAX_CALL_BYTES >> 30
        ));
    }
    Ok(())
}

pub(crate) fn check_count(n: usize) -> Result<(), String> {
    if n > open::MAX_OPEN_PATHS {
        return Err(format!(
            "{n} files is over the limit of {} per call; pass fewer files or a smaller folder",
            open::MAX_OPEN_PATHS
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::testing::{fixture, s};

    #[test]
    fn jail_rejects_escapes_and_expands_folders() {
        let f = fixture();
        let jail = &f.server.jail;
        assert!(jail.path(&s(&f.outside.join("secret.png"))).is_err());
        assert!(jail
            .path(&s(&f.root.join("photos/../../outside/secret.png")))
            .is_err());
        assert!(jail.paths(&[]).is_err());
        let images = jail.images(&[s(&f.root)], true).unwrap();
        assert_eq!(images.len(), 3, "the .txt is not an image: {images:?}");
        assert!(
            jail.images(&[s(&f.root)], false).is_err(),
            "no images at the top level"
        );
        assert!(jail.output_dir(Some(&s(&f.outside))).is_err());
        assert!(check_count(open::MAX_OPEN_PATHS + 1).is_err());
    }

    #[test]
    fn an_escaped_name_from_a_result_resolves_to_the_real_file() {
        let f = fixture();
        let real = f.root.join("photos/x\u{202E}y.png");
        std::fs::copy(f.root.join("photos/a.png"), &real).unwrap();
        let shown = crate::sanitize::clean(&s(&real)).into_owned();
        assert!(shown.contains("\\u{202e}"));
        assert_eq!(f.server.jail.path(&shown).unwrap(), s(&real));
    }
}
