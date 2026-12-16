use serde::Serialize;
use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::core::image_io::IMAGE_EXTENSIONS;

#[derive(Serialize)]
pub struct ImageInfo {
    pub path: String,
    pub relative_path: String,
    pub size: u64,
    pub extension: String,
}

#[derive(Serialize)]
pub struct ScanResult {
    pub images: Vec<ImageInfo>,
    pub total_size: u64,
    pub skipped: u32,
}

fn collect_files(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)?.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_file() {
            out.push(entry.path());
        } else if ft.is_dir() && recursive {
            // An unreadable subfolder (permissions, dead mount) must not abort
            // the whole scan; only the root's errors are fatal.
            let _ = collect_files(&entry.path(), true, out);
        }
    }
    Ok(())
}

pub fn scan_folder(root: &str, recursive: bool) -> Result<ScanResult, Box<dyn std::error::Error>> {
    let root_path = crate::core::paths::validate_input_path(root, true)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    if !root_path.is_dir() {
        return Err(format!("not a directory: {}", root_path.display()).into());
    }
    let mut files = Vec::new();
    collect_files(&root_path, recursive, &mut files)?;

    let mut images = Vec::new();
    let mut total_size = 0u64;
    let mut skipped = 0u32;

    for path in &files {
        let ext = match path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
        {
            Some(e) => e,
            None => {
                skipped += 1;
                continue;
            }
        };

        if !IMAGE_EXTENSIONS.contains(&ext.as_str()) {
            skipped += 1;
            continue;
        }

        let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let relative = path
            .strip_prefix(&root_path)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();

        total_size += size;
        images.push(ImageInfo {
            path: path.to_string_lossy().to_string(),
            relative_path: relative,
            size,
            extension: ext,
        });
    }

    Ok(ScanResult {
        images,
        total_size,
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scan_finds_image_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("photo.jpg"), b"fake jpeg").unwrap();
        fs::write(dir.path().join("screenshot.png"), b"fake png").unwrap();

        let result = scan_folder(dir.path().to_str().unwrap(), false).unwrap();
        assert_eq!(result.images.len(), 2);
        assert!(result.total_size > 0);
    }

    #[test]
    fn scan_skips_non_image_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("photo.jpg"), b"fake jpeg").unwrap();
        fs::write(dir.path().join("readme.txt"), b"text file").unwrap();
        fs::write(dir.path().join("data.csv"), b"csv file").unwrap();

        let result = scan_folder(dir.path().to_str().unwrap(), false).unwrap();
        assert_eq!(result.images.len(), 1);
        assert_eq!(result.skipped, 2);
    }

    #[test]
    fn scan_non_recursive_skips_subdirs() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("top.png"), b"top level").unwrap();
        let sub = dir.path().join("subdir");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("nested.png"), b"nested").unwrap();

        let result = scan_folder(dir.path().to_str().unwrap(), false).unwrap();
        assert_eq!(result.images.len(), 1);
        assert_eq!(result.images[0].relative_path, "top.png");

        let recursive = scan_folder(dir.path().to_str().unwrap(), true).unwrap();
        assert_eq!(recursive.images.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn scan_skips_unreadable_subfolder() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("top.png"), b"top").unwrap();
        let locked = dir.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("hidden.png"), b"hidden").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read_dir(&locked).is_ok() {
            // Running as root: permissions don't block reads, nothing to test.
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }

        let result = scan_folder(dir.path().to_str().unwrap(), true);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(result.unwrap().images.len(), 1);
    }

    #[test]
    fn scan_invalid_path_returns_error() {
        let result = scan_folder("/nonexistent/path/that/does/not/exist", false);
        assert!(result.is_err());
    }
}
