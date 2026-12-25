//! Paths handed to ReVault by the OS file manager: right-click verbs
//! (`revault --action <optimize|privacy|dedupe|password> <paths…>`), "Open With" and
//! Finder Services. They are untrusted input, so every path is validated here
//! before the frontend sees it; nothing starts a job, the user still presses
//! the button.

use crate::paths::{is_temporary_output, validate_input_path};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Far above what a context menu sends at once (Windows hides its verbs past
/// 100 selected files); bounds a hostile or runaway command line.
pub const MAX_OPEN_PATHS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenAction {
    Optimize,
    Privacy,
    Dedupe,
    /// PDF > Password, with one PDF loaded: the person types the password in the app
    /// (`review_in_revault` from the MCP server, which never sees a password).
    Password,
}

impl OpenAction {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "optimize" => Some(Self::Optimize),
            "privacy" => Some(Self::Privacy),
            "dedupe" => Some(Self::Dedupe),
            "password" => Some(Self::Password),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OpenRequest {
    pub action: OpenAction,
    pub files: Vec<String>,
    pub folders: Vec<String>,
}

/// Parses a full command line (`args[0]` is the executable). Relative paths
/// resolve against `cwd`, the launching process's directory. Without
/// `--action` the paths open in Optimize ("Open With", Linux `%F`). Other
/// flags (e.g. macOS `-psn_…`) are ignored. `None` when the action is unknown
/// or no valid path remains.
pub fn from_args(args: &[String], cwd: &Path) -> Option<OpenRequest> {
    let mut action = OpenAction::Optimize;
    let mut paths = Vec::new();
    let mut rest = args.iter().skip(1);
    while let Some(arg) = rest.next() {
        if arg == "--action" {
            action = OpenAction::parse(rest.next()?)?;
        } else if !arg.starts_with('-') {
            paths.push(cwd.join(arg));
        }
    }
    from_paths(action, paths)
}

/// Validates `paths` through [`validate_input_path`], drops duplicates and
/// keeps at most [`MAX_OPEN_PATHS`]. Optimize takes files, Dedupe takes
/// folders, Privacy takes both (folders are scanned like a dropped folder),
/// Password takes the first PDF.
pub fn from_paths(
    action: OpenAction,
    paths: impl IntoIterator<Item = PathBuf>,
) -> Option<OpenRequest> {
    let mut seen = HashSet::new();
    let (mut files, mut folders) = (Vec::new(), Vec::new());
    for path in paths {
        let limit = if action == OpenAction::Password {
            1
        } else {
            MAX_OPEN_PATHS
        };
        if files.len() + folders.len() >= limit {
            break;
        }
        let Some(text) = path.to_str() else { continue };
        let Ok(canonical) = validate_input_path(text, true) else {
            continue;
        };
        if is_temporary_output(&canonical) || !seen.insert(canonical.clone()) {
            continue;
        }
        // The validated original, not the canonical form: on Windows that is a `\\?\` path.
        match (action, canonical.is_dir()) {
            (OpenAction::Dedupe | OpenAction::Privacy, true) => folders.push(text.to_string()),
            (OpenAction::Optimize | OpenAction::Privacy, false) => files.push(text.to_string()),
            (OpenAction::Password, false)
                if canonical
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("pdf")) =>
            {
                files.push(text.to_string())
            }
            _ => {}
        }
    }
    (!files.is_empty() || !folders.is_empty()).then_some(OpenRequest {
        action,
        files,
        folders,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn args(list: &[&str]) -> Vec<String> {
        std::iter::once("revault")
            .chain(list.iter().copied())
            .map(String::from)
            .collect()
    }

    fn fixture() -> (tempfile::TempDir, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jpg");
        fs::write(&file, b"x").unwrap();
        let sub = dir.path().join("photos");
        fs::create_dir(&sub).unwrap();
        let (file, sub) = (file.to_str().unwrap().into(), sub.to_str().unwrap().into());
        (dir, file, sub)
    }

    #[test]
    fn parses_action_and_resolves_relative_paths_against_cwd() {
        let (dir, file, _) = fixture();
        let req = from_args(&args(&["--action", "privacy", "a.jpg"]), dir.path()).unwrap();
        assert_eq!(req.action, OpenAction::Privacy);
        assert_eq!(req.files, vec![file]);
    }

    #[test]
    fn defaults_to_optimize_and_ignores_other_flags() {
        let (dir, file, _) = fixture();
        let req = from_args(&args(&["-psn_0_123", &file]), dir.path()).unwrap();
        assert_eq!(req.action, OpenAction::Optimize);
        assert_eq!(req.files, vec![file]);
    }

    #[test]
    fn rejects_unknown_action_missing_value_and_bad_paths() {
        let (dir, file, _) = fixture();
        assert_eq!(
            from_args(&args(&["--action", "delete", &file]), dir.path()),
            None
        );
        assert_eq!(from_args(&args(&[&file, "--action"]), dir.path()), None);
        assert_eq!(from_args(&args(&["missing.jpg"]), dir.path()), None);
        assert_eq!(from_args(&args(&[]), dir.path()), None);
    }

    #[test]
    fn drops_duplicates_and_invalid_paths_keeps_the_rest() {
        let (dir, file, _) = fixture();
        let req = from_args(&args(&[&file, "a.jpg", "nope.png", &file]), dir.path()).unwrap();
        assert_eq!(req.files, vec![file]);
    }

    #[test]
    fn splits_files_and_folders_by_action() {
        let (dir, file, sub) = fixture();
        let both = [PathBuf::from(&file), PathBuf::from(&sub)];
        let opt = from_paths(OpenAction::Optimize, both.clone()).unwrap();
        assert_eq!((opt.files, opt.folders), (vec![file.clone()], vec![]));
        let dedupe = from_paths(OpenAction::Dedupe, both.clone()).unwrap();
        assert_eq!((dedupe.files, dedupe.folders), (vec![], vec![sub.clone()]));
        let privacy = from_paths(OpenAction::Privacy, both).unwrap();
        assert_eq!((privacy.files, privacy.folders), (vec![file], vec![sub]));
        assert_eq!(
            from_paths(OpenAction::Dedupe, [dir.path().join("a.jpg")]),
            None
        );
    }

    #[test]
    fn password_takes_only_the_first_pdf() {
        let (dir, file, sub) = fixture();
        let (a, b) = (dir.path().join("a.PDF"), dir.path().join("b.pdf"));
        fs::write(&a, b"%PDF").unwrap();
        fs::write(&b, b"%PDF").unwrap();
        let paths = [PathBuf::from(&file), PathBuf::from(&sub), a.clone(), b];
        let req = from_paths(OpenAction::Password, paths).unwrap();
        assert_eq!(
            (req.files, req.folders),
            (vec![a.to_str().unwrap().to_owned()], vec![])
        );
        assert_eq!(OpenAction::parse("password"), Some(OpenAction::Password));
        assert_eq!(
            from_paths(OpenAction::Password, [PathBuf::from(&file)]),
            None
        );
    }

    #[test]
    fn caps_the_number_of_paths() {
        let dir = tempfile::tempdir().unwrap();
        let paths: Vec<PathBuf> = (0..MAX_OPEN_PATHS + 5)
            .map(|i| {
                let p = dir.path().join(format!("{i}.jpg"));
                fs::write(&p, b"x").unwrap();
                p
            })
            .collect();
        let req = from_paths(OpenAction::Optimize, paths).unwrap();
        assert_eq!(req.files.len(), MAX_OPEN_PATHS);
    }
}
