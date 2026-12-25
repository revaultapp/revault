use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub(crate) fn validate_input_path(input: &str, allow_dirs: bool) -> Result<PathBuf, String> {
    let canonical = Path::new(input)
        .canonicalize()
        .map_err(|e| format!("invalid path '{}': {}", input, e))?;
    if allow_dirs {
        if !canonical.exists() {
            return Err(format!("path does not exist: {}", canonical.display()));
        }
    } else if !canonical.is_file() {
        return Err(format!("not a regular file: {}", canonical.display()));
    }
    Ok(canonical)
}

pub(crate) fn validate_output_suffix(suffix: &str) -> Result<(), String> {
    if suffix.is_empty() {
        return Err("output suffix cannot be empty".to_string());
    }
    if suffix
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        Ok(())
    } else {
        Err("output suffix may only contain letters, numbers, '_' or '-'".to_string())
    }
}

const TEMP_MARKER: &str = ".revault-tmp-";
/// Every running job writes to its temporary file far more often than this.
const ABANDONED_AFTER: Duration = Duration::from_secs(60 * 60);

static SESSION: OnceLock<Session> = OnceLock::new();

/// Call once at startup, with the app's own local data folder: from then on this process's
/// temporary files can be told from a person's files, and from those of a process that died.
/// `sweeps`: whether this process also deletes what a dead one left, in each folder it writes
/// to. The MCP server does not: it promises to delete nothing. If the folder cannot be used,
/// nothing is ever deleted.
pub fn join_session(data_dir: &Path, sweeps: bool) {
    if let Some(session) = Session::open(data_dir, sweeps) {
        let _ = SESSION.set(session);
    }
}

/// `running.lock` holds only a mark: a random number for this installation and a generation.
/// Every process keeps the file locked (shared) while it lives, and the system lets go when it
/// dies, however it dies. Only a process that finds nobody else starts a new generation, so a
/// file with our number and another generation belongs to a dead process.
struct Session {
    install: u32,
    generation: u32,
    sweeps: bool,
    swept: Mutex<HashMap<PathBuf, Instant>>,
    _lock: File,
}

const MARK_LEN: usize = "00000000-00000000".len();

fn format_mark(install: u32, generation: u32) -> String {
    format!("{install:08x}-{generation:08x}")
}

fn parse_mark(mark: &str) -> Option<(u32, u32)> {
    let (install, generation) = mark.split_once('-')?;
    let parsed = (
        u32::from_str_radix(install, 16).ok()?,
        u32::from_str_radix(generation, 16).ok()?,
    );
    (format_mark(parsed.0, parsed.1) == mark).then_some(parsed)
}

fn read_mark(lock: &mut File) -> Option<(u32, u32)> {
    let mut mark = String::new();
    lock.rewind().ok()?;
    // One byte more than a mark, so that a longer file is not taken for one.
    lock.take(MARK_LEN as u64 + 1)
        .read_to_string(&mut mark)
        .ok()?;
    parse_mark(&mark)
}

impl Session {
    fn open(data_dir: &Path, sweeps: bool) -> Option<Self> {
        std::fs::create_dir_all(data_dir).ok()?;
        let mut lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(data_dir.join("running.lock"))
            .ok()?;
        if lock.try_lock().is_ok() {
            // A damaged file gets a new number: what the old one left stays where it is.
            let (install, generation) = read_mark(&mut lock)
                .and_then(|(install, generation)| Some((install, generation.checked_add(1)?)))
                .or_else(|| Some((getrandom::u32().ok()?, 0)))?;
            // Over the old mark, not truncated first: a full disk must not lose the number.
            lock.rewind().ok()?;
            lock.write_all(format_mark(install, generation).as_bytes())
                .ok()?;
            lock.set_len(MARK_LEN as u64).ok()?;
            lock.unlock().ok()?;
        }
        lock.try_lock_shared().ok()?;
        // Read under the lock that keeps it still: another process may have won the gap.
        let (install, generation) = read_mark(&mut lock)?;
        Some(Self {
            install,
            generation,
            sweeps,
            swept: Mutex::default(),
            _lock: lock,
        })
    }

    fn mark(&self) -> String {
        format_mark(self.install, self.generation)
    }

    /// Whether `name` is exactly what `temporary_output_path` builds, by a process of this
    /// installation that is dead.
    fn is_from_dead_process(&self, name: &str) -> bool {
        let parse = || {
            let (_, rest) = name.strip_prefix('.')?.rsplit_once(TEMP_MARKER)?;
            let (mark, rest) = rest.split_at_checked(MARK_LEN)?;
            let (install, generation) = parse_mark(mark)?;
            let (numbers, ext) = rest.strip_prefix('-')?.split_once('.')?;
            let numbers: Vec<_> = numbers.split('-').collect();
            let is_number = |n: &&str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
            Some(
                install == self.install
                    && generation != self.generation
                    && numbers.len() == 3
                    && numbers.iter().all(is_number)
                    && !ext.is_empty()
                    && !ext.contains('.'),
            )
        };
        parse().unwrap_or(false)
    }

    /// Deletes what dead processes left in `dir`, a folder a job is about to write to. Looks
    /// once an hour at most, not once per file of a batch. Anything that fails is skipped.
    fn sweep(&self, dir: &Path) {
        if !self.sweeps {
            return;
        }
        {
            let mut swept = self.swept.lock().unwrap_or_else(|e| e.into_inner());
            if swept
                .get(dir)
                .is_some_and(|t| t.elapsed() < ABANDONED_AFTER)
            {
                return;
            }
            swept.insert(dir.to_path_buf(), Instant::now());
        }
        let through_link = !dir.is_absolute()
            || dir
                .ancestors()
                .any(|d| d.symlink_metadata().map_or(true, |m| m.is_symlink()));
        // The real path: a Windows short name (`PHOTOS~1.PHO`) hides a library's extension.
        let Ok(real) = dir.canonicalize() else { return };
        if through_link || reject_library_bundle(&real).is_err() {
            return;
        }
        for entry in std::fs::read_dir(&real).into_iter().flatten().flatten() {
            let name = entry.file_name();
            if !name.to_str().is_some_and(|n| self.is_from_dead_process(n)) {
                continue;
            }
            // Not `entry.metadata()`: on Windows that date is stale while a file is open.
            let abandoned = entry.path().symlink_metadata().is_ok_and(|m| {
                // Two machines with a copy of one data folder share the number, and ffmpeg can
                // outlive the app: neither leaves its file untouched for this long.
                m.is_file()
                    && m.modified()
                        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > ABANDONED_AFTER))
            });
            if abandoned {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Builds a hidden sibling path (`.{stem}.revault-tmp-{mark}-{pid}-{nonce}-{n}.{ext}`, the
/// mark only after `join_session`) next to `final_path`, used so encoders write to a temp
/// file that gets atomically hard-linked into place on success (see `install_temp_output`),
/// and first sweeps that folder (see `Session::sweep`). `label` is
/// used only in the "no parent directory" error message (e.g. "GIF output" /
/// "Output"); `default_stem`/`default_ext` are used when `final_path` itself
/// lacks a stem/extension.
pub(crate) fn temporary_output_path(
    final_path: &Path,
    label: &str,
    default_stem: &str,
    default_ext: &str,
) -> Result<PathBuf, String> {
    let parent = final_path
        .parent()
        .ok_or_else(|| format!("{} path has no parent directory", label))?;
    let stem = final_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(default_stem);
    // Names stop at 255 bytes: a long one plus the marker would not fit.
    let stem: String = stem.chars().take(40).collect();
    let ext = final_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or(default_ext);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    // Batches ask from many threads within one clock tick.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let mark = SESSION.get().map_or(String::new(), |session| {
        session.sweep(parent);
        format!("{}-", session.mark())
    });
    Ok(parent.join(format!(
        ".{stem}{TEMP_MARKER}{mark}{}-{nonce}-{n}.{ext}",
        std::process::id()
    )))
}

/// Hard-links `temp_path` onto `final_path` (atomic, no partial-write window)
/// and removes the temp file. Refuses to clobber an existing final file.
/// `label` names the thing being moved in error messages (e.g. "GIF" / "output").
pub(crate) fn install_temp_output(
    temp_path: &Path,
    final_path: &Path,
    label: &str,
) -> Result<(), String> {
    let installed = std::fs::hard_link(temp_path, final_path).or_else(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            return Err(e);
        }
        claim_and_rename(temp_path, final_path)
    });
    match installed {
        // After the rename fallback the temp is already gone.
        Ok(()) => match std::fs::remove_file(temp_path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("Failed to clean temporary {}: {}", label, e))
            }
            _ => Ok(()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(temp_path);
            Err(format!(
                "Output already exists, refusing to overwrite: {}",
                final_path.display()
            ))
        }
        Err(e) => {
            let _ = std::fs::remove_file(temp_path);
            Err(format!("Failed to move {} into place: {}", label, e))
        }
    }
}

/// Fallback for filesystems without hard links (exFAT, FAT32, some SMB
/// shares): `create_new` claims the name atomically (still no clobber), then
/// the temp is renamed over our own empty placeholder.
fn claim_and_rename(temp_path: &Path, final_path: &Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(final_path)?;
    std::fs::rename(temp_path, final_path).inspect_err(|_| {
        let _ = std::fs::remove_file(final_path);
    })
}

/// Canonicalizes `dir` and verifies it exists and is a directory. Shared by
/// every feature that accepts an optional output folder from the frontend
/// (compression, resize, privacy, video, PDF tools) so they all fail the
/// same way on a missing path or a path that isn't a directory.
pub(crate) fn validate_output_dir(dir: &str) -> Result<PathBuf, String> {
    let canon =
        std::fs::canonicalize(dir).map_err(|e| format!("Invalid output dir '{}': {}", dir, e))?;
    if !canon.is_dir() {
        return Err(format!("Output path is not a directory: {}", dir));
    }
    Ok(canon)
}

/// The "optional output folder" composition used by every output-producing
/// feature: `Some(dir)` is validated via [`validate_output_dir`]; `None`
/// falls back to the given directory (conventionally the input's parent).
/// Promoted here after the same match was re-derived inline at 6+ call sites.
pub(crate) fn resolve_output_dir(
    output_dir: Option<&str>,
    fallback: &Path,
) -> Result<PathBuf, String> {
    match output_dir {
        Some(d) => validate_output_dir(d),
        None => Ok(fallback.to_path_buf()),
    }
}

/// One spelling for all the names a disk may take for the same file: macOS and Windows ignore
/// case, and macOS also how an accent is stored ("\u{e9}", or "e" plus the accent).
fn same_name_key(path: &Path) -> PathBuf {
    let name = path.to_string_lossy();
    // CFURL hands a path back with the accents apart, as Apple's file systems compare it.
    #[cfg(target_os = "macos")]
    let name = {
        use core_foundation::{string::CFString, url::kCFURLPOSIXPathStyle, url::CFURL};
        CFURL::from_file_system_path(CFString::new(&name), kCFURLPOSIXPathStyle, false)
            .to_path()
            .map_or(name.to_string(), |p| p.to_string_lossy().into_owned())
    };
    // Both ways: the capital of "\u{df}" is "SS", but "\u{1e9e}" is a capital already.
    name.to_lowercase().to_uppercase().into()
}

/// Returns `base` if it's free, otherwise the first `{stem}_{n}.{ext}`
/// sibling that doesn't already exist on disk or in `reserved`. `reserved`
/// lets a batch resolve every output path up front without two inputs
/// landing on the same not-yet-written candidate; it holds `same_name_key`s,
/// so `Beach.webp` and `beach.webp` never share one file. Any directory entry counts as
/// taken, a dangling symlink too: writers that `fs::write`/`fs::copy` to the
/// returned path would follow it outside the chosen folder.
pub fn first_available_path(base: &Path, reserved: &mut HashSet<PathBuf>) -> PathBuf {
    let mut free = |p: &Path| p.symlink_metadata().is_err() && reserved.insert(same_name_key(p));
    if free(base) {
        return base.to_path_buf();
    }
    let parent = base.parent().unwrap_or_else(|| Path::new("."));
    let stem = base.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = base.extension().and_then(|e| e.to_str());
    let mut n = 2;
    loop {
        let candidate = match ext {
            Some(ext) => parent.join(format!("{stem}_{n}.{ext}")),
            None => parent.join(format!("{stem}_{n}")),
        };
        if free(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// `{stem}{suffix}.{ext}` in the validated `output_dir`, or next to `input`
/// when `None`; never an existing entry nor one already in `reserved`. Every
/// output-producing feature names its files here. An input without a file
/// name is an error, never a made-up name in the working directory.
pub(crate) fn output_path(
    input: &Path,
    output_dir: Option<&str>,
    suffix: &str,
    ext: &str,
    reserved: &mut HashSet<PathBuf>,
) -> Result<PathBuf, String> {
    let (Some(stem), Some(parent)) = (input.file_stem().and_then(|s| s.to_str()), input.parent())
    else {
        return Err(format!("invalid file name: {}", input.display()));
    };
    let dir = resolve_output_dir(output_dir, parent)?;
    Ok(first_available_path(
        &dir.join(format!("{stem}{suffix}.{ext}")),
        reserved,
    ))
}

/// Writes `bytes` to a `path` that must not exist yet: `create_new` closes the
/// gap between picking a free name and writing it, so a file that appeared in
/// between is never clobbered. A failed write removes the partial file.
pub(crate) fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(path);
    })
}

/// Folder extensions of media libraries another app manages (Photos, iPhoto,
/// Aperture, Lightroom, Capture One, Final Cut, iMovie). Their files belong
/// to that app's database: trashing or rewriting one breaks the library.
const LIBRARY_BUNDLE_EXTENSIONS: &[&str] = &[
    "photoslibrary",
    "photolibrary",
    "migratedphotolibrary",
    "aplibrary",
    "lrlibrary",
    "lrdata",
    "cocatalog",
    "fcpbundle",
    "imovielibrary",
];

/// Whether `path` itself is a managed library folder; walkers never descend into one.
pub(crate) fn is_library_bundle(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| LIBRARY_BUNDLE_EXTENSIONS.contains(&e.to_lowercase().as_str()))
}

/// Refuses `path` when it is, or sits inside, a managed library. Expects a canonical path.
pub(crate) fn reject_library_bundle(path: &Path) -> Result<(), String> {
    match path.ancestors().find(|p| is_library_bundle(p)) {
        Some(lib) => Err(format!(
            "{} is a library managed by another app (Photos, Lightroom, ...): ReVault does not scan or delete files inside it",
            lib.display()
        )),
        None => Ok(()),
    }
}

/// Canonicalizes a folder the user allows a caller to use (`revault mcp --allow <dir>`).
pub fn allowed_root(dir: &str) -> Result<PathBuf, String> {
    let canonical = confine_absolute(dir)?;
    if !canonical.is_dir() {
        return Err(format!("not a folder: {}", canonical.display()));
    }
    reject_library_bundle(&canonical)?;
    Ok(canonical)
}

/// Canonicalizes `path` (resolving `..` and symlinks) and accepts it only inside
/// one of `roots` (from [`allowed_root`]) and outside managed libraries. The trust
/// boundary for callers that are not the user's own file picker (the MCP server).
pub fn confine(path: &str, roots: &[PathBuf]) -> Result<PathBuf, String> {
    let canonical = confine_absolute(path)?;
    if !roots.iter().any(|root| canonical.starts_with(root)) {
        let allowed: Vec<_> = roots.iter().map(|r| r.display().to_string()).collect();
        return Err(format!(
            "{} is outside the allowed folders ({})",
            canonical.display(),
            allowed.join(", ")
        ));
    }
    reject_library_bundle(&canonical)?;
    Ok(canonical)
}

// A relative path would resolve against whatever directory the host started us in.
fn confine_absolute(path: &str) -> Result<PathBuf, String> {
    if !Path::new(path).is_absolute() {
        return Err(format!("path must be absolute: {path}"));
    }
    validate_input_path(path, true)
}

pub fn validated_file_size(path: &str) -> Result<u64, String> {
    validate_input_path(path, false).and_then(|canonical| {
        std::fs::metadata(&canonical)
            .map(|m| m.len())
            .map_err(|e| format!("{}: {}", canonical.display(), e))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn library_bundles_are_recognized_case_insensitively() {
        assert!(is_library_bundle(Path::new(
            "/Users/a/Pictures/Photos Library.photoslibrary"
        )));
        assert!(is_library_bundle(Path::new("/x/Cat Previews.LRDATA")));
        assert!(!is_library_bundle(Path::new("/Users/a/Pictures")));
        assert!(!is_library_bundle(Path::new("/x/photo.jpg")));

        let inside = Path::new("/p/Photos Library.photoslibrary/originals/A/IMG_1.heic");
        let err = reject_library_bundle(inside).unwrap_err();
        assert!(err.contains("Photos Library.photoslibrary"), "{err}");
        assert!(reject_library_bundle(Path::new("/p/Holiday/IMG_1.heic")).is_ok());
    }

    #[test]
    fn validate_input_path_happy() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.txt");
        let mut f = fs::File::create(&p).unwrap();
        f.write_all(b"hi").unwrap();
        let result = validate_input_path(p.to_str().unwrap(), false).unwrap();
        assert!(result.is_absolute());
        assert!(result.is_file());
    }

    #[test]
    fn validate_input_path_missing() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("does_not_exist.jpg");
        let err = validate_input_path(p.to_str().unwrap(), false).unwrap_err();
        assert!(err.contains("invalid path"));
    }

    #[test]
    fn validate_input_path_rejects_directory() {
        let dir = tempfile::tempdir().unwrap();
        let err = validate_input_path(dir.path().to_str().unwrap(), false).unwrap_err();
        assert!(err.contains("not a regular file"));
    }

    #[test]
    fn validate_input_path_allows_directory_when_flag_set() {
        let dir = tempfile::tempdir().unwrap();
        let result = validate_input_path(dir.path().to_str().unwrap(), true).unwrap();
        assert!(result.is_dir());
    }

    #[test]
    fn validate_output_suffix_accepts_safe_suffix() {
        assert!(validate_output_suffix("_instagram-portrait").is_ok());
    }

    #[test]
    fn validate_output_suffix_rejects_empty_or_path_like_suffix() {
        assert!(validate_output_suffix("").is_err());
        assert!(validate_output_suffix("/../../original").is_err());
        assert!(validate_output_suffix("\\evil").is_err());
    }

    #[test]
    fn temporary_output_path_uses_final_path_stem_and_extension() {
        let dir = tempfile::tempdir().unwrap();
        let final_path = dir.path().join("clip.gif");
        let temp = temporary_output_path(&final_path, "GIF output", "gif", "gif").unwrap();
        assert_eq!(temp.parent().unwrap(), dir.path());
        let name = temp.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(".clip.revault-tmp-"), "got: {}", name);
        assert!(name.ends_with(".gif"), "got: {}", name);
    }

    #[test]
    fn temporary_output_path_falls_back_to_default_ext_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let final_path = dir.path().join("clip"); // no extension
        let temp = temporary_output_path(&final_path, "Output", "video", "mp4").unwrap();
        let name = temp.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with(".clip.revault-tmp-"), "got: {}", name);
        assert!(name.ends_with(".mp4"), "got: {}", name);
    }

    #[test]
    fn temporary_output_path_errors_with_label_when_no_parent_directory() {
        let err = temporary_output_path(Path::new("/"), "GIF output", "gif", "gif").unwrap_err();
        assert_eq!(err, "GIF output path has no parent directory");
    }

    #[test]
    fn install_temp_output_moves_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join(".clip.revault-tmp.gif");
        let final_path = dir.path().join("clip.gif");
        std::fs::write(&temp, b"new").unwrap();

        install_temp_output(&temp, &final_path, "GIF").unwrap();

        assert_eq!(std::fs::read(&final_path).unwrap(), b"new");
        assert!(!temp.exists());
    }

    #[test]
    fn claim_and_rename_moves_and_never_clobbers() {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join(".out.tmp");
        let final_path = dir.path().join("out.mp4");
        fs::write(&temp, b"new").unwrap();

        claim_and_rename(&temp, &final_path).unwrap();
        assert_eq!(fs::read(&final_path).unwrap(), b"new");
        assert!(!temp.exists());

        fs::write(&temp, b"newer").unwrap();
        let err = claim_and_rename(&temp, &final_path).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&final_path).unwrap(), b"new");
    }

    #[test]
    fn validate_output_dir_happy() {
        let dir = tempfile::tempdir().unwrap();
        let canon = validate_output_dir(dir.path().to_str().unwrap()).unwrap();
        assert_eq!(canon, fs::canonicalize(dir.path()).unwrap());
    }

    #[test]
    fn validate_output_dir_missing() {
        let err = validate_output_dir("/nonexistent/revault-test-xyz").unwrap_err();
        assert!(err.contains("Invalid output dir"), "got: {}", err);
    }

    #[test]
    fn validate_output_dir_rejects_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x.txt");
        fs::write(&file, b"hi").unwrap();
        let err = validate_output_dir(file.to_str().unwrap()).unwrap_err();
        assert_eq!(
            err,
            format!("Output path is not a directory: {}", file.to_str().unwrap())
        );
    }

    #[test]
    fn first_available_path_returns_base_when_free() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("out.jpg");
        let mut reserved = HashSet::new();
        assert_eq!(first_available_path(&base, &mut reserved), base);
    }

    #[test]
    fn first_available_path_increments_on_collision() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("out.jpg");
        fs::write(&base, b"old").unwrap();
        let mut reserved = HashSet::new();
        let result = first_available_path(&base, &mut reserved);
        assert_eq!(result, dir.path().join("out_2.jpg"));
    }

    #[test]
    fn first_available_path_respects_reserved_set_across_calls() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("out.jpg");
        let mut reserved = HashSet::new();
        let first = first_available_path(&base, &mut reserved);
        let second = first_available_path(&base, &mut reserved);
        assert_ne!(first, second);
        assert_eq!(second, dir.path().join("out_2.jpg"));
    }

    /// macOS and Windows disks hold only one of `Beach.webp` and `beach.webp`.
    #[test]
    fn first_available_path_sees_names_that_differ_only_in_case_as_one() {
        let dir = tempfile::tempdir().unwrap();
        for (first, second, expected) in [
            ("Beach.webp", "beach.webp", "beach_2.webp"),
            (
                "\u{c9}T\u{c9}.webp",
                "\u{e9}t\u{e9}.webp",
                "\u{e9}t\u{e9}_2.webp",
            ),
        ] {
            let mut reserved = HashSet::new();
            let mut pick = |name| first_available_path(&dir.path().join(name), &mut reserved);
            assert_eq!(pick(first), dir.path().join(first));
            assert_eq!(pick(second), dir.path().join(expected));
        }
    }

    /// macOS sees one name in "\u{e9}" and "e" plus a combining accent.
    #[cfg(target_os = "macos")]
    #[test]
    fn first_available_path_sees_composed_and_decomposed_accents_as_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut reserved = HashSet::new();
        let mut pick = |name| first_available_path(&dir.path().join(name), &mut reserved);
        assert_eq!(pick("caf\u{e9}.jpg"), dir.path().join("caf\u{e9}.jpg"));
        assert_eq!(
            pick("Cafe\u{301}.jpg"),
            dir.path().join("Cafe\u{301}_2.jpg")
        );
    }

    #[test]
    fn output_path_names_next_to_the_input_or_in_the_output_dir() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("clip.mov");
        let mut reserved = HashSet::new();
        let out = output_path(&input, None, "_gif", "gif", &mut reserved).unwrap();
        assert_eq!(out, dir.path().join("clip_gif.gif"));
        // Reserved names and files on disk both count as taken.
        let again = output_path(&input, None, "_gif", "gif", &mut reserved).unwrap();
        assert_eq!(again, dir.path().join("clip_gif_2.gif"));
        fs::write(dir.path().join("clip.pdf"), b"old").unwrap();
        let bare = output_path(&input, None, "", "pdf", &mut HashSet::new()).unwrap();
        assert_eq!(bare, dir.path().join("clip_2.pdf"));

        let dest = tempfile::tempdir().unwrap();
        let dest_str = dest.path().to_str().unwrap();
        let out = output_path(&input, Some(dest_str), "_x", "mp4", &mut HashSet::new()).unwrap();
        assert_eq!(
            out,
            fs::canonicalize(dest.path()).unwrap().join("clip_x.mp4")
        );
    }

    #[test]
    fn output_path_rejects_a_missing_dir_and_a_nameless_input() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("a.jpg");
        let missing = dir.path().join("missing");
        let err = output_path(&input, missing.to_str(), "_x", "jpg", &mut HashSet::new());
        assert!(err.unwrap_err().contains("Invalid output dir"));
        for nameless in ["/", "", "/tmp/.."] {
            let err = output_path(Path::new(nameless), None, "_x", "jpg", &mut HashSet::new());
            assert!(
                err.unwrap_err().contains("invalid file name"),
                "{nameless:?}"
            );
        }
    }

    #[test]
    fn write_new_never_clobbers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.pdf");
        write_new(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        let err = write_new(&path, b"other").unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"new");
    }

    #[cfg(unix)]
    #[test]
    fn first_available_path_skips_dangling_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("out.jpg");
        std::os::unix::fs::symlink(dir.path().join("elsewhere/x"), &base).unwrap();
        let result = first_available_path(&base, &mut HashSet::new());
        assert_eq!(result, dir.path().join("out_2.jpg"));
    }

    #[test]
    fn install_temp_output_refuses_existing_final() {
        let dir = tempfile::tempdir().unwrap();
        let temp = dir.path().join(".clip.revault-tmp.gif");
        let final_path = dir.path().join("clip.gif");
        std::fs::write(&temp, b"new").unwrap();
        std::fs::write(&final_path, b"old").unwrap();

        let err = install_temp_output(&temp, &final_path, "GIF").unwrap_err();
        assert!(err.contains("refusing to overwrite"));
        assert_eq!(std::fs::read(&final_path).unwrap(), b"old");
        assert!(!temp.exists());
    }

    #[test]
    fn confine_keeps_paths_inside_the_allowed_roots() {
        let dir = tempfile::tempdir().unwrap();
        let allowed = dir.path().join("allowed");
        let outside = dir.path().join("outside");
        fs::create_dir_all(allowed.join("sub")).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(allowed.join("sub/a.jpg"), b"x").unwrap();
        fs::write(outside.join("secret.jpg"), b"x").unwrap();
        let roots = [allowed_root(allowed.to_str().unwrap()).unwrap()];
        let ok = |p: &Path| confine(p.to_str().unwrap(), &roots);

        assert!(ok(&allowed.join("sub/a.jpg")).is_ok());
        assert!(ok(&allowed).is_ok());
        let err = ok(&outside.join("secret.jpg")).unwrap_err();
        assert!(err.contains("outside the allowed folders"), "{err}");
        // `..` resolves before the check.
        assert!(ok(&allowed.join("sub/../../outside/secret.jpg")).is_err());
        // A sibling sharing the prefix is not inside.
        fs::create_dir(dir.path().join("allowed-evil")).unwrap();
        assert!(ok(&dir.path().join("allowed-evil")).is_err());
        assert!(confine("relative/a.jpg", &roots)
            .unwrap_err()
            .contains("absolute"));
        assert!(confine(allowed.join("missing.jpg").to_str().unwrap(), &roots).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn confine_follows_symlinks_before_the_check() {
        let dir = tempfile::tempdir().unwrap();
        let allowed = dir.path().join("allowed");
        fs::create_dir(&allowed).unwrap();
        fs::write(dir.path().join("secret.jpg"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.path().join("secret.jpg"), allowed.join("link.jpg"))
            .unwrap();
        std::os::unix::fs::symlink(dir.path(), allowed.join("up")).unwrap();
        let roots = [allowed_root(allowed.to_str().unwrap()).unwrap()];

        assert!(confine(allowed.join("link.jpg").to_str().unwrap(), &roots).is_err());
        assert!(confine(allowed.join("up/secret.jpg").to_str().unwrap(), &roots).is_err());
    }

    #[test]
    fn allowed_root_rejects_files_libraries_and_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jpg");
        fs::write(&file, b"x").unwrap();
        let lib = dir.path().join("Photos Library.photoslibrary");
        fs::create_dir_all(lib.join("originals")).unwrap();

        assert!(allowed_root(file.to_str().unwrap()).is_err());
        assert!(allowed_root(lib.to_str().unwrap()).is_err());
        assert!(allowed_root("relative").is_err());
        // A library inside an allowed folder stays off limits.
        let roots = [allowed_root(dir.path().to_str().unwrap()).unwrap()];
        assert!(confine(lib.join("originals").to_str().unwrap(), &roots).is_err());
    }

    #[test]
    fn validated_file_size_rejects_directories() {
        let dir = tempfile::tempdir().unwrap();
        let err = validated_file_size(dir.path().to_str().unwrap()).unwrap_err();
        assert!(err.contains("not a regular file"));
    }

    #[test]
    fn validated_file_size_returns_regular_file_size() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x.jpg");
        std::fs::write(&file, b"12345").unwrap();
        assert_eq!(validated_file_size(file.to_str().unwrap()).unwrap(), 5);
    }

    #[test]
    fn temporary_output_path_fits_long_names_and_is_unique_within_a_batch() {
        let dir = tempfile::tempdir().unwrap();
        // A valid name (255 is the limit) with no room left for the marker.
        let final_path = dir.path().join(format!("{}.jpg", "a".repeat(240)));
        let temps: HashSet<_> = (0..1000)
            .map(|_| temporary_output_path(&final_path, "Output", "image", "jpg").unwrap())
            .collect();
        assert_eq!(temps.len(), 1000);
        let temp = temps.iter().next().unwrap();
        fs::write(temp, b"new").unwrap();
        install_temp_output(temp, &final_path, "output").unwrap();
    }

    /// One process of the app or of the MCP server, for `start`. On its own it checks nothing.
    #[test]
    fn a_process_that_writes_until_killed() {
        let Ok(dir) = std::env::var("REVAULT_TEST_SESSION") else {
            return;
        };
        let dir = Path::new(&dir);
        let is_app = std::env::var("REVAULT_TEST_ROLE").unwrap() == "app";
        join_session(&dir.join("data"), is_app);
        let output = dir.join("videos/clip.mp4");
        let temp = temporary_output_path(&output, "Output", "video", "mp4").unwrap();
        fs::write(&temp, b"half a video").unwrap();
        println!("\nwriting {}", temp.display());
        std::thread::sleep(Duration::from_secs(120));
    }

    /// Kills the process however the test ends.
    struct Running(std::process::Child, PathBuf);
    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn start(role: &str, dir: &Path) -> Running {
        use std::io::BufRead;
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("paths::tests::a_process_that_writes_until_killed")
            .env("REVAULT_TEST_SESSION", dir)
            .env("REVAULT_TEST_ROLE", role)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = std::io::BufReader::new(child.stdout.take().unwrap());
        let temp = stdout
            .lines()
            .map_while(Result::ok)
            .find_map(|l| l.strip_prefix("writing ").map(PathBuf::from))
            .expect("the process wrote its temporary file");
        make_old(&temp);
        Running(child, temp)
    }

    fn make_old(path: &Path) {
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(std::time::SystemTime::now() - 2 * ABANDONED_AFTER)
            .unwrap();
    }

    /// A real folder, reached through no link (macOS hands out `/var`, a link).
    fn real_tempdir() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap();
        fs::create_dir(real.join("videos")).unwrap();
        (dir, real)
    }

    #[test]
    fn the_next_start_deletes_what_a_killed_process_left() {
        let (_guard, dir) = real_tempdir();
        for role in ["app", "mcp"] {
            let killed = start(role, &dir);
            let leftover = killed.1.clone();
            drop(killed);
            assert!(leftover.exists(), "a kill leaves the file behind");

            drop(start("mcp", &dir));
            assert!(leftover.exists(), "the MCP server deletes nothing");

            let _app = start("app", &dir);
            assert!(!leftover.exists(), "{role}: {}", leftover.display());
        }
    }

    #[test]
    fn a_running_process_keeps_its_file() {
        let (_guard, dir) = real_tempdir();
        // Killed, but while the server was running: nobody can tell yet, so it stays.
        let mcp = start("mcp", &dir);
        let killed = start("app", &dir).1.clone();
        let app = start("app", &dir);
        let second = start("app", &dir);
        for temp in [&mcp.1, &killed, &app.1, &second.1] {
            assert!(temp.exists(), "{}", temp.display());
        }
    }

    /// A session of the app, and the mark of one before it that is over.
    fn sessions(data: &Path) -> (Session, String) {
        let dead = Session::open(data, true).unwrap().mark();
        let session = open_when(data, |s| s.mark() != dead);
        (session, dead)
    }

    /// Tries again: a test that starts a process copies the locked file into it for an instant.
    fn open_when(data: &Path, ready: impl Fn(&Session) -> bool) -> Session {
        (0..500)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(1));
                Session::open(data, true).filter(&ready)
            })
            .expect("a new session")
    }

    fn old_file(path: PathBuf) -> PathBuf {
        fs::write(&path, b"x").unwrap();
        make_old(&path);
        path
    }

    #[test]
    fn only_the_exact_name_of_a_dead_session_is_deleted() {
        let (_guard, dir) = real_tempdir();
        let (session, dead) = sessions(&dir.join("data"));
        let folder = dir.join("videos");
        let live = session.mark();
        let other_install = format!("{:08x}{}", !parse_mark(&dead).unwrap().0, &dead[8..]);
        let upper = dead.to_uppercase().replace('-', "-A");
        let kept: Vec<_> = [
            "clip.mp4".to_string(),
            ".clip.revault-tmp-1-2-3.mp4".into(), // before there were marks
            ".clip.revault-tmp.mp4".into(),
            format!(".clip.revault-tmp-{live}-1-2-3.mp4"),
            format!(".clip.revault-tmp-{other_install}-1-2-3.mp4"),
            format!(".clip.revault-tmp-{upper}-1-2-3.mp4"),
            format!("clip.revault-tmp-{dead}-1-2-3.mp4"),
            format!(".clip.revault-tmp-{dead}-1-2.mp4"),
            format!(".clip.revault-tmp-{dead}-1-2-3-4.mp4"),
            format!(".clip.revault-tmp-{dead}-1-2-x.mp4"),
            format!(".clip.revault-tmp-{dead}-1--3.mp4"),
            format!(".clip.revault-tmp-{dead}-1-2-3 copy.mp4"),
            format!(".clip.revault-tmp-{dead}-1-2-3.mp4.bak"),
            format!(".clip.revault-tmp-{dead}-1-2-3"),
            format!(".clip.revault-tmp-{dead}\u{e9}-1-2-3.mp4"),
        ]
        .map(|name| old_file(folder.join(name)))
        .into();
        let recent = folder.join(format!(".recent.revault-tmp-{dead}-1-2-3.mp4"));
        fs::write(&recent, b"x").unwrap();
        let a_folder = folder.join(format!(".folder.revault-tmp-{dead}-1-2-3.mp4"));
        fs::create_dir(&a_folder).unwrap();
        fs::create_dir(folder.join("sub")).unwrap();
        let deeper = old_file(folder.join(format!("sub/.clip.revault-tmp-{dead}-1-2-3.mp4")));
        let leftover = old_file(folder.join(format!(".a.b.revault-tmp-{dead}-1-2-3.mp4")));

        session.sweep(&folder);

        for path in kept.iter().chain([&recent, &a_folder, &deeper]) {
            assert!(path.exists(), "deleted {}", path.display());
        }
        assert!(!leftover.exists());
    }

    #[test]
    fn libraries_and_missing_folders_are_left_alone() {
        let (_guard, dir) = real_tempdir();
        let (session, dead) = sessions(&dir.join("data"));
        let library = dir.join("Photos Library.photoslibrary/originals");
        fs::create_dir_all(&library).unwrap();
        let inside = old_file(library.join(format!(".a.revault-tmp-{dead}-1-2-3.jpg")));
        session.sweep(&library);
        assert!(inside.exists());
        session.sweep(&dir.join("unplugged"));
        session.sweep(Path::new(""));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_never_followed_and_a_locked_folder_is_skipped() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let (_guard, dir) = real_tempdir();
        let (session, dead) = sessions(&dir.join("data"));
        let folder = dir.join("videos");
        let name = format!(".a.revault-tmp-{dead}-1-2-3.jpg");
        let leftover = old_file(folder.join(&name));

        // The folder itself, and one above it.
        symlink(&folder, dir.join("link")).unwrap();
        session.sweep(&dir.join("link"));
        symlink(&dir, dir.join("up")).unwrap();
        session.sweep(&dir.join("up/videos"));
        assert!(leftover.exists());

        // A link with our name: neither it nor its target goes.
        let target = old_file(dir.join("mine.jpg"));
        let link = folder.join(format!(".b.revault-tmp-{dead}-1-2-3.jpg"));
        symlink(&target, &link).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
        session.sweep(&folder);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(leftover.exists());

        session.swept.lock().unwrap().clear();
        session.sweep(&folder);
        assert!(!leftover.exists());
        assert!(target.exists() && link.symlink_metadata().is_ok());
    }

    #[test]
    fn a_damaged_session_file_starts_over_and_deletes_nothing() {
        let (_guard, dir) = real_tempdir();
        let (data, folder) = (dir.join("data"), dir.join("videos"));
        let (session, dead) = sessions(&data);
        drop(session);
        let lock = data.join("running.lock");
        let leftover = old_file(folder.join(format!(".a.revault-tmp-{dead}-1-2-3.jpg")));
        let too_long = format!("{dead}0");
        for damage in [
            &b""[..],
            &dead.as_bytes()[..12],
            b"\xff\0",
            too_long.as_bytes(),
        ] {
            fs::write(&lock, damage).unwrap();
            let session = open_when(&data, |_| true);
            session.sweep(&folder);
            assert!(leftover.exists(), "{damage:?}");
            assert_ne!(session.mark()[..8], dead[..8], "{damage:?}");
            // The file holds the mark and nothing else, and it is the only one.
            assert_eq!(fs::read_to_string(&lock).unwrap(), session.mark());
            assert_eq!(fs::read_dir(&data).unwrap().count(), 1);
        }
        // The last number there is: a new one, never a generation used before.
        fs::write(&lock, format!("{}-ffffffff", &dead[..8])).unwrap();
        open_when(&data, |s| s.mark()[..8] != dead[..8]);
        // No folder to use: no session, so nothing is marked or deleted.
        assert!(Session::open(&lock, true).is_none());
    }
}
