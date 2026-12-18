//! Cloud-sync folders that the official desktop clients already keep on disk.
//! Read-only filesystem lookups: no network, no accounts, nothing written.

use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Debug, PartialEq)]
pub struct CloudFolder {
    pub label: String,
    pub path: String,
}

/// (service, account, folder)
type Candidate = (String, Option<String>, PathBuf);

pub fn detect_cloud_folders() -> Vec<CloudFolder> {
    dirs::home_dir().map_or_else(Vec::new, |home| label(candidates(&home)))
}

/// Keeps folders that exist, drops aliases of one already listed (a legacy
/// path symlinked to the new one), and names the account only when one
/// service has several folders.
fn label(candidates: Vec<Candidate>) -> Vec<CloudFolder> {
    let mut seen = HashSet::new();
    let found: Vec<Candidate> = candidates
        .into_iter()
        .filter(|(_, _, path)| {
            path.canonicalize()
                .is_ok_and(|real| real.is_dir() && seen.insert(real))
        })
        .collect();
    found
        .iter()
        .map(|(service, account, path)| {
            let several = found.iter().filter(|(s, _, _)| s == service).count() > 1;
            let label = match account {
                Some(account) if several => format!("{service} ({account})"),
                _ => service.clone(),
            };
            CloudFolder {
                label,
                path: path.to_string_lossy().into_owned(),
            }
        })
        .collect()
}

/// Dropbox's documented `info.json`: one entry per linked account
/// ("personal" / "business"), each with the folder `path`.
fn dropbox_info(file: &Path) -> Vec<Candidate> {
    let Ok(text) = fs::read_to_string(file) else {
        return Vec::new();
    };
    let Ok(serde_json::Value::Object(accounts)) = serde_json::from_str(&text) else {
        return Vec::new();
    };
    accounts
        .iter()
        .filter_map(|(kind, entry)| {
            let path = entry.get("path")?.as_str()?;
            Some(("Dropbox".into(), Some(kind.clone()), PathBuf::from(path)))
        })
        .collect()
}

fn fixed(service: &str, path: PathBuf) -> Candidate {
    (service.into(), None, path)
}

#[cfg(target_os = "macos")]
fn candidates(home: &Path) -> Vec<Candidate> {
    // File Provider roots: "GoogleDrive-<account>", "OneDrive-<name>", "Dropbox", "Box-Box", ...
    let mut out: Vec<Candidate> = fs::read_dir(home.join("Library/CloudStorage"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let (service, account) = match name.split_once('-') {
                Some((s, a)) => (s, Some(a.to_string())),
                None => (name.as_str(), None),
            };
            let service = if service == "GoogleDrive" {
                "Google Drive"
            } else {
                service
            };
            Some((service.to_string(), account, entry.path()))
        })
        .collect();
    out.push(fixed(
        "iCloud Drive",
        home.join("Library/Mobile Documents/com~apple~CloudDocs"),
    ));
    out.extend(dropbox_info(&home.join(".dropbox/info.json")));
    out.push(fixed("Dropbox", home.join("Dropbox")));
    out.push(fixed("Google Drive", home.join("Google Drive")));
    out
}

// shortcut: Google Drive for desktop streams to a drive letter (G: by default,
// user- and admin-configurable, next free letter on conflict), so it is not
// listed; probing letters could also wake a mapped network drive.
#[cfg(windows)]
fn candidates(home: &Path) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = ["OneDriveConsumer", "OneDriveCommercial", "OneDrive"]
        .iter()
        .filter_map(|var| {
            let path = PathBuf::from(std::env::var_os(var)?);
            // "OneDrive - Contoso" for work/school, plain "OneDrive" for personal.
            let account = path
                .file_name()?
                .to_str()?
                .strip_prefix("OneDrive - ")
                .map(str::to_string);
            Some(("OneDrive".into(), account, path))
        })
        .collect();
    for var in ["APPDATA", "LOCALAPPDATA"] {
        if let Some(dir) = std::env::var_os(var) {
            out.extend(dropbox_info(&Path::new(&dir).join("Dropbox/info.json")));
        }
    }
    out.push(fixed("Dropbox", home.join("Dropbox")));
    out.push(fixed("iCloud Drive", home.join("iCloudDrive")));
    out
}

#[cfg(not(any(target_os = "macos", windows)))]
fn candidates(home: &Path) -> Vec<Candidate> {
    let mut out = dropbox_info(&home.join(".dropbox/info.json"));
    out.push(fixed("Dropbox", home.join("Dropbox")));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_keeps_existing_dedupes_and_names_accounts_only_when_needed() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let c = dir.path().join("c");
        for d in [&a, &b, &c] {
            fs::create_dir(d).unwrap();
        }
        let found = label(vec![
            ("Google Drive".into(), Some("me@x.com".into()), a.clone()),
            ("Google Drive".into(), Some("work@y.com".into()), b),
            ("Dropbox".into(), Some("personal".into()), c.clone()),
            ("Dropbox".into(), None, c),
            ("Box".into(), None, dir.path().join("missing")),
        ]);
        let labels: Vec<&str> = found.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Google Drive (me@x.com)",
                "Google Drive (work@y.com)",
                "Dropbox"
            ]
        );
        assert_eq!(found[0].path, a.to_string_lossy());
    }

    #[test]
    fn dropbox_info_reads_each_account_and_tolerates_garbage() {
        let dir = tempfile::tempdir().unwrap();
        let info = dir.path().join("info.json");
        fs::write(
            &info,
            r#"{"personal":{"path":"/p","host":1},"business":{"path":"/b"}}"#,
        )
        .unwrap();
        let mut found = dropbox_info(&info);
        found.sort();
        assert_eq!(
            found,
            [fixed_with("business", "/b"), fixed_with("personal", "/p"),]
        );
        fs::write(&info, "not json").unwrap();
        assert!(dropbox_info(&info).is_empty());
        assert!(dropbox_info(&dir.path().join("absent.json")).is_empty());
    }

    fn fixed_with(account: &str, path: &str) -> Candidate {
        ("Dropbox".into(), Some(account.into()), PathBuf::from(path))
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_lists_file_provider_roots_and_icloud() {
        let home = tempfile::tempdir().unwrap();
        let storage = home.path().join("Library/CloudStorage");
        for name in ["GoogleDrive-me@x.com", "OneDrive-Personal", "Dropbox"] {
            fs::create_dir_all(storage.join(name)).unwrap();
        }
        fs::create_dir_all(
            home.path()
                .join("Library/Mobile Documents/com~apple~CloudDocs"),
        )
        .unwrap();
        let mut labels: Vec<String> = label(candidates(home.path()))
            .into_iter()
            .map(|f| f.label)
            .collect();
        labels.sort();
        assert_eq!(
            labels,
            ["Dropbox", "Google Drive", "OneDrive", "iCloud Drive"]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_names_accounts_and_drops_aliases_of_one_folder() {
        let home = tempfile::tempdir().unwrap();
        let storage = home.path().join("Library/CloudStorage");
        for name in [
            "GoogleDrive-a@b.com",
            "GoogleDrive-c@d.com",
            "Dropbox",
            "Box-Box",
        ] {
            fs::create_dir_all(storage.join(name)).unwrap();
        }
        fs::write(storage.join(".DS_Store"), b"").unwrap();
        // Legacy ~/Dropbox symlinked to the File Provider root, and info.json
        // naming that same root: one button, not three.
        std::os::unix::fs::symlink(storage.join("Dropbox"), home.path().join("Dropbox")).unwrap();
        fs::create_dir(home.path().join(".dropbox")).unwrap();
        let root = storage.join("Dropbox").canonicalize().unwrap();
        fs::write(
            home.path().join(".dropbox/info.json"),
            serde_json::json!({ "personal": { "path": root } }).to_string(),
        )
        .unwrap();
        let mut found: Vec<(String, String)> = label(candidates(home.path()))
            .into_iter()
            .map(|f| (f.label, f.path))
            .collect();
        found.sort();
        let at = |name: &str| storage.join(name).to_string_lossy().into_owned();
        assert_eq!(
            found,
            [
                ("Box".into(), at("Box-Box")),
                ("Dropbox".into(), at("Dropbox")),
                ("Google Drive (a@b.com)".into(), at("GoogleDrive-a@b.com")),
                ("Google Drive (c@d.com)".into(), at("GoogleDrive-c@d.com")),
            ]
        );
    }
}
