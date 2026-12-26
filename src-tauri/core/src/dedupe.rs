use image::imageops::{self, FilterType::Triangle};
use image::{GrayImage, RgbImage};
use image_hasher::{HashAlg, HasherConfig, ImageHash};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::{Ordering as Order, Reverse};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::image::budget::par_map;
use crate::scanner::{is_image, is_online_only, Skipped};

const HASH_SIZE: u32 = 16;
/// Similar mode's first sieve: past it two photos are never compared (see `same_picture`).
const PERCEPTUAL_THRESHOLD_SIMILAR: u32 = 24;
/// Clusters are compared in batches of about this many photos, which take 0.4 MB each.
const COMPARED_AT_ONCE: usize = 500;
const CANCELLED_ERROR: &str = "dedupe scan cancelled";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanMode {
    Exact,
    Similar,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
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

fn modified_secs(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .map(|t| {
            t.duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        })
        .unwrap_or(0)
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
    let modified = modified_secs(&meta);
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

/// Tells a file by any path to it. A disk can show one file at two places that `canonicalize`
/// does not join: `/Users` and `/System/Volumes/Data/Users` on macOS, a bind mount on Linux.
/// A hard link is a file of its own, told by its folder and its name. The size and the date are
/// for network disks, where two files can carry the same number.
#[cfg(unix)]
type FileIdentity = (
    u64,
    u64,
    u64,
    std::time::SystemTime,
    Option<(u64, u64, std::ffi::OsString)>,
);

#[cfg(unix)]
fn file_identity(path: &Path) -> std::io::Result<FileIdentity> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::symlink_metadata(path)?;
    let link = match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) if meta.nlink() > 1 => {
            let folder = fs::metadata(folder)?;
            Some((folder.dev(), folder.ino(), name.to_owned()))
        }
        _ => None,
    };
    Ok((meta.dev(), meta.ino(), meta.len(), meta.modified()?, link))
}

/// Windows resolves a path from the open file, so drives, junctions and mounted folders already
/// come out as one.
#[cfg(not(unix))]
type FileIdentity = PathBuf;

#[cfg(not(unix))]
fn file_identity(path: &Path) -> std::io::Result<FileIdentity> {
    Ok(path.to_path_buf())
}

fn collect_images_recursive(
    path: &Path,
    recursive: bool,
    images: &mut Vec<String>,
    errors: &mut Vec<String>,
    seen: &mut HashSet<FileIdentity>,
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
                    // The photo that stays could be one that was thrown away.
                    let wanted_dir =
                        meta.is_dir() && recursive && !crate::paths::is_trash(&entry_path);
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
    seen: &mut HashSet<FileIdentity>,
) {
    let found = path
        .canonicalize()
        .and_then(|canonical| Ok((file_identity(&canonical)?, canonical)));
    match found {
        Ok((identity, canonical)) => {
            if seen.insert(identity) {
                match canonical.into_os_string().into_string() {
                    Ok(path) => images.push(path),
                    Err(_) => errors.push(format!("{}: not a valid name", path.display())),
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
                crate::paths::reject_trash(&canonical)?;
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

    let unopened = Mutex::new(HashSet::new());
    let groups = match mode {
        // Exact mode stops at the bytes, so the label means identical, not visually similar.
        ScanMode::Exact => by_content(0..files_data.len(), &files_data)
            .filter(|copies| copies.len() > 1)
            .map(|mut copies| {
                keeper_first(&mut copies, &files_data, &HashMap::new());
                copies
            })
            .collect(),
        ScanMode::Similar => {
            on_progress(total, total, "grouping");
            let mut clusters = near_clusters(&files_data, cancel)?.into_iter();
            let mut groups = Vec::new();
            loop {
                let mut held = 0;
                let batch: Vec<Vec<usize>> = std::iter::from_fn(|| {
                    let next = (held < COMPARED_AT_ONCE)
                        .then(|| clusters.next())
                        .flatten()?;
                    held += next.len();
                    Some(next)
                })
                .collect();
                if batch.is_empty() {
                    break groups;
                }
                groups.extend(
                    par_map(batch, |c| {
                        group_look_alikes(c, &files_data, cancel, &unopened)
                    })
                    .concat(),
                );
            }
        }
    };
    check_cancelled(cancel)?;
    let unopened = unopened
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    // Their bytes still find identical copies; what they show was never compared.
    collect_errors.extend(
        files_data
            .iter()
            .filter(|f| similar && (f.decoded.is_none() || unopened.contains(&f.sha256)))
            .map(|f| format!("{}: could not be decoded", f.path)),
    );
    let mut groups: Vec<DuplicateGroup> = groups
        .iter()
        .map(|group| to_result(group, &files_data))
        .collect();
    groups
        .sort_by(|a, b| (b.files.len(), &a.files[0].path).cmp(&(a.files.len(), &b.files[0].path)));
    Ok(FindDuplicatesResult {
        groups,
        total_scanned,
        errors: collect_errors,
        not_downloaded: skipped.not_downloaded,
        skipped_libraries: skipped.libraries,
    })
}

/// How far apart the hashes of two photos are; `None` if one of them could not be decoded.
fn hash_distance(a: &FileData, b: &FileData) -> Option<u32> {
    Some(a.decoded.as_ref()?.hash.dist(&b.decoded.as_ref()?.hash))
}

/// `group` holds the kept file first; every distance is to that file.
fn to_result(group: &[usize], files: &[FileData]) -> DuplicateGroup {
    let kept = &files[group[0]];
    let distances = group[1..]
        .iter()
        .map(|&i| hash_distance(kept, &files[i]).unwrap_or(0));
    DuplicateGroup {
        // Not the perceptual hash: two groups can share one, and the UI tells groups apart by this.
        hash: sha256_to_hex(&kept.sha256),
        distance: distances.clone().min().unwrap_or(0),
        max_distance: distances.max().unwrap_or(0),
        files: group
            .iter()
            .map(|&i| DuplicateFile {
                path: files[i].path.clone(),
                size: files[i].size,
                modified: files[i].modified,
            })
            .collect(),
    }
}

/// Byte-identical files together, ordered by hash so no result depends on the reading order.
fn by_content(
    indices: impl IntoIterator<Item = usize>,
    files: &[FileData],
) -> impl Iterator<Item = Vec<usize>> {
    let mut contents: BTreeMap<[u8; 32], Vec<usize>> = BTreeMap::new();
    for i in indices {
        contents.entry(files[i].sha256).or_default().push(i);
    }
    contents.into_values()
}

/// Files linked by the same bytes or a close hash, directly or through others. Only these can
/// share a group, so only these are decoded again to compare them in detail.
fn near_clusters(
    files: &[FileData],
    cancel: &AtomicBool,
) -> Result<Vec<Vec<usize>>, Box<dyn std::error::Error>> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..files.len()).collect();
    for i in 0..files.len() {
        check_cancelled(cancel)?;
        for j in 0..i {
            if files[i].sha256 == files[j].sha256
                || hash_distance(&files[i], &files[j])
                    .is_some_and(|d| d <= PERCEPTUAL_THRESHOLD_SIMILAR)
            {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            }
        }
    }
    let mut clusters: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..files.len() {
        clusters.entry(root(&mut parent, i)).or_default().push(i);
    }
    Ok(clusters.into_values().filter(|c| c.len() > 1).collect())
}

/// Splits a cluster into groups, kept file first, in which every file is the same picture as
/// the one that is kept. Incomplete if the scan is cancelled; the caller checks. The contents
/// that could not be opened again go to `unopened`.
/// shortcut: a single cluster is held whole, 0.4 MB per different photo; move the pictures to
/// a temporary file if clusters of many thousands turn up.
fn group_look_alikes(
    cluster: Vec<usize>,
    files: &[FileData],
    cancel: &AtomicBool,
    unopened: &Mutex<HashSet<[u8; 32]>>,
) -> Vec<Vec<usize>> {
    let not_opened = |i: usize| {
        unopened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(files[i].sha256);
    };
    let contents: Vec<Vec<usize>> = by_content(cluster, files).collect();
    let keep_pages = contents.len() <= PAGES_KEPT;
    let looks: HashMap<[u8; 32], Look> = if contents.len() > 1 {
        par_map(contents.iter().map(|c| c[0]).collect(), |i: usize| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let look = Look::open(&files[i].path, keep_pages);
            if look.is_none() {
                not_opened(i);
            }
            Some((files[i].sha256, look?))
        })
        .into_iter()
        .flatten()
        .collect()
    } else {
        HashMap::new()
    };
    let near = |i: usize, j: usize| {
        hash_distance(&files[i], &files[j]).filter(|&d| d <= PERCEPTUAL_THRESHOLD_SIMILAR)
    };
    let page = |i: usize| {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let look = looks.get(&files[i].sha256)?;
        let page = look.page.clone().or_else(|| open_page(&files[i].path));
        if page.is_none() {
            not_opened(i);
        }
        page
    };
    // Splits files into the ones that are the same picture as `kept`, and the rest.
    let split = |kept: usize, among: Vec<usize>| -> (Vec<usize>, Vec<usize>) {
        let kept_look = looks.get(&files[kept].sha256);
        // Most are told apart here. What passes may be opened again, so that goes through
        // `par_map`, which bounds the decodes.
        let matched: Vec<(usize, Option<Overlay>)> = among
            .into_par_iter()
            .map(|i| {
                let look = looks.get(&files[i].sha256);
                let overlay = (!cancel.load(Ordering::Relaxed) && near(kept, i).is_some())
                    .then(|| same_picture(kept_look?, look?))
                    .flatten();
                (i, overlay)
            })
            .collect();
        let kept_page = matched
            .iter()
            .any(|(i, overlay)| overlay.is_some() && files[*i].sha256 != files[kept].sha256)
            // On a thread of its own, which gives its decode budget back when it ends: this one
            // waits for the threads below, and holding budget they need would block them all.
            .then(|| par_map(vec![kept], page).pop().flatten())
            .flatten();
        let checked = par_map(matched, |(i, overlay)| {
            let same = files[i].sha256 == files[kept].sha256
                || overlay.is_some_and(|overlay| {
                    kept_page
                        .as_ref()
                        .zip(page(i).as_ref())
                        .is_some_and(|(kept, page)| same_print(kept, page, overlay))
                });
            (i, same)
        });
        let (mut same, mut other) = (Vec::new(), Vec::new());
        for (i, is_same) in checked {
            if is_same { &mut same } else { &mut other }.push(i);
        }
        (same, other)
    };
    // Orders the group and takes out what is not the same picture as the kept file, until
    // choosing the file to keep changes nothing. Everything already matches `checked`.
    let settle = |group: &mut Vec<usize>, mut checked: usize| {
        let mut dropped: Vec<usize> = Vec::new();
        loop {
            keeper_first(group, files, &looks);
            let kept = group[0];
            if files[kept].sha256 == files[checked].sha256 {
                return dropped;
            }
            checked = kept;
            let (same, other) = split(kept, std::mem::take(group));
            *group = same;
            dropped.extend(other);
        }
    };

    // A resized or re-encoded copy of a photo that also has a byte-identical copy joins
    // that exact group (the closest one), so all its copies are offered together. Two exact
    // groups that look alike stay apart: merging them would send a distinct version to the
    // Trash on a look-based guess, while each group alone only ever trashes byte copies.
    let (mut groups, singles): (Vec<_>, Vec<_>) = contents.into_iter().partition(|c| c.len() > 1);
    let mut alone = Vec::new();
    for i in singles.concat() {
        let mut closest: Vec<(u32, usize)> = groups
            .iter()
            .enumerate()
            .filter_map(|(g, group)| Some((near(i, group[0])?, g)))
            .collect();
        closest.sort_unstable();
        match closest
            .iter()
            .find(|&&(_, g)| split(groups[g][0], vec![i]).1.is_empty())
        {
            Some(&(_, g)) => groups[g].push(i),
            None => alone.push(i),
        }
    }
    for group in &mut groups {
        let copy = group[0];
        alone.extend(settle(group, copy));
    }
    // The best photo left takes its copies, then the next best.
    while !alone.is_empty() {
        alone.sort_by(|&a, &b| better_first(&files[a], &files[b]));
        let best = alone.remove(0);
        let (mut group, rest) = split(best, alone);
        group.push(best);
        alone = rest;
        // `best` had its turn, so the list always gets shorter.
        alone.extend(settle(&mut group, best).into_iter().filter(|&i| i != best));
        if group.len() > 1 {
            groups.push(group);
        }
    }
    groups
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

/// The most pixels, then most bytes, then oldest modification, then shortest path (`IMG_1.jpg`
/// before `IMG_1 copy.jpg`).
fn better_first(a: &FileData, b: &FileData) -> Order {
    let key = |f: &FileData| {
        (
            Reverse(f.decoded.as_ref().map_or(0, |d| d.pixels)),
            Reverse(f.size),
            f.modified,
            f.path.len(),
        )
    };
    key(a).cmp(&key(b)).then_with(|| a.path.cmp(&b.path))
}

/// Puts the file to keep first: the most pixels; among files of the same resolution, one at
/// least `SHARPER_BY` sharper than the rest; otherwise the tie-break of `better_first`.
fn keeper_first(group: &mut [usize], files: &[FileData], looks: &HashMap<[u8; 32], Look>) {
    group.sort_by(|&a, &b| better_first(&files[a], &files[b]));
    let pixels = |i: usize| files[i].decoded.as_ref().map_or(0, |d| d.pixels) as f64;
    let min_px = pixels(group[0]) * (1.0 - SAME_RESOLUTION);
    let mut seen = HashSet::new();
    let scores: Option<Vec<(f64, usize)>> = (0..group.len())
        .take_while(|&at| pixels(group[at]) >= min_px)
        .filter(|&at| seen.insert(files[group[at]].sha256))
        .map(|at| Some((looks.get(&files[group[at]].sha256)?.sharpness?, at)))
        .collect();
    let Some(mut scores) = scores else { return };
    scores.sort_by(|a, b| b.0.total_cmp(&a.0));
    if scores.len() > 1 && scores[0].0 >= SHARPER_BY * scores[1].0 {
        group[..=scores[0].1].rotate_right(1);
    }
}

/// Variance of the Laplacian of the luma: higher is sharper.
fn sharpness(grey: &GrayImage) -> Option<f64> {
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

/// Sides of the squares two photos are compared at, coarse to fine: the coarse ones line the
/// pictures up and tell most different ones apart for very little.
const LOOK_SIDES: [usize; 5] = [32, 64, 128, 256, 512];
/// Colour needs no detail.
const COLOUR_SIDE: usize = 64;
/// Side of the tiles compared one by one: about a word of an A4 page at the finest square.
const TILE: usize = 8;
/// Worst share of a tile's detail that may differ (0 the same, 1 unrelated). Two invoices with
/// other clients are over 1, but a digit that changes can stay under it: see `PAGE_LIMIT`.
const DETAIL_LIMIT: f64 = 0.3;
/// The same for the coarse squares, where a crop is not lined up yet.
const COARSE_LIMIT: f64 = 0.6;
/// Colour levels (0-255) a tile may be off by, once the brightness is evened out. A HEIC
/// against its JPEG stays under 18.
const COLOUR_LIMIT: f64 = 20.0;
/// The same for two pictures without any detail, where evening out the brightness would turn
/// one plain colour into the other.
const PLAIN_COLOUR_LIMIT: f64 = 10.0;
/// Average gray levels that still count as the same photo brightened.
const BRIGHTNESS_LIMIT: f64 = 50.0;
/// Largest share of a side that a slight crop takes away. What one photo has and the other
/// lacks cannot be compared, so it has to stay small.
const CROP_LIMIT: f64 = 0.15;
/// How far, as a share of the side, one photo may stick out of the other. A crop lies inside
/// the original; a scrolled screenshot does not.
const OUTSIDE_LIMIT: f64 = 0.01;

/// Side of the square two photos are compared at for the small print: a 10 pt digit of an A4
/// page is about 17 px tall there.
const PAGE_SIDE: usize = 2048;
/// Tiles of about one digit.
const PAGE_TILE: usize = 16;
/// Largest share of the detail of such a tile that may differ. Measured on 8,061 pairs of pages
/// that differ in 5/6, 3/8, 1/7, 0/8 or 6/8 (10 to 12 pt, 1240 to 2480 px wide, and copies of
/// them): only 8 pass, all 6/8 in photos of a page reduced to 640 px. Of 1,376 copies of photos,
/// screenshots and pages 91% pass.
const PAGE_LIMIT: f64 = 0.045;
/// Variance that counts as compression noise; ink on paper has far more.
const PAGE_NOISE: f64 = 3500.0;
/// Below this many pixels on the long side print gets blurred and pale, so less is forgiven.
const SMALL_PAGE: u32 = 600;
const SMALL_PAGE_NOISE: f64 = 2000.0;
/// Side of the cells `paper_cells` looks at, and how much of their surroundings has to be one
/// shade: 0.6 to 0.9 in pages of close 10 pt text, less where a photo has texture.
const PAPER_CELL: usize = 32;
const PAPER_SHARE: f64 = 0.6;
/// Clusters up to this many photos keep their pages in memory (4 MB each) instead of opening
/// the files again to compare the text.
const PAGES_KEPT: usize = 8;

/// A photo squeezed into small squares, to compare it with others without opening it again.
struct Look {
    size: (u32, u32),
    /// At `SHARPNESS_SIDE`, as in the study that set `SHARPER_BY`.
    sharpness: Option<f64>,
    /// One per side in `LOOK_SIDES`.
    luma: Vec<GrayImage>,
    colour: RgbImage,
    /// See `page_of`; kept only for small clusters.
    page: Option<GrayImage>,
}

/// The photo at the size its text is compared at, in gray.
fn page_of(rgb: &RgbImage) -> GrayImage {
    let side = PAGE_SIDE as u32;
    let (w, h) = (rgb.width().min(side), rgb.height().min(side));
    image::DynamicImage::from(imageops::resize(rgb, w, h, Triangle)).into_luma8()
}

fn open_page(path: &str) -> Option<GrayImage> {
    Some(page_of(&visible_rgb(
        crate::image::io::open_image(path).ok()?,
    )))
}

/// Over gray, so black text on a clear background shows as well as white text.
fn visible_rgb(img: image::DynamicImage) -> RgbImage {
    if img.color().has_alpha() {
        crate::image::io::flatten_alpha_over(&img.into_rgba8(), 128)
    } else {
        img.into_rgb8()
    }
}

impl Look {
    fn open(path: &str, keep_page: bool) -> Option<Look> {
        let img = crate::image::io::open_image(path).ok()?;
        let size = (img.width(), img.height());
        let sharpness = sharpness(
            &img.resize(SHARPNESS_SIDE, SHARPNESS_SIDE, Triangle)
                .to_luma8(),
        );
        let rgb = visible_rgb(img);
        let page = keep_page.then(|| page_of(&rgb));
        let finest = LOOK_SIDES[LOOK_SIDES.len() - 1] as u32;
        let rgb = imageops::resize(&rgb, finest, finest, Triangle);
        let luma = image::DynamicImage::from(rgb.clone()).into_luma8();
        Some(Look {
            size,
            sharpness,
            luma: LOOK_SIDES
                .map(|n| imageops::resize(&luma, n as u32, n as u32, Triangle))
                .into(),
            colour: imageops::resize(&rgb, COLOUR_SIDE as u32, COLOUR_SIDE as u32, Triangle),
            page,
        })
    }
}

/// `scale * x + shift`.
#[derive(Clone, Copy)]
struct Line {
    scale: f64,
    shift: f64,
}

impl Line {
    fn at(self, x: f64) -> f64 {
        self.scale * x + self.shift
    }

    /// Where pixel `i` of a square of side `n` falls, for a line around the centre in units of
    /// the whole side.
    fn pixel(self, i: usize, n: usize) -> f64 {
        let n = n as f64;
        (self.at((i as f64 + 0.5) / n - 0.5) + 0.5) * n - 0.5
    }
}

/// Weighted least squares: the `Line` that best gives `y` as `scale * x + shift * one`.
#[derive(Default)]
struct Fit {
    xx: f64,
    x1: f64,
    oo: f64,
    xy: f64,
    oy: f64,
}

impl Fit {
    fn add(&mut self, weight: f64, x: f64, one: f64, y: f64) {
        self.xx += weight * x * x;
        self.x1 += weight * x * one;
        self.oo += weight * one * one;
        self.xy += weight * x * y;
        self.oy += weight * one * y;
    }

    /// `ridge` keeps the line still where the picture is too flat to tell.
    fn solve(&self, ridge: f64) -> Line {
        let (xx, oo) = (self.xx + ridge, self.oo + ridge);
        let det = xx * oo - self.x1 * self.x1;
        Line {
            scale: (self.xy * oo - self.x1 * self.oy) / det,
            shift: (xx * self.oy - self.x1 * self.xy) / det,
        }
    }
}

/// Where the darker of two photos falls on the brighter one, and how it gets as bright.
#[derive(Clone, Copy)]
struct Overlay {
    /// Whether the second photo compared is the brighter one.
    second_is_brighter: bool,
    x: Line,
    y: Line,
    tone: Line,
}

impl Overlay {
    /// Channel `c` of the darker square at every pixel of the brighter one, both of side `n`,
    /// as bright as that one; NaN where the darker photo has nothing.
    fn lay(&self, dark: &[u8], channels: usize, c: usize, n: usize) -> Vec<f32> {
        // The pixel before each point, and how far past it the point is.
        let points = |line: Line| -> Vec<Option<(usize, f32)>> {
            let last = (n - 1) as f64;
            let point = |at: f64| {
                let before = (at as usize).min(n - 2);
                (before, (at - before as f64) as f32)
            };
            (0..n)
                .map(|i| Some(line.pixel(i, n)).filter(|at| (0.0..=last).contains(at)))
                .map(|at| at.map(point))
                .collect()
        };
        let (columns, rows) = (points(self.x), points(self.y));
        let (scale, shift) = (self.tone.scale as f32, self.tone.shift as f32);
        let mut out = vec![f32::NAN; n * n];
        for (row, out) in rows.iter().zip(out.chunks_exact_mut(n)) {
            let Some((j, v)) = *row else { continue };
            for (column, out) in columns.iter().zip(out) {
                let Some((i, u)) = *column else { continue };
                let at = |i: usize, j: usize| f32::from(dark[(j * n + i) * channels + c]);
                let across = |j: usize| at(i, j) + u * (at(i + 1, j) - at(i, j));
                *out = (across(j) + v * (across(j + 1) - across(j))) * scale + shift;
            }
        }
        out
    }

    /// Both photos in a square of side `n`, each as blurred as the one with less detail.
    fn squares(
        &self,
        (bright, bright_size): (&GrayImage, (u32, u32)),
        (dark, dark_size): (&GrayImage, (u32, u32)),
        n: usize,
    ) -> (GrayImage, GrayImage) {
        let n = n as u32;
        let square = |img: &GrayImage, own: (u32, u32), other: (f64, f64)| {
            let side =
                |own: u32, other: f64| (f64::from(own).min(other).round() as u32).clamp(1, n);
            let (w, h) = (side(own.0, other.0), side(own.1, other.1));
            if (w, h) == (n, n) && img.dimensions() == (n, n) {
                return img.clone();
            }
            imageops::resize(&imageops::resize(img, w, h, Triangle), n, n, Triangle)
        };
        let (x, y) = (self.x.scale.abs().max(0.1), self.y.scale.abs().max(0.1));
        let size = |(w, h): (u32, u32)| (f64::from(w), f64::from(h));
        let ((bw, bh), (dw, dh)) = (size(bright_size), size(dark_size));
        (
            square(bright, bright_size, (dw * x, dh * y)),
            square(dark, dark_size, (bw / x, bh / y)),
        )
    }
}

/// Lines two photos up if they are the same picture: recompressed, resized, slightly cropped or
/// brightened. Their hashes alone cannot tell two invoices, chats or plain colours apart.
/// Compares them tile by tile, so a small part that differs is not averaged away by a page that
/// does not. `same_print` has to look at the small print.
fn same_picture(a: &Look, b: &Look) -> Option<Overlay> {
    let finest = LOOK_SIDES.len() - 1;
    // The highlights a brighter copy lost can be redone, not undone: from dark to bright. The
    // pixels break a tie, so it does not matter which photo comes first.
    let second_is_brighter = mean(&a.luma[0])
        .total_cmp(&mean(&b.luma[0]))
        .then_with(|| a.luma[finest].as_raw().cmp(b.luma[finest].as_raw()))
        .is_lt();
    let (bright, dark) = if second_is_brighter { (b, a) } else { (a, b) };
    if mean(&bright.luma[0]) - mean(&dark.luma[0]) > BRIGHTNESS_LIMIT {
        return None;
    }
    let identity = Line {
        scale: 1.0,
        shift: 0.0,
    };
    let mut overlay = Overlay {
        second_is_brighter,
        x: identity,
        y: identity,
        tone: identity,
    };
    if variance(&bright.luma[finest]) < 16.0 && variance(&dark.luma[finest]) < 16.0 {
        return (!colour_differs(bright, dark, overlay, PLAIN_COLOUR_LIMIT)).then_some(overlay);
    }
    for (level, &n) in LOOK_SIDES.iter().enumerate() {
        let (bright, dark) = overlay.squares(
            (&bright.luma[level], bright.size),
            (&dark.luma[level], dark.size),
            n,
        );
        // Compression noise, which grows with the contrast of the picture, is not a difference.
        let noise = (0.09 * variance(&bright)).clamp(16.0, 256.0);
        let differs = |overlay: Overlay, limit: f64| {
            let laid = overlay.lay(&dark, 1, 0, n);
            detail_differs(&bright, &laid, n, TILE, noise, |_, _| limit)
        };
        // Lined up at the square before: most different pictures end here, for very little.
        if level > 1 && differs(overlay, COARSE_LIMIT) {
            return None;
        }
        align(&bright, &dark, n, &mut overlay);
        if level == finest && differs(overlay, DETAIL_LIMIT) {
            return None;
        }
    }
    let inside = [overlay.x, overlay.y].iter().all(|line| {
        let cropped = (1.0 - line.scale).abs();
        cropped <= CROP_LIMIT && line.shift.abs() <= cropped / 2.0 + OUTSIDE_LIMIT
    });
    (inside && !colour_differs(bright, dark, overlay, COLOUR_LIMIT)).then_some(overlay)
}

/// Whether two photos `same_picture` lined up also match digit by digit. Only what is on an
/// even background is held to this: fur or leaves change whenever a photo is resized or saved.
fn same_print(a: &GrayImage, b: &GrayImage, mut overlay: Overlay) -> bool {
    let (bright, dark) = if overlay.second_is_brighter {
        (b, a)
    } else {
        (a, b)
    };
    let long_side = |page: &GrayImage| page.width().max(page.height());
    let noise = if long_side(a).min(long_side(b)) < SMALL_PAGE {
        SMALL_PAGE_NOISE
    } else {
        PAGE_NOISE
    };
    let n = PAGE_SIDE;
    // From the photo with more pixels: print that is blurred looks like the texture of a photo.
    let pixels = |page: &GrayImage| u64::from(page.width()) * u64::from(page.height());
    let bright_is_sharper = pixels(bright) >= pixels(dark);
    let sharper = if bright_is_sharper { bright } else { dark };
    let sharper = imageops::resize(sharper, n as u32, n as u32, Triangle);
    let (bright, dark) =
        overlay.squares((bright, bright.dimensions()), (dark, dark.dimensions()), n);
    align(&bright, &dark, n, &mut overlay);
    let paper = if bright_is_sharper {
        paper_cells(sharper.iter().copied())
    } else {
        let laid = overlay.lay(&sharper, 1, 0, n);
        paper_cells(laid.into_iter().map(|v| v as u8))
    };
    let laid = overlay.lay(&dark, 1, 0, n);
    let compared = laid.iter().filter(|v| v.is_finite()).count();
    compared * 2 > n * n
        && !detail_differs(&bright, &laid, n, PAGE_TILE, noise, |x, y| {
            if paper[y / PAPER_CELL * (n / PAPER_CELL) + x / PAPER_CELL] {
                PAGE_LIMIT
            } else {
                f64::INFINITY
            }
        })
}

/// For each cell of a square of side `PAGE_SIDE`, whether most of what surrounds it (six lines
/// of text) is one even shade. Paper and screens are, even in a page full of text.
fn paper_cells(page: impl Iterator<Item = u8>) -> Vec<bool> {
    const SHADES: usize = 32;
    let cells = PAGE_SIDE / PAPER_CELL;
    let mut shades = vec![[0u32; SHADES]; cells * cells];
    for (i, v) in page.enumerate() {
        let (x, y) = (i % PAGE_SIDE, i / PAGE_SIDE);
        shades[y / PAPER_CELL * cells + x / PAPER_CELL][usize::from(v) * SHADES / 256] += 1;
    }
    let around = |at: usize| at.saturating_sub(3)..(at + 4).min(cells);
    (0..cells * cells)
        .map(|cell| {
            let mut sum = [0u32; SHADES];
            for y in around(cell / cells) {
                for x in around(cell % cells) {
                    for (sum, count) in sum.iter_mut().zip(shades[y * cells + x]) {
                        *sum += count;
                    }
                }
            }
            let even = sum.windows(3).map(|w| w.iter().sum::<u32>()).max();
            f64::from(even.unwrap_or(0)) >= PAPER_SHARE * f64::from(sum.iter().sum::<u32>())
        })
        .collect()
}

fn mean(img: &GrayImage) -> f64 {
    let sum: u64 = img.iter().map(|&v| u64::from(v)).sum();
    sum as f64 / img.len() as f64
}

fn variance(img: &GrayImage) -> f64 {
    let squares: u64 = img.iter().map(|&v| u64::from(v).pow(2)).sum();
    squares as f64 / img.len() as f64 - mean(img).powi(2)
}

/// Moves, scales and brightens `dark` onto `bright`, starting from what the coarser square
/// gave (Gauss-Newton on the brightness difference).
fn align(bright: &GrayImage, dark: &GrayImage, n: usize, overlay: &mut Overlay) {
    let side = n as f64;
    let from_centre = |i: usize| (i as f64 + 0.5) / side - 0.5;
    // A quarter of a million points are plenty.
    let step = (n / 512).max(1);
    for _ in 0..20 {
        let laid = overlay.lay(dark, 1, 0, n);
        let (mut fit_x, mut fit_y, mut fit_tone) = (Fit::default(), Fit::default(), Fit::default());
        for y in (1..n - 1).step_by(step) {
            for x in (1..n - 1).step_by(step) {
                let i = y * n + x;
                let (dx, dy) = (laid[i + 1] - laid[i - 1], laid[i + n] - laid[i - n]);
                let (want, have) = (f64::from(bright.as_raw()[i]), f64::from(laid[i]));
                // Outside the darker picture; or white in both, which says nothing.
                if !(dx + dy).is_finite() || (want >= 254.0 && have >= 254.0) {
                    continue;
                }
                let off = want - have;
                // What really differs must not pull the rest out of line.
                let weight = 1.0 / (1.0 + (off / 12.0).powi(2));
                let (dx, dy) = (f64::from(dx) * side / 2.0, f64::from(dy) * side / 2.0);
                fit_x.add(weight, dx * from_centre(x), dx, off);
                fit_y.add(weight, dy * from_centre(y), dy, off);
                fit_tone.add(weight, have - 128.0, 1.0, off);
            }
        }
        let points = side / step as f64;
        let (dx, dy) = (
            fit_x.solve(side * points * points),
            fit_y.solve(side * points * points),
        );
        let dt = fit_tone.solve(points);
        for (line, step) in [(&mut overlay.x, dx), (&mut overlay.y, dy)] {
            line.scale += step.scale;
            line.shift += step.shift;
        }
        // The new tone is a line on top of the one already applied.
        overlay.tone = Line {
            scale: overlay.tone.scale * (1.0 + dt.scale),
            shift: overlay.tone.shift * (1.0 + dt.scale) + dt.shift - 128.0 * dt.scale,
        };
        let moved = |step: Line| (step.scale.abs() / 2.0 + step.shift.abs()) * side;
        if moved(dx) < 0.05 && moved(dy) < 0.05 && dt.scale.abs() * 128.0 + dt.shift.abs() < 0.5 {
            break;
        }
    }
}

/// Whether some tile's detail differs by more than the limit where its centre is: the variance
/// of the difference over the variance of both. Tiles that lie outside the darker picture are left out.
fn detail_differs(
    bright: &GrayImage,
    laid: &[f32],
    n: usize,
    tile: usize,
    noise: f64,
    limit: impl Fn(usize, usize) -> f64,
) -> bool {
    let starts = || (0..=n - tile).step_by(tile / 2);
    starts().any(|top| {
        starts().any(|left| {
            let (mut count, mut a, mut b, mut d) = (0.0, [0.0; 2], [0.0; 2], [0.0; 2]);
            for y in top..top + tile {
                let row = y * n + left..y * n + left + tile;
                for (&want, &have) in bright.as_raw()[row.clone()].iter().zip(&laid[row]) {
                    if have.is_nan() {
                        continue;
                    }
                    let (want, have) = (f64::from(want), f64::from(have.clamp(0.0, 255.0)));
                    count += 1.0;
                    for (acc, v) in [(&mut a, want), (&mut b, have), (&mut d, want - have)] {
                        acc[0] += v;
                        acc[1] += v * v;
                    }
                }
            }
            let [a, b, d] = [a, b, d].map(|[sum, squares]| squares - sum * sum / count);
            let limit = limit(left + tile / 2, top + tile / 2);
            count >= (tile * tile / 2) as f64 && d > limit * (a + b + count * noise)
        })
    })
}

/// Whether some part of the picture has another colour once lined up.
fn colour_differs(bright: &Look, dark: &Look, overlay: Overlay, limit: f64) -> bool {
    const PART: usize = 4;
    let n = COLOUR_SIDE;
    let starts = || (0..n).step_by(PART);
    (0..3).any(|c| {
        let laid = overlay.lay(&dark.colour, 3, c, n);
        starts().any(|top| {
            starts().any(|left| {
                let (mut count, mut off) = (0.0, 0.0);
                for y in top..top + PART {
                    let row = y * n + left..y * n + left + PART;
                    let want = &bright.colour.as_raw().as_chunks::<3>().0[row.clone()];
                    for (want, &have) in want.iter().zip(&laid[row]) {
                        if !have.is_nan() {
                            count += 1.0;
                            off += f64::from(want[c]) - f64::from(have.clamp(0.0, 255.0));
                        }
                    }
                }
                count >= (PART * PART / 2) as f64 && off.abs() > limit * count
            })
        })
    })
}

#[derive(Serialize)]
pub struct DeleteResult {
    pub path: String,
    pub success: bool,
    pub error: Option<String>,
    /// It stayed because it, or the photo that stays, is not as the search found it.
    pub changed: bool,
}

/// The only call into the `trash` crate. It never deletes for good: where the OS has no
/// Trash for the file, the file stays and the error is returned.
pub(crate) fn move_to_trash(path: &Path) -> Result<(), trash::Error> {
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

/// A copy to move, and the photo of its group that stays, both as the search found them.
#[derive(Deserialize)]
pub struct CopyToTrash {
    pub file: DuplicateFile,
    pub kept: DuplicateFile,
}

const CHANGED_ERROR: &str = "changed since the search, search again";

/// Where the file is, if it is still the one the search found.
fn as_searched(file: &DuplicateFile) -> Option<PathBuf> {
    let canonical = crate::paths::validate_input_path(&file.path, false).ok()?;
    // Not followed: a link that took the photo's place is not the photo.
    let meta = fs::symlink_metadata(&file.path).ok()?;
    (meta.is_file() && meta.len() == file.size && modified_secs(&meta) == file.modified)
        .then_some(canonical)
}

fn move_copy(
    copy: &CopyToTrash,
    to_trash: impl Fn(&Path) -> Result<(), trash::Error>,
) -> Result<(), String> {
    let path = as_searched(&copy.file).ok_or(CHANGED_ERROR)?;
    // Without the photo that stays, this copy may be the last one. The same file by two paths
    // (a folder that became a link) is no copy either.
    let kept = as_searched(&copy.kept).ok_or(CHANGED_ERROR)?;
    match (file_identity(&path), file_identity(&kept)) {
        (Ok(copy), Ok(kept)) if copy != kept => {}
        _ => return Err(CHANGED_ERROR.into()),
    }
    crate::paths::reject_trash(&kept)?;
    // Defense in depth: scans never list library files, but the IPC takes any path.
    crate::paths::reject_library_bundle(&path)?;
    to_trash(&path).map_err(|e| e.to_string())
}

/// Moves each copy to the OS trash, looking again at it and at the photo that stays just before;
/// per-file failures are reported, not fatal.
pub fn delete_files(copies: Vec<CopyToTrash>) -> Vec<DeleteResult> {
    delete_files_with(copies, move_to_trash)
}

fn delete_files_with(
    copies: Vec<CopyToTrash>,
    to_trash: impl Fn(&Path) -> Result<(), trash::Error>,
) -> Vec<DeleteResult> {
    copies
        .into_iter()
        .map(|copy| {
            let moved = move_copy(&copy, &to_trash);
            DeleteResult {
                path: copy.file.path,
                success: moved.is_ok(),
                changed: moved.as_ref().is_err_and(|e| e == CHANGED_ERROR),
                error: moved.err(),
            }
        })
        .collect()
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
        // Nobody saw what it shows, so the scan cannot say it has no look-alike.
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].contains("corrupt.png"));

        // Exact mode only needs the bytes.
        let exact = find_duplicates(
            &[dir.path().to_str().unwrap().to_string()],
            true,
            ScanMode::Exact,
        )
        .unwrap();
        assert_eq!(exact.errors, Vec::<String>::new());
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

    /// The file as a search would list it.
    fn searched(path: &Path) -> DuplicateFile {
        let meta = fs::metadata(path).unwrap();
        DuplicateFile {
            path: path.to_str().unwrap().into(),
            size: meta.len(),
            modified: modified_secs(&meta),
        }
    }

    /// `file` as a copy of a photo written beside it. This one goes to the real Trash.
    fn delete_one(file: DuplicateFile) -> DeleteResult {
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("kept.jpg");
        fs::write(&kept, b"kept").unwrap();
        let kept = searched(&kept);
        delete_files(vec![CopyToTrash { file, kept }]).remove(0)
    }

    /// Two groups in `dir`: `a` stays with copies `b` and `c`, `x` stays with its copy `y`.
    fn two_groups(dir: &Path) -> Vec<CopyToTrash> {
        for name in ["a", "b", "c", "x", "y"] {
            fs::write(dir.join(name), b"photo").unwrap();
        }
        [("b", "a"), ("c", "a"), ("y", "x")]
            .map(|(file, kept)| CopyToTrash {
                file: searched(&dir.join(file)),
                kept: searched(&dir.join(kept)),
            })
            .into()
    }

    /// The names that went to a Trash of the test's own, and the names refused as changed.
    fn moved_and_refused(
        copies: Vec<CopyToTrash>,
        on_move: impl Fn(&Path),
    ) -> (Vec<String>, Vec<String>) {
        let name = |p: &Path| p.file_name().unwrap().to_str().unwrap().to_string();
        let moved = std::cell::RefCell::new(Vec::new());
        let results = delete_files_with(copies, |path| {
            moved.borrow_mut().push(name(path));
            on_move(path);
            Ok(())
        });
        let refused = results.iter().filter(|r| !r.success);
        let refused = refused
            .map(|r| {
                assert!(r.changed);
                name(Path::new(&r.path))
            })
            .collect();
        (moved.into_inner(), refused)
    }

    #[test]
    fn copies_stay_when_the_photo_that_stays_is_gone_or_changed() {
        let nothing = |_: &Path| {};
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("a");
        let all = moved_and_refused(two_groups(dir.path()), nothing);
        assert_eq!(all, (vec!["b".into(), "c".into(), "y".into()], vec![]));

        let only_y = (vec!["y".into()], vec!["b".into(), "c".into()]);
        let copies = two_groups(dir.path());
        fs::remove_file(&kept).unwrap();
        assert_eq!(moved_and_refused(copies, nothing), only_y);

        let copies = two_groups(dir.path());
        fs::write(&kept, b"another photo").unwrap();
        assert_eq!(moved_and_refused(copies, nothing), only_y);

        // Gone while the copies are being moved: each one looks again.
        let copies = two_groups(dir.path());
        let gone = moved_and_refused(copies, |_| drop(fs::remove_file(&kept)));
        assert_eq!(gone, (vec!["b".into(), "y".into()], vec!["c".into()]));
    }

    #[test]
    fn a_copy_that_changed_or_is_gone_stays_alone() {
        let dir = tempfile::tempdir().unwrap();
        let copies = two_groups(dir.path());
        // Edited, with the size it had.
        let edited = fs::File::options()
            .write(true)
            .open(dir.path().join("b"))
            .unwrap();
        edited
            .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
            .unwrap();
        fs::remove_file(dir.path().join("y")).unwrap();
        assert_eq!(
            moved_and_refused(copies, |_| {}),
            (vec!["c".into()], vec!["b".into(), "y".into()])
        );
    }

    /// macOS shows every file of the tests twice: here, and under `/System/Volumes/Data`.
    #[test]
    #[cfg(target_os = "macos")]
    fn one_file_at_two_places_is_not_a_duplicate_and_never_moves() {
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().canonicalize().unwrap();
        let there = Path::new("/System/Volumes/Data").join(here.strip_prefix("/").unwrap());
        let search = || {
            let roots = [&here, &there].map(|p| p.to_str().unwrap().to_string());
            let found = find_duplicates(&roots, true, ScanMode::Exact).unwrap();
            let sizes: Vec<usize> = found.groups.iter().map(|g| g.files.len()).collect();
            (found.total_scanned, sizes)
        };
        let copy = |file: &Path, kept: &Path| {
            let (file, kept) = (searched(file), searched(kept));
            moved_and_refused(vec![CopyToTrash { file, kept }], |_| {})
        };
        let refused = (vec![], vec!["1.jpg".to_string()]);
        fs::write(here.join("1.jpg"), b"photo").unwrap();
        assert_ne!(
            there.join("1.jpg").canonicalize().unwrap(),
            here.join("1.jpg")
        );

        assert_eq!(search(), (1, vec![]));
        assert_eq!(copy(&there.join("1.jpg"), &here.join("1.jpg")), refused);

        // With a hard link there are two files, and each still shows at two places.
        fs::hard_link(here.join("1.jpg"), here.join("2.jpg")).unwrap();
        assert_eq!(search(), (2, vec![2]));
        assert_eq!(copy(&there.join("1.jpg"), &here.join("1.jpg")), refused);
        let link = copy(&here.join("2.jpg"), &here.join("1.jpg"));
        assert_eq!(link, (vec!["2.jpg".into()], vec![]));
    }

    #[test]
    #[cfg(unix)]
    fn a_file_is_the_same_by_any_path_and_a_hard_link_is_another() {
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("real"), dir.path().join("link"));
        fs::create_dir(&real).unwrap();
        // A second path to the same folder, as a bind mount gives.
        std::os::unix::fs::symlink(&real, &link).unwrap();
        fs::write(real.join("1.jpg"), b"photo").unwrap();
        let id = |path: PathBuf| file_identity(&path).unwrap();
        assert_eq!(id(real.join("1.jpg")), id(link.join("1.jpg")));

        // One number with another size or date, as two files of a network disk can have.
        let first = id(real.join("1.jpg"));
        fs::write(real.join("1.jpg"), b"another").unwrap();
        let file = fs::File::options().write(true).open(real.join("1.jpg"));
        let file = file.unwrap();
        file.set_modified(first.3).unwrap();
        let resized = id(real.join("1.jpg"));
        assert_eq!((first.1, first.3), (resized.1, resized.3));
        assert_ne!(first, resized);
        file.set_modified(first.3 + std::time::Duration::from_secs(1))
            .unwrap();
        assert_ne!(resized, id(real.join("1.jpg")));
        assert_eq!(id(real.join("1.jpg")), id(link.join("1.jpg")));

        fs::hard_link(real.join("1.jpg"), real.join("2.jpg")).unwrap();
        fs::hard_link(real.join("1.jpg"), dir.path().join("1.jpg")).unwrap();
        assert_eq!(id(real.join("1.jpg")), id(link.join("1.jpg")));
        assert_ne!(id(real.join("1.jpg")), id(real.join("2.jpg")));
        assert_ne!(id(real.join("1.jpg")), id(dir.path().join("1.jpg")));
    }

    #[test]
    fn what_is_in_the_trash_is_neither_searched_nor_the_photo_that_stays() {
        let dir = tempfile::tempdir().unwrap();
        let write = |folder: &str| {
            let path = dir.path().join(folder);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("1.jpg"), b"photo").unwrap();
            path
        };
        let photos = write("Photos");
        let thrown = [
            ".Trash",
            ".Trashes/501",
            ".Trash-1000/files",
            "$RECYCLE.BIN/S-1",
        ]
        .map(write);
        let search = |path: &Path| {
            let root = path.to_str().unwrap().to_string();
            find_duplicates(&[root], true, ScanMode::Exact)
        };
        let found = search(dir.path()).unwrap();
        assert_eq!((found.total_scanned, found.groups.len()), (1, 0));
        assert_eq!(found.errors, Vec::<String>::new());

        // A folder that somebody called like that is one more folder.
        write("Trash");
        assert_eq!(search(dir.path()).unwrap().groups.len(), 1);

        for folder in thrown {
            assert!(search(&folder).unwrap_err().to_string().contains("Trash"));
            let copy = CopyToTrash {
                file: searched(&photos.join("1.jpg")),
                kept: searched(&folder.join("1.jpg")),
            };
            let result = delete_files_with(vec![copy], |_| panic!("moved")).remove(0);
            assert!(result.error.unwrap().contains("Trash"));
        }
    }

    #[test]
    fn a_photo_that_fails_when_it_is_compared_counts_once_as_not_checked() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        let photo = |w, h| {
            RgbImage::from_fn(w, h, |x, y| {
                image::Rgb([(((x * 8 / w) ^ (y * 8 / h)) * 36) as u8; 3])
            })
        };
        photo(400, 300).save(path("big.png")).unwrap();
        photo(200, 150).save(path("small.png")).unwrap();
        fs::copy(path("small.png"), path("small copy.png")).unwrap();
        let search = |before_comparing: &(dyn Fn() + Sync)| {
            find_duplicates_with_progress_and_cancel(
                &[dir.path().to_str().unwrap().to_string()],
                true,
                ScanMode::Similar,
                |_, _, phase| {
                    if phase == "grouping" {
                        before_comparing();
                    }
                },
                &AtomicBool::new(false),
            )
            .unwrap()
        };
        let all = search(&|| {});
        assert_eq!((all.groups[0].files.len(), all.errors.len()), (3, 0));

        let found = search(&|| {
            for name in ["small.png", "small copy.png"] {
                fs::write(path(name), b"broken since it was first opened").unwrap();
            }
        });
        // The two are still the same bytes, as far as the search knows; the big one is alone.
        assert_eq!(found.groups[0].files.len(), 2);
        assert_eq!(found.errors.len(), 2, "{:?}", found.errors);
        assert!(found.errors.iter().all(|e| e.contains("small")));
    }

    // Only Linux takes these bytes as a name.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_name_that_is_not_text_counts_as_not_checked() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let name = std::ffi::OsStr::from_bytes(b"caf\xe9.jpg");
        fs::write(dir.path().join(name), b"photo").unwrap();
        let root = dir.path().to_str().unwrap().to_string();
        let found = find_duplicates(&[root], true, ScanMode::Exact).unwrap();
        assert_eq!((found.total_scanned, found.errors.len()), (0, 1));
    }

    #[test]
    #[cfg(unix)]
    fn a_link_to_the_photo_that_stays_is_no_copy() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let (kept, other) = (dir.path().join("kept"), dir.path().join("other"));
        for folder in [&kept, &other] {
            fs::create_dir(folder).unwrap();
            fs::write(folder.join("1.jpg"), b"photo").unwrap();
        }
        let copy = || CopyToTrash {
            file: searched(&other.join("1.jpg")),
            kept: searched(&kept.join("1.jpg")),
        };
        let refused = (vec![], vec!["1.jpg".to_string()]);

        fs::remove_file(other.join("1.jpg")).unwrap();
        symlink(kept.join("1.jpg"), other.join("1.jpg")).unwrap();
        assert_eq!(moved_and_refused(vec![copy()], |_| {}), refused);

        // The whole folder is a link now: both paths are the photo that stays.
        fs::remove_file(other.join("1.jpg")).unwrap();
        fs::remove_dir(&other).unwrap();
        symlink(&kept, &other).unwrap();
        assert_eq!(moved_and_refused(vec![copy()], |_| {}), refused);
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

        let result = delete_one(searched(&file));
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

        let result = delete_one(searched(&file));
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!result.success);
        assert!(!result.changed);
        assert!(file.exists());
    }

    #[test]
    fn delete_one_rejects_directories() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let result = delete_one(searched(temp_dir.path()));
        assert!(!result.success);
        assert!(temp_dir.path().exists());
    }

    #[test]
    fn delete_one_refuses_files_inside_a_photo_library() {
        let dir = tempfile::tempdir().unwrap();
        let originals = dir.path().join("Photos Library.photoslibrary/originals");
        fs::create_dir_all(&originals).unwrap();
        let photo = originals.join("IMG_1.jpg");
        fs::write(&photo, b"original").unwrap();

        let result = delete_one(searched(&photo));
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
        let mut group: Vec<usize> = (0..files.len()).collect();
        let looks = files
            .iter()
            .filter_map(|f| Some((f.sha256, Look::open(&f.path, false)?)))
            .collect();
        keeper_first(&mut group, files, &looks);
        group.into_iter().map(|i| files[i].path.clone()).collect()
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

    /// A photo-like picture: soft shapes over fine texture.
    fn scene(w: u32, h: u32) -> image::RgbImage {
        image::RgbImage::from_fn(w, h, |x, y| {
            let (x, y) = (x as f32 / w as f32, y as f32 / h as f32);
            let wave = |fx: f32, fy: f32, p: f32| ((x * fx + y * fy) * 6.3 + p).sin();
            let shape = wave(1.3, 0.4, 0.2) + wave(-0.7, 2.1, 1.1) + wave(3.7, 2.9, 0.5) * 0.6;
            let texture = wave(17.0, 5.0, 0.0) * wave(-4.0, 23.0, 0.7);
            [70.0, 45.0, 25.0]
                .map(|gain| (115.0 + gain * 0.55 * shape + 14.0 * texture) as u8)
                .into()
        })
    }

    fn save_jpeg(img: &image::RgbImage, path: &std::path::Path, quality: u8) {
        let file = std::io::BufWriter::new(fs::File::create(path).unwrap());
        image::codecs::jpeg::JpegEncoder::new_with_quality(file, quality)
            .encode_image(img)
            .unwrap();
    }

    /// `img` without `share` of its width and height, taken evenly from every edge.
    fn cropped(img: &image::RgbImage, share: f32) -> image::RgbImage {
        let (w, h) = (img.width() as f32, img.height() as f32);
        let (x, y) = ((w * share / 2.0) as u32, (h * share / 2.0) as u32);
        imageops::crop_imm(img, x, y, img.width() - 2 * x, img.height() - 2 * y).to_image()
    }

    /// File names of each group, kept file first.
    fn similar_groups(paths: &[std::path::PathBuf]) -> Vec<Vec<String>> {
        let paths: Vec<String> = paths.iter().map(|p| p.to_str().unwrap().into()).collect();
        let result = find_duplicates(&paths, true, ScanMode::Similar).unwrap();
        assert_eq!(result.errors, Vec::<String>::new());
        let name = |f: &DuplicateFile| Path::new(&f.path).file_name().unwrap().to_owned();
        let groups = result.groups.iter().map(|g| &g.files);
        groups
            .map(|files| {
                files
                    .iter()
                    .map(|f| name(f).into_string().unwrap())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn similar_mode_groups_every_ordinary_copy_of_a_photo() {
        let dir = tempfile::tempdir().unwrap();
        let photo = scene(1200, 900);
        let save = |name: &str, img: &image::RgbImage, quality| {
            save_jpeg(img, &dir.path().join(name), quality)
        };
        save("original.jpg", &photo, 95);
        save("recompressed.jpg", &photo, 40);
        save(
            "resized.jpg",
            &imageops::resize(&photo, 640, 480, Triangle),
            75,
        );
        save("cropped.jpg", &cropped(&photo, 0.03), 85);
        let mut brighter = photo.clone();
        brighter
            .iter_mut()
            .for_each(|v| *v = (f32::from(*v) * 1.1).min(255.0) as u8);
        save("brighter.jpg", &brighter, 85);

        let groups = similar_groups(&[dir.path().into()]);
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!(groups[0].len(), 5, "{groups:?}");
        assert_eq!(groups[0][0], "original.jpg");
    }

    #[test]
    #[cfg(target_os = "macos")] // the only system whose CI machines can always read HEIC
    fn similar_mode_groups_a_heic_with_its_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let heic = dir.path().join("photo.heic");
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/photo_gps.heic");
        fs::copy(fixture, &heic).unwrap();
        let img = crate::image::io::open_image(heic.to_str().unwrap()).unwrap();
        save_jpeg(&img.into_rgb8(), &dir.path().join("photo.jpg"), 80);
        assert_eq!(similar_groups(&[dir.path().into()])[0].len(), 2);
    }

    /// Real digits, 5x7 dots each, from the top left, lowest bit first.
    const DIGITS: [u64; 10] = {
        const fn dots(rows: [u8; 7]) -> u64 {
            let (mut dots, mut dot) = (0, 0);
            while dot < 35 {
                let set = rows[dot / 5] >> (4 - dot % 5) & 1;
                dots |= (set as u64) << dot;
                dot += 1;
            }
            dots
        }
        [
            dots([
                0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
            ]),
            dots([
                0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
            ]),
            dots([
                0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
            ]),
            dots([
                0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110,
            ]),
            dots([
                0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
            ]),
            dots([
                0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
            ]),
            dots([
                0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
            ]),
            dots([
                0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
            ]),
            dots([
                0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
            ]),
            dots([
                0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
            ]),
        ]
    };

    /// Writes digits, and made-up letters of the same size, with `size` pixels per dot.
    fn write(page: &mut image::RgbImage, x: u32, y: u32, size: u32, text: &str) {
        for (at, c) in text.chars().enumerate().filter(|(_, c)| *c != ' ') {
            let dots = match c.to_digit(10) {
                Some(digit) => DIGITS[digit as usize],
                None => u64::from(c).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 20,
            };
            for dot in (0..35).filter(|dot| dots >> dot & 1 == 1) {
                let left = x + (at as u32 * 6 + dot % 5) * size;
                let top = y + dot / 5 * size;
                let ink = image::Rgb([20; 3]);
                imageops::replace(
                    page,
                    &image::RgbImage::from_pixel(size, size, ink),
                    left.into(),
                    top.into(),
                );
            }
        }
    }

    fn invoice(number: &str, client: &str, total: &str) -> image::RgbImage {
        let mut page = image::RgbImage::from_pixel(620, 877, image::Rgb([255; 3]));
        write(&mut page, 45, 45, 4, "Northwind Supplies");
        write(&mut page, 440, 110, 2, number);
        write(&mut page, 45, 170, 2, client);
        let band = image::RgbImage::from_pixel(530, 24, image::Rgb([20, 87, 168]));
        imageops::replace(&mut page, &band, 45, 240);
        for (row, item) in ["Printer paper", "Toner cartridge", "Desk lamp"]
            .iter()
            .enumerate()
        {
            write(&mut page, 45, 280 + 30 * row as u32, 2, item);
        }
        write(&mut page, 380, 390, 2, total);
        write(&mut page, 45, 820, 1, "Payment within 30 days, thank you");
        page
    }

    #[test]
    fn similar_mode_keeps_different_invoices_of_one_company_apart() {
        let dir = tempfile::tempdir().unwrap();
        let first = invoice("2026 0117", "Mary Collins", "Total 213 90");
        let other = invoice("2026 0245", "Oakfield School", "Total 647 20");
        first.save(dir.path().join("0117.png")).unwrap();
        other.save(dir.path().join("0245.png")).unwrap();
        // Their hashes are as close as two copies of one photo.
        let hash = |name| {
            decode_and_hash(dir.path().join(name).to_str().unwrap())
                .unwrap()
                .hash
        };
        assert!(hash("0117.png").dist(&hash("0245.png")) <= PERCEPTUAL_THRESHOLD_SIMILAR);
        assert!(similar_groups(&[dir.path().into()]).is_empty());

        // The copy WhatsApp makes of one of them still joins it, and only it.
        let sent = imageops::resize(&first, 566, 800, Triangle);
        save_jpeg(&sent, &dir.path().join("0117 sent.jpg"), 60);
        assert_eq!(
            similar_groups(&[dir.path().into()]),
            [["0117.png", "0117 sent.jpg"]]
        );
    }

    /// An A4 page at 150 dpi with a number in 10 pt.
    fn page_with(number: &str) -> image::RgbImage {
        let mut page = image::RgbImage::from_pixel(1240, 1754, image::Rgb([255; 3]));
        write(&mut page, 90, 90, 7, "Northwind Supplies");
        write(&mut page, 860, 200, 2, number);
        for row in 0..12 {
            write(
                &mut page,
                90,
                500 + 40 * row,
                2,
                "Printer paper and one desk lamp",
            );
        }
        page
    }

    #[test]
    fn similar_mode_keeps_pages_that_differ_in_one_similar_digit_apart() {
        let dir = tempfile::tempdir().unwrap();
        let page = page_with("2026 005");
        page.save(dir.path().join("005.png")).unwrap();
        page_with("2026 006")
            .save(dir.path().join("006.png"))
            .unwrap();
        save_jpeg(&page, &dir.path().join("005 sent.jpg"), 60);
        let mut groups = similar_groups(&[dir.path().into()]);
        groups.iter_mut().for_each(|group| group.sort());
        assert_eq!(groups, [["005 sent.jpg", "005.png"]]);
    }

    #[test]
    fn one_similar_digit_tells_two_pages_apart() {
        let dir = tempfile::tempdir().unwrap();
        let look = |number: &str| {
            let path = dir.path().join(format!("{number}.png"));
            page_with(number).save(&path).unwrap();
            Look::open(path.to_str().unwrap(), true).unwrap()
        };
        let eight = look("2026 008");
        for number in ["2026 006", "2026 003", "2026 000"] {
            let other = look(number);
            let same = same_picture(&other, &eight).is_some_and(|overlay| {
                let (a, b) = (other.page.as_ref().unwrap(), eight.page.as_ref().unwrap());
                assert!(same_print(a, a, overlay));
                same_print(a, b, overlay)
            });
            assert!(!same, "{number}");
        }
    }

    /// With more than `PAGES_KEPT` photos the pages are opened again instead of kept.
    #[test]
    fn a_large_cluster_still_compares_the_print() {
        let dir = tempfile::tempdir().unwrap();
        let page = page_with("2026 005");
        save_jpeg(&page, &dir.path().join("005 sent.jpg"), 60);
        page.save(dir.path().join("005.png")).unwrap();
        page_with("2026 006")
            .save(dir.path().join("006.png"))
            .unwrap();
        for word in [
            "Harbour", "Orchard", "Bristol", "Station", "Exeter", "Collins",
        ] {
            page_with(word)
                .save(dir.path().join(format!("{word}.png")))
                .unwrap();
        }
        let mut groups = similar_groups(&[dir.path().into()]);
        groups.iter_mut().for_each(|group| group.sort());
        assert_eq!(groups, [["005 sent.jpg", "005.png"]]);
    }

    #[test]
    fn a_scan_ends_when_only_one_photo_fits_in_the_decode_budget() {
        use crate::image::budget;
        use std::sync::mpsc;
        let dir = tempfile::tempdir().unwrap();
        // Hashes alike and more than `PAGES_KEPT`: the two that match are opened again.
        let plain = |shade: u8| image::RgbImage::from_pixel(200, 160, image::Rgb([shade; 3]));
        for shade in (0..10).map(|step| step * 25) {
            let path = dir.path().join(format!("{shade}.png"));
            plain(shade).save(path).unwrap();
        }
        save_jpeg(&plain(100), &dir.path().join("100.jpg"), 90);

        // Another job holds the rest of the budget, as other clusters of large photos would.
        let ((full, is_full), (release, released)) = (mpsc::channel(), mpsc::channel::<()>());
        let room = 200 * 160 * 3 / 2;
        let holder = std::thread::spawn(move || {
            budget::with_decode_budget(|| {
                budget::reserve(2 * crate::image::io::MAX_DECODE_PIXELS - room);
                full.send(()).unwrap();
                released.recv().ok();
            })
        });
        is_full.recv().unwrap();
        let (done, result) = mpsc::channel();
        let root = dir.path().to_path_buf();
        let scan = std::thread::spawn(move || done.send(similar_groups(&[root])));
        let groups = result.recv_timeout(std::time::Duration::from_secs(120));
        // Before any assert, so a scan that hangs is let go and the test run can end.
        drop(release);
        holder.join().unwrap();
        scan.join().unwrap().ok();
        let groups = groups.expect("the scan never ended");
        assert_eq!(groups.len(), 1, "{groups:?}");
        assert_eq!(groups[0].len(), 2, "{groups:?}");
    }

    #[test]
    fn similar_mode_sees_text_on_a_transparent_background() {
        let dir = tempfile::tempdir().unwrap();
        for (number, client) in [
            ("2026 0117", "Mary Collins"),
            ("2026 0245", "Oakfield School"),
        ] {
            let page = invoice(number, client, "Total 213 90");
            // Black everywhere: only the transparency holds the text.
            image::RgbaImage::from_fn(page.width(), page.height(), |x, y| {
                image::Rgba([0, 0, 0, 255 - page.get_pixel(x, y)[0]])
            })
            .save(dir.path().join(format!("{number}.png")))
            .unwrap();
        }
        assert_eq!(
            similar_groups(&[dir.path().into()]),
            Vec::<Vec<String>>::new()
        );
    }

    #[test]
    fn same_picture_needs_one_photo_to_lie_inside_the_other() {
        let dir = tempfile::tempdir().unwrap();
        let photo = scene(1200, 900);
        let look = |name: &str, img: &image::RgbImage| {
            let path = dir.path().join(name);
            img.save(&path).unwrap();
            Look::open(path.to_str().unwrap(), false).unwrap()
        };
        let window = |x: u32, y: u32| imageops::crop_imm(&photo, x, y, 1100, 825).to_image();
        let first = look("first.png", &window(0, 0));
        assert!(same_picture(&look("whole.png", &photo), &first).is_some());
        // Each has a strip the other lacks, like a page and the same page scrolled.
        assert!(same_picture(&look("scrolled.png", &window(60, 0)), &first).is_none());
        // Too much is missing to call it a slight crop.
        let half = look("half.png", &cropped(&photo, 0.25));
        assert!(same_picture(&look("whole.png", &photo), &half).is_none());
    }

    #[test]
    fn similar_mode_keeps_plain_pictures_of_different_colours_apart() {
        let dir = tempfile::tempdir().unwrap();
        for (name, colour) in [
            ("white", [255, 255, 255]),
            ("cream", [255, 246, 220]),
            ("pale blue", [205, 225, 245]),
            ("pale gray", [208, 208, 208]),
            ("near black", [48, 48, 48]),
            ("red", [208, 32, 32]),
            ("blue", [32, 48, 208]),
            ("black", [0, 0, 0]),
        ] {
            let img = image::RgbImage::from_pixel(200, 160, image::Rgb(colour));
            img.save(dir.path().join(format!("{name}.png"))).unwrap();
        }
        assert_eq!(
            similar_groups(&[dir.path().into()]),
            Vec::<Vec<String>>::new()
        );

        // A look-alike of two of them. Every hash is the same here, but the groups, which the
        // UI tells apart by `hash`, are not.
        for name in ["red", "blue"] {
            let img = image::open(dir.path().join(format!("{name}.png"))).unwrap();
            save_jpeg(
                &img.into_rgb8(),
                &dir.path().join(format!("{name}.jpg")),
                90,
            );
        }
        let root = [dir.path().to_str().unwrap().to_string()];
        let result = find_duplicates(&root, true, ScanMode::Similar).unwrap();
        assert_eq!(result.groups.len(), 2);
        assert_ne!(result.groups[0].hash, result.groups[1].hash);
    }

    #[test]
    fn every_copy_matches_the_kept_photo_whatever_the_reading_order() {
        let dir = tempfile::tempdir().unwrap();
        let photo = scene(1200, 900);
        let paths = [("wide", 0.0), ("middle", 0.04), ("tight", 0.1)].map(|(name, share)| {
            let path = dir.path().join(format!("{name}.png"));
            cropped(&photo, share).save(&path).unwrap();
            path
        });
        let hash = paths
            .each_ref()
            .map(|p| decode_and_hash(p.to_str().unwrap()).unwrap().hash);
        // The middle one is near both, but they are too far from each other.
        let limit = PERCEPTUAL_THRESHOLD_SIMILAR;
        let distances = [(0, 1), (1, 2), (0, 2)].map(|(a, b)| hash[a].dist(&hash[b]));
        assert!(
            distances[0] <= limit && distances[1] <= limit && distances[2] > limit,
            "{distances:?}"
        );

        for order in [[0, 1, 2], [1, 0, 2], [1, 2, 0], [2, 1, 0]] {
            let read = order.map(|i: usize| paths[i].clone());
            assert_eq!(
                similar_groups(&read),
                [["wide.png", "middle.png"]],
                "{order:?}"
            );
        }
    }
}
