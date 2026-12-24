use image_hasher::{HashAlg, HasherConfig, ImageHash};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::image::budget::par_map;
use crate::scanner::{is_image, is_online_only, Skipped};

const HASH_SIZE: u32 = 16;
const PERCEPTUAL_THRESHOLD_SIMILAR: u32 = 24;
const CANCELLED_ERROR: &str = "dedupe scan cancelled";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanMode {
    Exact,
    Similar,
}

#[derive(Serialize, Clone, Debug)]
pub struct DuplicateFile {
    pub path: String,
    pub size: u64,
    pub modified: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct DuplicateGroup {
    pub hash: String,
    pub distance: u32,
    pub max_distance: u32,
    pub files: Vec<DuplicateFile>,
}

#[derive(Serialize, Debug)]
pub struct FindDuplicatesResult {
    pub groups: Vec<DuplicateGroup>,
    pub total_scanned: usize,
    pub errors: Vec<String>,
    /// Online-only images and folders skipped (see `scanner::is_online_only`).
    pub not_downloaded: u32,
    /// Photo libraries managed by another app, never entered (see `paths::is_library_bundle`).
    pub skipped_libraries: u32,
}

#[derive(Clone, Debug)]
struct FileData {
    path: String,
    size: u64,
    modified: u64,
    sha256: [u8; 32],
    decoded: Option<Decoded>,
}

/// What the one decode of a photo leaves: a HEIC only tells its size once decoded.
#[derive(Clone, Debug)]
struct Decoded {
    hash: ImageHash,
    pixels: u64,
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), Box<dyn std::error::Error>> {
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED_ERROR.into());
    }
    Ok(())
}

fn compute_sha256(path: &str, cancel: &AtomicBool) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        check_cancelled(cancel)?;
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    let result = hasher.finalize();
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&result);
    Ok(hash)
}

fn decode_and_hash(path: &str) -> Result<Decoded, Box<dyn std::error::Error>> {
    crate::image::budget::with_decode_budget(|| {
        let img = crate::image::io::open_image(path)?;
        let hasher = HasherConfig::new()
            .hash_size(HASH_SIZE, HASH_SIZE)
            .hash_alg(HashAlg::DoubleGradient)
            .to_hasher();
        Ok(Decoded {
            hash: hasher.hash_image(&img),
            pixels: u64::from(img.width()) * u64::from(img.height()),
        })
    })
}

/// One per distinct SHA-256: byte-identical copies are decoded once.
type DecodedCache = Mutex<HashMap<[u8; 32], Arc<OnceLock<Option<Decoded>>>>>;

/// Sizes only one of the files has: in Exact mode such a file has no copy, so it is never read.
fn unique_sizes(
    paths: &[String],
    cancel: &AtomicBool,
) -> Result<HashSet<u64>, Box<dyn std::error::Error>> {
    let mut count: HashMap<u64, u32> = HashMap::new();
    for path in paths {
        check_cancelled(cancel)?;
        if let Ok(meta) = fs::metadata(path) {
            *count.entry(meta.len()).or_default() += 1;
        }
    }
    count.retain(|_, n| *n == 1);
    Ok(count.into_keys().collect())
}

/// `Ok(None)`: skipped (empty file, a size in `skip_sizes`, or the scan was cancelled; the
/// caller checks).
fn hash_file(
    path: String,
    similar: bool,
    skip_sizes: &HashSet<u64>,
    cancel: &AtomicBool,
    decodes: &DecodedCache,
) -> Result<Option<FileData>, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let meta = fs::metadata(&path).map_err(|e| format!("{path}: metadata: {e}"))?;
    let modified = meta
        .modified()
        .map(|t| {
            t.duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        })
        .unwrap_or(0);
    let size = meta.len();
    // An empty file is not a photo; any two would be "identical".
    if size == 0 || skip_sizes.contains(&size) {
        return Ok(None);
    }
    let sha256 = compute_sha256(&path, cancel).map_err(|e| format!("{path}: {e}"))?;
    let decoded = if similar {
        let cell = Arc::clone(
            decodes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(sha256)
                .or_default(),
        );
        // A copy hashed by another thread waits here instead of decoding again.
        cell.get_or_init(|| {
            decode_and_hash(&path)
                .inspect_err(|e| {
                    eprintln!(
                        "perceptual hash failed for {path}, excluding from Similar matching: {e}"
                    )
                })
                .ok()
        })
        .clone()
    } else {
        None
    };
    Ok(Some(FileData {
        path,
        size,
        modified,
        sha256,
        decoded,
    }))
}

fn collect_images_recursive(
    path: &Path,
    recursive: bool,
    images: &mut Vec<String>,
    errors: &mut Vec<String>,
    seen: &mut HashSet<std::path::PathBuf>,
    skipped: &mut Skipped,
    cancel: &AtomicBool,
) -> Result<(), Box<dyn std::error::Error>> {
    check_cancelled(cancel)?;
    if path.is_file() && is_image(path) {
        collect_image(path, images, errors, seen);
    } else if path.is_dir() {
        match fs::read_dir(path) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    check_cancelled(cancel)?;
                    let entry_path = entry.path();
                    let meta = match entry.metadata() {
                        Ok(meta) => meta,
                        Err(e) => {
                            errors.push(format!("{}: {}", entry_path.display(), e));
                            continue;
                        }
                    };
                    let wanted_file = meta.is_file() && is_image(&entry_path);
                    let wanted_dir = meta.is_dir() && recursive;
                    if wanted_dir && crate::paths::is_library_bundle(&entry_path) {
                        skipped.libraries += 1;
                    } else if (wanted_file || wanted_dir) && is_online_only(&meta) {
                        skipped.not_downloaded += 1;
                    } else if wanted_file {
                        collect_image(&entry_path, images, errors, seen);
                    } else if wanted_dir {
                        collect_images_recursive(
                            &entry_path,
                            true,
                            images,
                            errors,
                            seen,
                            skipped,
                            cancel,
                        )?;
                    }
                }
            }
            Err(e) => errors.push(format!("{}: {}", path.display(), e)),
        }
    }
    Ok(())
}

fn collect_image(
    path: &Path,
    images: &mut Vec<String>,
    errors: &mut Vec<String>,
    seen: &mut HashSet<std::path::PathBuf>,
) {
    match path.canonicalize() {
        Ok(canonical) => {
            if seen.insert(canonical.clone()) {
                if let Some(s) = canonical.to_str() {
                    images.push(s.to_string());
                }
            }
        }
        Err(e) => errors.push(format!("{}: {}", path.display(), e)),
    }
}

#[cfg(test)]
fn collect_images(paths: &[String], recursive: bool) -> (Vec<String>, Vec<String>) {
    let cancel = AtomicBool::new(false);
    collect_images_with_cancel(paths, recursive, &mut Skipped::default(), &cancel)
        .unwrap_or_default()
}

fn collect_images_with_cancel(
    paths: &[String],
    recursive: bool,
    skipped: &mut Skipped,
    cancel: &AtomicBool,
) -> Result<(Vec<String>, Vec<String>), Box<dyn std::error::Error>> {
    let mut images = Vec::new();
    let mut errors = Vec::new();
    let mut seen = HashSet::new();
    for path_str in paths {
        check_cancelled(cancel)?;
        match crate::paths::validate_input_path(path_str, true) {
            Ok(canonical) => {
                // Fatal, not a per-path error: the user aimed the scan at another app's library.
                crate::paths::reject_library_bundle(&canonical)?;
                collect_images_recursive(
                    &canonical,
                    recursive,
                    &mut images,
                    &mut errors,
                    &mut seen,
                    skipped,
                    cancel,
                )?;
            }
            Err(e) => errors.push(e),
        }
    }
    Ok((images, errors))
}

fn sha256_to_hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|b| format!("{:02x}", b)).collect()
}

#[cfg(test)]
fn find_duplicates(
    paths: &[String],
    recursive: bool,
    mode: ScanMode,
) -> Result<FindDuplicatesResult, Box<dyn std::error::Error>> {
    let cancel = AtomicBool::new(false);
    find_duplicates_with_progress_and_cancel(paths, recursive, mode, |_, _, _| {}, &cancel)
}

pub fn find_duplicates_with_progress_and_cancel<F>(
    paths: &[String],
    recursive: bool,
    mode: ScanMode,
    on_progress: F,
    cancel: &AtomicBool,
) -> Result<FindDuplicatesResult, Box<dyn std::error::Error>>
where
    F: FnMut(usize, usize, &str) + Send,
{
    let mut skipped = Skipped::default();
    let (image_paths, mut collect_errors) =
        collect_images_with_cancel(paths, recursive, &mut skipped, cancel)?;
    let total = image_paths.len();
    let total_scanned = image_paths.len();

    // Hash in parallel, in input order, so groups come out the same as a sequential scan.
    let similar = matches!(mode, ScanMode::Similar);
    let skip_sizes = match mode {
        ScanMode::Exact => unique_sizes(&image_paths, cancel)?,
        ScanMode::Similar => HashSet::new(), // a look-alike has any size
    };
    let decodes = DecodedCache::default();
    let progress = Mutex::new((0usize, on_progress));
    let hashed = par_map(image_paths, |path| {
        let result = hash_file(path, similar, &skip_sizes, cancel, &decodes);
        let mut progress = progress.lock().unwrap_or_else(PoisonError::into_inner);
        progress.0 += 1;
        let done = progress.0;
        if done.is_multiple_of(10) || done == total {
            (progress.1)(done, total, "hashing");
        }
        result
    });
    check_cancelled(cancel)?;
    let mut on_progress = progress
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .1;
    let mut files_data: Vec<FileData> = Vec::with_capacity(total);
    for result in hashed {
        match result {
            Ok(Some(fd)) => files_data.push(fd),
            Ok(None) => {}
            Err(e) => collect_errors.push(e),
        }
    }

    // Stage 1: Exact match by SHA256. Exact mode stops here so the label means
    // byte-identical, not visually similar.
    let mut groups: Vec<DuplicateGroup> = Vec::new();
    let mut used: std::collections::HashSet<usize> = std::collections::HashSet::new();

    // Ordered by hash so which group a look-alike joins on a tie never varies between scans.
    let mut sha_buckets: std::collections::BTreeMap<[u8; 32], Vec<usize>> =
        std::collections::BTreeMap::new();
    // (group index, member whose pHash stands for the group: same bytes, same hash).
    let mut exact_reps: Vec<(usize, usize)> = Vec::new();
    for (i, fd) in files_data.iter().enumerate() {
        check_cancelled(cancel)?;
        sha_buckets.entry(fd.sha256).or_default().push(i);
    }

    for (sha, indices) in sha_buckets {
        check_cancelled(cancel)?;
        if indices.len() < 2 {
            continue;
        }
        let group_files: Vec<DuplicateFile> = indices
            .iter()
            .map(|&i| DuplicateFile {
                path: files_data[i].path.clone(),
                size: files_data[i].size,
                modified: files_data[i].modified,
            })
            .collect();
        for i in &indices {
            used.insert(*i);
        }
        exact_reps.push((groups.len(), indices[0]));
        groups.push(DuplicateGroup {
            hash: sha256_to_hex(&sha),
            distance: 0,
            max_distance: 0,
            files: group_files,
        });
    }

    if matches!(mode, ScanMode::Exact) {
        let mut groups = order_keepers(groups, &files_data, cancel)?;
        groups.sort_by_key(|g| std::cmp::Reverse(g.files.len()));
        return Ok(FindDuplicatesResult {
            groups,
            total_scanned,
            errors: collect_errors,
            not_downloaded: skipped.not_downloaded,
            skipped_libraries: skipped.libraries,
        });
    }

    // Stage 2: Perceptual match by pHash in Similar mode, for the files stage 1 left
    // ungrouped. Recompressed copies can differ in bytes and size.
    check_cancelled(cancel)?;
    on_progress(total, total, "grouping");
    let all: Vec<usize> = (0..files_data.len())
        .filter(|i| !used.contains(i))
        .collect();

    // A resized or re-encoded copy of a photo that also has a byte-identical copy joins
    // that exact group (the closest one), so all its copies are offered together. Two exact
    // groups that look alike stay apart: merging them would send a distinct version to the
    // Trash on a look-based guess, while each group alone only ever trashes byte copies.
    for &i in &all {
        check_cancelled(cancel)?;
        let Some(Decoded { hash: hash_i, .. }) = &files_data[i].decoded else {
            continue;
        };
        let closest = exact_reps
            .iter()
            .filter_map(|&(g, rep)| {
                let rep = files_data[rep].decoded.as_ref()?;
                Some((hash_i.dist(&rep.hash), g))
            })
            .min();
        if let Some((dist, g)) = closest.filter(|&(d, _)| d <= PERCEPTUAL_THRESHOLD_SIMILAR) {
            used.insert(i);
            let group = &mut groups[g];
            group.max_distance = group.max_distance.max(dist);
            group.files.push(DuplicateFile {
                path: files_data[i].path.clone(),
                size: files_data[i].size,
                modified: files_data[i].modified,
            });
        }
    }

    let buckets: Vec<Vec<usize>> = vec![all];

    for indices in buckets {
        check_cancelled(cancel)?;
        if indices.len() < 2 {
            continue;
        }

        for i in &indices {
            check_cancelled(cancel)?;
            if used.contains(i) {
                continue;
            }
            let hash_i = match &files_data[*i].decoded {
                Some(d) => &d.hash,
                None => continue,
            };

            let mut group_files: Vec<DuplicateFile> = vec![DuplicateFile {
                path: files_data[*i].path.clone(),
                size: files_data[*i].size,
                modified: files_data[*i].modified,
            }];
            used.insert(*i);
            let mut min_dist: u32 = u32::MAX;
            let mut max_dist: u32 = 0;

            for j in indices.iter() {
                check_cancelled(cancel)?;
                if used.contains(j) || j == i {
                    continue;
                }
                let hash_j = match &files_data[*j].decoded {
                    Some(d) => &d.hash,
                    None => continue,
                };
                let dist = hash_i.dist(hash_j);

                if dist <= PERCEPTUAL_THRESHOLD_SIMILAR {
                    used.insert(*j);
                    group_files.push(DuplicateFile {
                        path: files_data[*j].path.clone(),
                        size: files_data[*j].size,
                        modified: files_data[*j].modified,
                    });
                    min_dist = min_dist.min(dist);
                    max_dist = max_dist.max(dist);
                }
            }

            if group_files.len() > 1 {
                groups.push(DuplicateGroup {
                    hash: hash_i.to_base64(),
                    distance: min_dist,
                    max_distance: max_dist,
                    files: group_files,
                });
            }
        }
    }

    let mut groups = order_keepers(groups, &files_data, cancel)?;
    groups.sort_by_key(|g| std::cmp::Reverse(g.files.len()));
    Ok(FindDuplicatesResult {
        groups,
        total_scanned,
        errors: collect_errors,
        not_downloaded: skipped.not_downloaded,
        skipped_libraries: skipped.libraries,
    })
}

/// Pixel counts within 2% of the group's largest are "the same resolution": a camera or
/// export trimming border pixels stays under it, a crop or downscale is well past it, so a
/// sharper but smaller copy never beats the original. On the real corpus 2% and the study's
/// 15% keep the same file in every labelled set but one reframe, where 15% kept a frame with
/// 8% fewer pixels.
const SAME_RESOLUTION: f64 = 0.02;
/// Sharpness only overrides the tie-break when the sharpest frame wins by this much
/// (study: 3 of 21 real bursts pass it, all correctly; smaller gaps are noise).
const SHARPER_BY: f64 = 1.5;
/// Long side sharpness is measured at, as in the study that set `SHARPER_BY`.
const SHARPNESS_SIDE: u32 = 1024;

/// Orders every group's files keeper first, in parallel (see `keeper_first`).
fn order_keepers(
    groups: Vec<DuplicateGroup>,
    files: &[FileData],
    cancel: &AtomicBool,
) -> Result<Vec<DuplicateGroup>, Box<dyn std::error::Error>> {
    let data: HashMap<&str, &FileData> = files.iter().map(|f| (f.path.as_str(), f)).collect();
    let groups = par_map(groups, |mut g| {
        keeper_first(&mut g.files, &data, cancel);
        g
    });
    check_cancelled(cancel)?;
    Ok(groups)
}

/// Puts the file to keep first: the most pixels; among files of the same resolution, one at
/// least `SHARPER_BY` sharper than the rest; otherwise the tie-break: most bytes, then oldest
/// modification, then shortest path (`IMG_1.jpg` before `IMG_1 copy.jpg`). A group of
/// byte-identical files only gets the tie-break, with no decode; sharpness decodes one file
/// per distinct content.
fn keeper_first(
    files: &mut Vec<DuplicateFile>,
    data: &HashMap<&str, &FileData>,
    cancel: &AtomicBool,
) {
    files.sort_by(|a, b| {
        (b.size, a.modified, a.path.len(), &a.path).cmp(&(
            a.size,
            b.modified,
            b.path.len(),
            &b.path,
        ))
    });
    let digest = |f: &DuplicateFile| data.get(f.path.as_str()).map(|d| d.sha256);
    if files.iter().all(|f| digest(f) == digest(&files[0])) || cancel.load(Ordering::Relaxed) {
        return;
    }
    let mut ranked: Vec<(u64, DuplicateFile)> = files
        .drain(..)
        .map(|f| {
            let decoded = data.get(f.path.as_str()).and_then(|d| d.decoded.as_ref());
            (decoded.map_or(0, |d| d.pixels), f)
        })
        .collect();
    ranked.sort_by_key(|(px, _)| std::cmp::Reverse(*px)); // stable: ties keep the tie-break order
    let min_px = ranked[0].0 as f64 * (1.0 - SAME_RESOLUTION);
    let band = ranked
        .iter()
        .take_while(|(px, _)| *px as f64 >= min_px)
        .count();
    let mut seen = HashSet::new();
    let distinct: Vec<usize> = (0..band)
        .filter(|&i| seen.insert(digest(&ranked[i].1)))
        .collect();
    if distinct.len() > 1 {
        let scores: Option<Vec<(f64, usize)>> = distinct
            .iter()
            .map(|&i| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                Some((sharpness(&ranked[i].1.path)?, i))
            })
            .collect();
        if let Some(mut scores) = scores {
            scores.sort_by(|a, b| b.0.total_cmp(&a.0));
            if scores[0].0 >= SHARPER_BY * scores[1].0 {
                ranked[..=scores[0].1].rotate_right(1);
            }
        }
    }
    files.extend(ranked.into_iter().map(|(_, f)| f));
}

/// Variance of the Laplacian of the luma, downscaled to `SHARPNESS_SIDE`: higher is sharper.
fn sharpness(path: &str) -> Option<f64> {
    let img = crate::image::io::open_image(path).ok()?;
    let grey = img
        .resize(
            SHARPNESS_SIDE,
            SHARPNESS_SIDE,
            image::imageops::FilterType::Triangle,
        )
        .to_luma8();
    let (w, h) = (grey.width() as usize, grey.height() as usize);
    if w < 3 || h < 3 {
        return None;
    }
    let p = |i: usize| f64::from(grey.as_raw()[i]);
    let (mut sum, mut sq) = (0.0, 0.0);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let l = p(i - 1) + p(i + 1) + p(i - w) + p(i + w) - 4.0 * p(i);
            sum += l;
            sq += l * l;
        }
    }
    let n = ((w - 2) * (h - 2)) as f64;
    Some(sq / n - (sum / n).powi(2))
}

#[derive(Serialize)]
pub struct DeleteResult {
    pub path: String,
    pub success: bool,
    pub error: Option<String>,
}

/// The only call into the `trash` crate. It never deletes for good: where the OS has no
/// Trash for the file, the file stays and the error is returned.
fn move_to_trash(path: &Path) -> Result<(), trash::Error> {
    #[cfg(target_os = "macos")]
    {
        // The default drives Finder over AppleScript, which blocks on the Automation prompt.
        // NSFileManager needs no permission, but Finder may not offer "Put Back" for the file.
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx = trash::TrashContext::new();
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(path)
    }
    #[cfg(not(target_os = "macos"))]
    trash::delete(path)
}

fn delete_one(path: String) -> DeleteResult {
    // Defense in depth: scans never list library files, but the IPC takes any path.
    let checked = crate::paths::validate_input_path(&path, false)
        .and_then(|c| crate::paths::reject_library_bundle(&c).map(|()| c));
    match checked {
        Ok(canonical) => match move_to_trash(&canonical) {
            Ok(()) => DeleteResult {
                path,
                success: true,
                error: None,
            },
            Err(e) => DeleteResult {
                path,
                success: false,
                error: Some(e.to_string()),
            },
        },
        Err(e) => DeleteResult {
            path,
            success: false,
            error: Some(e),
        },
    }
}

/// Moves each file to the OS trash; per-file failures are reported, not fatal.
pub fn delete_files(paths: Vec<String>) -> Vec<DeleteResult> {
    paths.into_iter().map(delete_one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn duplicate_grouping() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.png");
        let b = dir.path().join("b.png");
        let img: RgbaImage =
            image::ImageBuffer::from_fn(4, 4, |_x, _y| image::Rgba([200, 200, 200, 255]));
        img.save(&a).unwrap();
        img.save(&b).unwrap();

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        assert!(!result.groups.is_empty());
    }

    #[test]
    fn no_duplicates_in_empty() {
        let result = find_duplicates(&[], true, ScanMode::Exact);
        assert!(result.is_ok());
    }

    #[test]
    fn find_duplicates_returns_error_when_cancelled_before_scan() {
        let dir = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(true);

        let result = find_duplicates_with_progress_and_cancel(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
            |_, _, _| {},
            &cancel,
        );

        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("cancelled"));
    }

    #[test]
    fn find_duplicates_returns_error_when_cancelled_during_scan() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.png");
        let img: RgbaImage =
            image::ImageBuffer::from_fn(4, 4, |_x, _y| image::Rgba([200, 200, 200, 255]));
        img.save(&photo).unwrap();
        let cancel = AtomicBool::new(false);

        let result = find_duplicates_with_progress_and_cancel(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
            |_, _, _| cancel.store(true, Ordering::SeqCst),
            &cancel,
        );

        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("cancelled"));
    }

    #[test]
    fn parallel_scan_reports_growing_progress_and_keeps_input_order() {
        let dir = tempfile::tempdir().unwrap();
        // More files than worker threads: two photos with 12 byte-identical copies each.
        for (name, invert) in [("a", false), ("b", true)] {
            let first = dir.path().join(format!("{name}00.jpg"));
            save_gradient_jpeg(&first, 90, invert);
            for i in 1..12 {
                fs::copy(&first, dir.path().join(format!("{name}{i:02}.jpg"))).unwrap();
            }
        }
        let root = vec![dir.path().to_str().unwrap().to_string()];
        let mut seen = Vec::new();
        let result = find_duplicates_with_progress_and_cancel(
            &root,
            true,
            ScanMode::Similar,
            |done, total, phase| seen.push((done, total, phase.to_string())),
            &AtomicBool::new(false),
        )
        .unwrap();

        let hashing: Vec<usize> = seen
            .iter()
            .filter(|(_, _, p)| p == "hashing")
            .map(|(d, _, _)| *d)
            .collect();
        assert_eq!(hashing, [10, 20, 24]);
        assert_eq!(result.groups.len(), 2);
        // Members come out in keeper order however the threads finished: the copies were
        // written in name order, so oldest-then-name is name order.
        for group in &result.groups {
            let paths: Vec<&String> = group.files.iter().map(|f| &f.path).collect();
            let mut expected = paths.clone();
            expected.sort();
            assert_eq!(paths, expected);
            assert_eq!(paths.len(), 12);
        }
    }

    #[test]
    #[cfg(unix)]
    fn exact_mode_reads_only_files_that_share_a_size() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, bytes: &[u8]| fs::write(dir.path().join(name), bytes).unwrap();
        write("a.jpg", b"same");
        write("b.jpg", b"same");
        write("c.jpg", b"diff");
        // Reading this one fails, and it would be reported.
        write("alone.jpg", b"no other file is this long");
        let locked = dir.path().join("alone.jpg");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(
            fs::read(&locked).is_err(),
            "root can read it: nothing to test"
        );

        let mut last = (0, 0);
        let result = find_duplicates_with_progress_and_cancel(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
            |done, total, _| last = (done, total),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(result.errors, Vec::<String>::new());
        assert_eq!(result.total_scanned, 4);
        assert_eq!(last, (4, 4));
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].files.len(), 2);
    }

    #[test]
    fn collect_images_recursive_finds_nested_files() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let photo1 = dir.path().join("photo1.png");
        let subdir = dir.path().join("subdir");
        let photo2 = subdir.join("photo2.png");
        let deeper = dir.path().join("deeper");
        let nested = deeper.join("nested");
        let photo3 = nested.join("photo3.png");

        std::fs::create_dir_all(&subdir).unwrap();
        std::fs::create_dir_all(&nested).unwrap();

        let img: RgbaImage =
            image::ImageBuffer::from_fn(4, 4, |_x, _y| image::Rgba([200, 200, 200, 255]));
        img.save(&photo1).unwrap();
        img.save(&photo2).unwrap();
        img.save(&photo3).unwrap();

        let (images, _errors) = collect_images(&[dir.path().to_str().unwrap().to_string()], true);
        assert_eq!(images.len(), 3);
        assert!(images.iter().any(|p| p.contains("photo1.png")));
        assert!(images.iter().any(|p| p.contains("photo2.png")));
        assert!(images.iter().any(|p| p.contains("photo3.png")));
    }

    #[test]
    fn collect_images_dedupes_overlapping_roots() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let subdir = dir.path().join("subdir");
        std::fs::create_dir_all(&subdir).unwrap();
        let photo = subdir.join("photo.png");
        let img: RgbaImage =
            image::ImageBuffer::from_fn(4, 4, |_x, _y| image::Rgba([20, 40, 60, 255]));
        img.save(&photo).unwrap();

        let (images, errors) = collect_images(
            &[
                dir.path().to_str().unwrap().to_string(),
                subdir.to_str().unwrap().to_string(),
            ],
            true,
        );

        assert!(errors.is_empty());
        assert_eq!(images.len(), 1);
        assert!(images[0].ends_with("photo.png"));
    }

    #[test]
    fn find_duplicates_handles_corrupt_image_gracefully() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let valid1 = dir.path().join("valid1.png");
        let valid2 = dir.path().join("valid2.png");
        let corrupt = dir.path().join("corrupt.png");

        let img: RgbaImage =
            image::ImageBuffer::from_fn(16, 16, |_x, _y| image::Rgba([200, 200, 200, 255]));
        img.save(&valid1).unwrap();
        img.save(&valid2).unwrap();
        std::fs::write(&corrupt, b"not a real png").unwrap();

        // Corrupt file computes SHA256 (succeeds) but pHash fails silently
        // It should be gracefully skipped - no crash, just excluded from groups
        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        // Valid images should still be grouped
        assert!(result.groups.iter().any(|g| g.files.len() == 2));
        // Corrupt file not in any group (pHash failed silently)
        for group in &result.groups {
            for file in &group.files {
                assert!(!file.path.contains("corrupt.png"));
            }
        }
    }

    #[test]
    fn find_duplicates_similar_mode_skips_corrupt_perceptual_hash_gracefully() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let valid1 = dir.path().join("valid1.png");
        let valid2 = dir.path().join("valid2.png");
        let corrupt = dir.path().join("corrupt.png");

        let img: RgbaImage =
            image::ImageBuffer::from_fn(16, 16, |_x, _y| image::Rgba([200, 200, 200, 255]));
        img.save(&valid1).unwrap();
        img.save(&valid2).unwrap();
        std::fs::write(&corrupt, b"not a real png").unwrap();

        // In Similar mode, decode_and_hash(path) fails for the corrupt file.
        // It must not abort the scan — the file stays SHA256-hashed with decoded=None.
        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Similar,
        )
        .unwrap();
        assert!(result.groups.iter().any(|g| g.files.len() == 2));
        for group in &result.groups {
            for file in &group.files {
                assert!(!file.path.contains("corrupt.png"));
            }
        }
    }

    #[test]
    fn find_duplicates_empty_folder() {
        let dir = tempfile::tempdir().unwrap();
        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        assert!(result.groups.is_empty());
        assert_eq!(result.total_scanned, 0);
        assert!(result.errors.is_empty());
    }

    #[test]
    fn sha256_exact_match_groups_identical_files() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.png");
        let b = dir.path().join("b.png");
        let img: RgbaImage =
            image::ImageBuffer::from_fn(16, 16, |_x, _y| image::Rgba([100, 150, 200, 255]));
        img.save(&a).unwrap();
        img.save(&b).unwrap();

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].files.len(), 2);
        assert_eq!(result.groups[0].distance, 0); // SHA256 exact match = distance 0
    }

    #[test]
    fn similar_mode_groups_visually_identical_different_bytes() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("photo_a.png");
        let b = dir.path().join("photo_b.png");

        // Two visually identical images saved separately
        // SHA256 may or may not match (PNG encoding can vary)
        // But pHash should definitely group them since they're identical content
        let img: RgbaImage = image::ImageBuffer::from_fn(64, 64, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 100, 255])
        });
        img.save(&a).unwrap();
        img.save(&b).unwrap();

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Similar,
        )
        .unwrap();
        // Either SHA256 groups them (distance 0) or pHash groups them (distance 0)
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].files.len(), 2);
        assert_eq!(result.groups[0].distance, 0);
    }

    #[test]
    fn exact_mode_does_not_group_same_pixels_with_different_bytes() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("photo_a.png");
        let b = dir.path().join("photo_b.png");

        let img: RgbaImage =
            image::ImageBuffer::from_fn(32, 32, |_x, _y| image::Rgba([120, 80, 40, 255]));
        img.save(&a).unwrap();
        let mut bytes = std::fs::read(&a).unwrap();
        bytes.extend_from_slice(b"trailing-a");
        std::fs::write(&a, &bytes).unwrap();
        let last = bytes.last_mut().unwrap();
        *last = b'b';
        std::fs::write(&b, &bytes).unwrap();

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();

        assert!(
            result.groups.is_empty(),
            "Exact mode must be SHA/byte-exact only"
        );
    }

    #[test]
    fn perceptual_hash_detects_near_duplicates_burst_mode() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("burst_1.png");
        let b = dir.path().join("burst_2.png");

        // Identical image saved twice - simulates exact burst duplicate
        // Both SHA256 and pHash should detect this as duplicate
        let img = image::ImageBuffer::from_fn(64, 64, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255])
        });
        img.save(&a).unwrap();
        img.save(&b).unwrap();

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].files.len(), 2);
        assert_eq!(result.groups[0].distance, 0);
    }

    #[test]
    fn duplicate_groups_sorted_by_file_count_descending() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        // Create group of 2 (same content - green)
        let g2: RgbaImage =
            image::ImageBuffer::from_fn(32, 32, |_x, _y| image::Rgba([0u8, 255, 0, 255]));
        let a1 = dir.path().join("a1.png");
        let a2 = dir.path().join("a2.png");
        g2.save(&a1).unwrap();
        g2.save(&a2).unwrap();

        // Create group of 3 (same content - blue)
        let g3: RgbaImage =
            image::ImageBuffer::from_fn(48, 48, |_x, _y| image::Rgba([0u8, 0, 255, 255]));
        let b1 = dir.path().join("b1.png");
        let b2 = dir.path().join("b2.png");
        let b3 = dir.path().join("b3.png");
        g3.save(&b1).unwrap();
        g3.save(&b2).unwrap();
        g3.save(&b3).unwrap();

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        assert_eq!(result.groups.len(), 2);
        // Should be sorted by file count descending (group of 3 first)
        assert_eq!(result.groups[0].files.len(), 3);
        assert_eq!(result.groups[1].files.len(), 2);
    }

    #[test]
    fn perceptual_hash_separates_dissimilar_images() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("photo1.png");
        let b = dir.path().join("photo2.png");

        // Visually dissimilar content: a top-left corner gradient vs a
        // bottom-right corner gradient. Different SHA256, different pHash.
        let img1: RgbaImage = image::ImageBuffer::from_fn(64, 64, |x, y| {
            image::Rgba([(x * 4) as u8, (y * 4) as u8, 0, 255])
        });
        let img2: RgbaImage = image::ImageBuffer::from_fn(64, 64, |x, y| {
            image::Rgba([0, ((63 - x) * 4) as u8, ((63 - y) * 4) as u8, 255])
        });
        img1.save(&a).unwrap();
        img2.save(&b).unwrap();

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        assert!(
            result.groups.is_empty(),
            "visually dissimilar gradients should not be grouped"
        );
    }

    #[test]
    fn perceptual_hash_works_with_grayscale_images() {
        use image::RgbaImage;
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("gray1.png");
        let b = dir.path().join("gray2.png");

        // Same grayscale content
        let img: RgbaImage =
            image::ImageBuffer::from_fn(64, 64, |_x, _y| image::Rgba([128, 128, 128, 255]));
        img.save(&a).unwrap();
        img.save(&b).unwrap();

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].files.len(), 2);
    }

    fn save_gradient_jpeg(path: &std::path::Path, quality: u8, invert: bool) {
        const W: u32 = 256;
        const H: u32 = 256;
        let img: image::GrayImage = image::ImageBuffer::from_fn(W, H, |x, y| {
            let v = ((x + y) % 256) as u8;
            image::Luma([if invert { 255u8.wrapping_sub(v) } else { v }])
        });
        let file = std::fs::File::create(path).unwrap();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
            std::io::BufWriter::new(file),
            quality,
        );
        encoder
            .encode(img.as_raw(), W, H, image::ExtendedColorType::L8)
            .unwrap();
    }

    #[test]
    fn similar_mode_detects_recompressed_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a_q95.jpg");
        let b = dir.path().join("b_q50.jpg");
        save_gradient_jpeg(&a, 95, false);
        save_gradient_jpeg(&b, 50, false);

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Similar,
        )
        .unwrap();
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].files.len(), 2);
    }

    fn save_resized_jpeg(from: &std::path::Path, to: &std::path::Path) {
        let small = image::open(from)
            .unwrap()
            .resize_exact(128, 128, image::imageops::FilterType::Triangle)
            .to_luma8();
        let file = std::fs::File::create(to).unwrap();
        image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 70)
            .encode(small.as_raw(), 128, 128, image::ExtendedColorType::L8)
            .unwrap();
    }

    #[test]
    fn similar_mode_groups_resized_copy_with_its_exact_copies() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.jpg");
        let resized = dir.path().join("photo_whatsapp.jpg");
        save_gradient_jpeg(&photo, 95, false);
        fs::copy(&photo, dir.path().join("photo_copy.jpg")).unwrap();
        save_resized_jpeg(&photo, &resized);
        let root = [dir.path().to_str().unwrap().to_string()];

        let result = find_duplicates(&root, true, ScanMode::Similar).unwrap();
        assert_eq!(result.groups.len(), 1);
        let group = &result.groups[0];
        assert_eq!(group.files.len(), 3);
        assert!(group
            .files
            .iter()
            .any(|f| f.path.ends_with("photo_whatsapp.jpg")));
        assert_eq!(group.distance, 0);
        // The largest file stays in the UI: it must be an original, not the resized copy.
        let largest = group.files.iter().max_by_key(|f| f.size).unwrap();
        assert!(!largest.path.ends_with("photo_whatsapp.jpg"));

        // Exact mode stays byte-identical only.
        let exact = find_duplicates(&root, true, ScanMode::Exact).unwrap();
        assert_eq!(exact.groups.len(), 1);
        assert_eq!(exact.groups[0].files.len(), 2);
    }

    #[test]
    fn similar_mode_keeps_look_alike_exact_groups_apart() {
        let dir = tempfile::tempdir().unwrap();
        let high = dir.path().join("high.jpg");
        let low = dir.path().join("low.jpg");
        save_gradient_jpeg(&high, 95, false);
        save_gradient_jpeg(&low, 50, false);
        fs::copy(&high, dir.path().join("high_copy.jpg")).unwrap();
        fs::copy(&low, dir.path().join("low_copy.jpg")).unwrap();
        save_resized_jpeg(&high, &dir.path().join("resized.jpg"));

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Similar,
        )
        .unwrap();
        // Each exact group keeps its own keeper; the resized file joins exactly one of them.
        let sizes: Vec<usize> = result.groups.iter().map(|g| g.files.len()).collect();
        assert_eq!(sizes, vec![3, 2]);
        let with_resized = result
            .groups
            .iter()
            .filter(|g| g.files.iter().any(|f| f.path.ends_with("resized.jpg")))
            .count();
        assert_eq!(with_resized, 1);
    }

    #[test]
    fn similar_mode_cancels_while_grouping() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.jpg");
        save_gradient_jpeg(&photo, 95, false);
        fs::copy(&photo, dir.path().join("photo_copy.jpg")).unwrap();
        save_resized_jpeg(&photo, &dir.path().join("resized.jpg"));
        let cancel = AtomicBool::new(false);

        let result = find_duplicates_with_progress_and_cancel(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Similar,
            |_, _, phase| {
                if phase == "grouping" {
                    cancel.store(true, Ordering::SeqCst);
                }
            },
            &cancel,
        );

        assert!(result.unwrap_err().to_string().contains("cancelled"));
    }

    #[test]
    fn similar_mode_does_not_group_different_images() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.jpg");
        let b = dir.path().join("b_inverted.jpg");
        save_gradient_jpeg(&a, 90, false);
        save_gradient_jpeg(&b, 90, true);

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Similar,
        )
        .unwrap();
        assert!(
            result.groups.is_empty(),
            "gradient and its inverse should not be grouped in Similar mode"
        );
    }

    #[test]
    fn similar_mode_size_filter_bypassed() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a_q95.jpg");
        let b = dir.path().join("b_q50.jpg");
        save_gradient_jpeg(&a, 95, false);
        save_gradient_jpeg(&b, 50, false);

        let size_a = std::fs::metadata(&a).unwrap().len();
        let size_b = std::fs::metadata(&b).unwrap().len();
        assert_ne!(
            size_a, size_b,
            "test precondition: recompressed JPEGs must differ in size"
        );

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Similar,
        )
        .unwrap();
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].files.len(), 2);
    }

    #[test]
    fn exact_mode_uses_lower_threshold() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a_q95.jpg");
        let b = dir.path().join("b_q50.jpg");
        save_gradient_jpeg(&a, 95, false);
        save_gradient_jpeg(&b, 50, false);

        let result = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        assert!(
            result.groups.is_empty(),
            "Exact mode (threshold=10) must not group recompressed JPEGs that Similar mode catches"
        );
    }

    #[test]
    fn delete_nonexistent_path_returns_error() {
        let result = delete_one("/nonexistent/path/to/file.txt".to_string());
        assert!(!result.success);
        assert!(result.error.is_some());
    }

    #[test]
    fn delete_one_moves_the_file_to_the_trash() {
        let dir = tempfile::Builder::new()
            .prefix("revault-trash-test-")
            .tempdir()
            .unwrap();
        // The folder's random name, so the file can be told apart in the Trash.
        let name = dir.path().file_name().unwrap();
        let file = dir.path().join(name);
        fs::write(&file, b"trash me").unwrap();

        let result = delete_one(file.to_str().unwrap().to_string());
        assert!(result.success, "{:?}", result.error);
        assert!(!file.exists());

        // Cleans up, and proves the file was moved, not deleted. A terminal without Full Disk
        // Access may be denied here; only a missing file is a failure.
        #[cfg(target_os = "macos")]
        {
            let trashed = dirs::home_dir().unwrap().join(".Trash").join(name);
            let missing =
                fs::remove_file(trashed).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
            assert!(!missing, "the file is not in the Trash");
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn delete_one_keeps_the_file_when_the_trash_refuses_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("photo.jpg");
        fs::write(&file, b"photo").unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).unwrap();

        let result = delete_one(file.to_str().unwrap().to_string());
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!result.success);
        assert!(result.error.is_some());
        assert!(file.exists());
    }

    #[test]
    fn delete_one_rejects_directories() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let result = delete_one(temp_dir.path().to_str().unwrap().to_string());
        assert!(!result.success);
        assert!(result.error.unwrap().contains("not a regular file"));
    }

    #[test]
    fn delete_one_refuses_files_inside_a_photo_library() {
        let dir = tempfile::tempdir().unwrap();
        let originals = dir.path().join("Photos Library.photoslibrary/originals");
        fs::create_dir_all(&originals).unwrap();
        let photo = originals.join("IMG_1.jpg");
        fs::write(&photo, b"original").unwrap();

        let result = delete_one(photo.to_str().unwrap().to_string());
        assert!(!result.success);
        assert!(result.error.unwrap().contains("managed by another app"));
        assert!(photo.exists());
    }

    #[test]
    fn find_duplicates_skips_photo_libraries_and_refuses_one_as_root() {
        let dir = tempfile::tempdir().unwrap();
        let lib = dir.path().join("iPhoto Library.photolibrary");
        fs::create_dir_all(lib.join("Masters")).unwrap();
        // Byte-identical copies: without the skip these would form a duplicate group.
        fs::write(dir.path().join("a.jpg"), b"same bytes").unwrap();
        fs::write(lib.join("Masters/a.jpg"), b"same bytes").unwrap();

        let root = dir.path().to_str().unwrap().to_string();
        let result = find_duplicates(&[root], true, ScanMode::Exact).unwrap();
        assert_eq!(result.total_scanned, 1);
        assert!(result.groups.is_empty());
        assert_eq!(result.skipped_libraries, 1);

        let err = find_duplicates(&[lib.to_str().unwrap().to_string()], true, ScanMode::Exact)
            .unwrap_err();
        assert!(err.to_string().contains("managed by another app"), "{err}");
    }

    #[test]
    fn find_duplicates_ignores_empty_files_and_appledouble_companions() {
        let dir = tempfile::tempdir().unwrap();
        // A USB stick written by a Mac: identical ._ metadata files beside the photos.
        fs::write(
            dir.path().join("._IMG_1.JPG"),
            b"\x00\x05\x16\x07 AppleDouble",
        )
        .unwrap();
        fs::write(
            dir.path().join("._IMG_2.JPG"),
            b"\x00\x05\x16\x07 AppleDouble",
        )
        .unwrap();
        // Failed downloads: two 0-byte files are byte-identical but not photos.
        fs::write(dir.path().join("broken.jpg"), b"").unwrap();
        fs::write(dir.path().join("failed.jpg"), b"").unwrap();
        fs::write(dir.path().join("IMG_1.JPG"), b"photo").unwrap();
        fs::write(dir.path().join("IMG_1 copy.JPG"), b"photo").unwrap();

        let root = dir.path().to_str().unwrap().to_string();
        let result = find_duplicates(&[root], true, ScanMode::Exact).unwrap();
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].files.len(), 2);
        assert!(result.groups[0]
            .files
            .iter()
            .all(|f| !f.path.contains("._")));
    }

    fn save_pattern(path: &std::path::Path, w: u32, h: u32, blur: f32, contrast: f32) {
        let img: image::GrayImage = image::ImageBuffer::from_fn(w, h, |x, y| {
            let v = if (x / 4 + y / 4) % 2 == 0 {
                64.0
            } else {
                192.0
            };
            image::Luma([(128.0 + (v - 128.0) * contrast) as u8])
        });
        image::imageops::blur(&img, blur).save(path).unwrap();
    }

    fn file_data(
        path: &str,
        size: u64,
        modified: u64,
        sha: u8,
        decoded: Option<Decoded>,
    ) -> FileData {
        FileData {
            path: path.into(),
            size,
            modified,
            sha256: [sha; 32],
            decoded,
        }
    }

    fn paths_keeper_first(files: &[FileData]) -> Vec<String> {
        let data: HashMap<&str, &FileData> = files.iter().map(|f| (f.path.as_str(), f)).collect();
        let mut group: Vec<DuplicateFile> = files
            .iter()
            .map(|f| DuplicateFile {
                path: f.path.clone(),
                size: f.size,
                modified: f.modified,
            })
            .collect();
        keeper_first(&mut group, &data, &AtomicBool::new(false));
        group.into_iter().map(|f| f.path).collect()
    }

    /// Paths in keeper order; each file is (path, size, modified, sha byte).
    fn keeper_order(files: &[(&std::path::Path, u64, u64, u8)]) -> Vec<String> {
        let files: Vec<FileData> = files
            .iter()
            .map(|&(path, size, modified, sha)| {
                let path = path.to_str().unwrap();
                file_data(path, size, modified, sha, decode_and_hash(path).ok())
            })
            .collect();
        paths_keeper_first(&files)
    }

    #[test]
    fn keeper_takes_the_resolution_from_the_first_decode() {
        // Neither file exists: opening them again, as a HEIC needs to tell its size, fails.
        let decoded = |pixels| {
            Some(Decoded {
                hash: ImageHash::from_bytes(&[0; 32]).unwrap(),
                pixels,
            })
        };
        let order = paths_keeper_first(&[
            file_data("/gone/web.heic", 900_000, 1, 1, decoded(100)),
            file_data("/gone/original.heic", 100_000, 2, 2, decoded(400)),
        ]);
        assert_eq!(order, ["/gone/original.heic", "/gone/web.heic"]);
    }

    #[test]
    fn keeper_is_the_highest_resolution_even_when_a_copy_has_more_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("original.png");
        let web = dir.path().join("web.png");
        save_pattern(&original, 400, 300, 0.0, 1.0);
        save_pattern(&web, 200, 150, 0.0, 1.0);
        let order = keeper_order(&[(&web, 900_000, 1, 1), (&original, 100_000, 2, 2)]);
        assert_eq!(order[0], original.to_str().unwrap());
    }

    #[test]
    fn keeper_is_the_clearly_sharper_frame_only_at_the_same_resolution() {
        let dir = tempfile::tempdir().unwrap();
        let sharp = dir.path().join("sharp.png");
        let blurred = dir.path().join("blurred.png");
        let sharp_smaller = dir.path().join("sharp_smaller.png");
        save_pattern(&sharp, 298, 300, 0.0, 1.0); // 0.7% fewer pixels: same resolution
        save_pattern(&blurred, 300, 300, 3.0, 1.0);
        save_pattern(&sharp_smaller, 290, 290, 0.0, 1.0); // 6.6% fewer: a crop, loses
        let order = keeper_order(&[(&blurred, 900_000, 1, 1), (&sharp, 100_000, 1, 2)]);
        assert_eq!(order[0], sharp.to_str().unwrap());
        let order = keeper_order(&[(&blurred, 900_000, 1, 1), (&sharp_smaller, 100_000, 1, 2)]);
        assert_eq!(order[0], blurred.to_str().unwrap());
    }

    #[test]
    fn keeper_falls_back_to_bytes_when_sharpness_is_close() {
        let dir = tempfile::tempdir().unwrap();
        let crisp = dir.path().join("crisp.png");
        let soft = dir.path().join("soft.png");
        save_pattern(&crisp, 300, 300, 0.0, 1.0);
        save_pattern(&soft, 300, 300, 0.0, 0.9); // ~1.23x less Laplacian variance
        let order = keeper_order(&[(&crisp, 100_000, 1, 1), (&soft, 200_000, 1, 2)]);
        assert_eq!(order[0], soft.to_str().unwrap());
    }

    #[test]
    fn keeper_ties_break_on_bytes_then_oldest_then_shortest_path_without_decoding() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, c) = (
            dir.path().join("IMG_1.jpg"),
            dir.path().join("IMG_1 copy.jpg"),
            dir.path().join("IMG_1 copy 2.jpg"),
        );
        // Byte-identical (same digest) and not images at all: only the tie-break may run.
        let order = keeper_order(&[(&c, 5, 10, 7), (&b, 5, 10, 7), (&a, 5, 10, 7)]);
        assert_eq!(order, [&a, &b, &c].map(|p| p.to_str().unwrap().to_string()));
        let order = keeper_order(&[(&a, 5, 10, 7), (&c, 5, 3, 7), (&b, 6, 10, 7)]);
        assert_eq!(order, [&b, &c, &a].map(|p| p.to_str().unwrap().to_string()));
    }

    #[test]
    fn order_keepers_stops_when_cancelled() {
        let cancel = AtomicBool::new(true);
        let group = DuplicateGroup {
            hash: String::new(),
            distance: 0,
            max_distance: 0,
            files: vec![],
        };
        assert!(order_keepers(vec![group], &[], &cancel).is_err());
    }
}
