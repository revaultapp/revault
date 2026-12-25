use serde::Serialize;
use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::image::io::IMAGE_EXTENSIONS;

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
    /// Online-only images and folders left alone so the scan never triggers a download.
    pub not_downloaded: u32,
    /// Photo libraries managed by another app (see `paths::is_library_bundle`), never entered.
    pub skipped_libraries: u32,
}

/// What a folder walk left alone, reported so the UI can say why.
#[derive(Default)]
pub(crate) struct Skipped {
    pub not_downloaded: u32,
    pub libraries: u32,
}

pub(crate) fn is_image(path: &Path) -> bool {
    // `._name.jpg`: the AppleDouble metadata macOS writes beside each file on FAT/exFAT drives.
    let apple_double = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("._"));
    !apple_double
        && !crate::paths::is_temporary_output(path)
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.to_lowercase().as_str()))
}

/// A cloud placeholder whose content is not on disk: reading it (or listing it,
/// for a folder) makes the sync client download it. Takes the entry's own
/// metadata (lstat / directory enumeration), which never triggers that download.
#[cfg(target_os = "macos")]
pub(crate) fn is_online_only(meta: &fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000; // <sys/stat.h>; Apple TN3150
    meta.st_flags() & SF_DATALESS != 0
}

#[cfg(windows)]
pub(crate) fn is_online_only(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
    const NOT_LOCAL: u32 = 0x1000 | 0x0004_0000 | 0x0040_0000;
    meta.file_attributes() & NOT_LOCAL != 0
}

// Linux sync clients (Dropbox) keep full local copies: no placeholders to skip.
#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn is_online_only(_meta: &fs::Metadata) -> bool {
    false
}

fn collect_files(
    dir: &Path,
    recursive: bool,
    out: &mut Vec<PathBuf>,
    skipped: &mut Skipped,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)?.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let path = entry.path();
        let wanted_dir = meta.is_dir() && recursive;
        if wanted_dir && crate::paths::is_library_bundle(&path) {
            skipped.libraries += 1;
        } else if is_online_only(&meta) {
            if wanted_dir || (meta.is_file() && is_image(&path)) {
                skipped.not_downloaded += 1;
            }
        } else if meta.is_file() && !crate::paths::is_temporary_output(&path) {
            out.push(path);
        } else if wanted_dir {
            // An unreadable subfolder (permissions, dead mount) must not abort
            // the whole scan; only the root's errors are fatal.
            let _ = collect_files(&path, true, out, skipped);
        }
    }
    Ok(())
}

pub fn scan_folder(root: &str, recursive: bool) -> Result<ScanResult, Box<dyn std::error::Error>> {
    let root_path = crate::paths::validate_input_path(root, true)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    if !root_path.is_dir() {
        return Err(format!("not a directory: {}", root_path.display()).into());
    }
    crate::paths::reject_library_bundle(&root_path)?;
    let mut files = Vec::new();
    let mut skipped_dirs = Skipped::default();
    collect_files(&root_path, recursive, &mut files, &mut skipped_dirs)?;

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
        not_downloaded: skipped_dirs.not_downloaded,
        skipped_libraries: skipped_dirs.libraries,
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
    fn local_files_and_folders_are_not_online_only() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("photo.jpg"), b"local").unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        for entry in fs::read_dir(dir.path()).unwrap().flatten() {
            assert!(!is_online_only(&entry.metadata().unwrap()));
        }
        let result = scan_folder(dir.path().to_str().unwrap(), true).unwrap();
        assert_eq!(result.not_downloaded, 0);
    }

    #[test]
    fn scan_skips_photo_library_bundles_and_refuses_one_as_root() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("top.jpg"), b"top").unwrap();
        let lib = dir.path().join("Photos Library.photoslibrary");
        fs::create_dir_all(lib.join("originals/A")).unwrap();
        fs::write(lib.join("originals/A/IMG_1.jpg"), b"original").unwrap();
        let previews = dir.path().join("Catalog Previews.LRDATA");
        fs::create_dir(&previews).unwrap();
        fs::write(previews.join("p.jpg"), b"preview").unwrap();

        let result = scan_folder(dir.path().to_str().unwrap(), true).unwrap();
        assert_eq!(result.images.len(), 1);
        assert_eq!(result.images[0].relative_path, "top.jpg");
        assert_eq!(result.skipped_libraries, 2);

        let Err(err) = scan_folder(lib.to_str().unwrap(), true) else {
            panic!("a library root must be refused");
        };
        assert!(err.to_string().contains("managed by another app"), "{err}");
        assert!(scan_folder(lib.join("originals").to_str().unwrap(), true).is_err());
    }

    #[test]
    fn scan_invalid_path_returns_error() {
        let result = scan_folder("/nonexistent/path/that/does/not/exist", false);
        assert!(result.is_err());
    }

    /// A finished leftover is byte-identical to a result the person has: offered in
    /// Duplicates, it could be the one that is kept.
    #[test]
    fn no_walk_offers_our_own_unfinished_files() {
        use crate::open::{from_paths, OpenAction};
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.jpg");
        fs::write(&photo, b"a photo").unwrap();
        let leftovers = [
            ".photo.revault-tmp-00000000000000ff-12-345-6.jpg",
            ".photo.revault-tmp-12-345-6.jpg", // 0.1.0
        ]
        .map(|name| dir.path().join(name));
        for leftover in &leftovers {
            fs::write(leftover, b"a photo").unwrap();
        }
        let root = dir.path().to_str().unwrap();

        let scan = scan_folder(root, true).unwrap();
        assert_eq!((scan.images.len(), scan.skipped), (1, 0));
        assert_eq!(scan.total_size, 7);

        let mut inputs = vec![root.to_string()];
        inputs.extend(leftovers.iter().map(|p| p.to_str().unwrap().to_string()));
        let found = crate::dedupe::find_duplicates_with_progress_and_cancel(
            &inputs,
            true,
            crate::dedupe::ScanMode::Exact,
            |_, _, _| {},
            &Default::default(),
        )
        .unwrap();
        assert_eq!((found.groups.len(), found.total_scanned), (0, 1));

        assert_eq!(from_paths(OpenAction::Optimize, leftovers), None);
    }
}
