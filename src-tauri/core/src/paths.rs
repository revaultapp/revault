use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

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
    spare(&canonical);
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
/// Every format the app writes through a temporary file.
const TEMP_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "avif", "heic", "heif", "pdf", "gif", "m4a", "mp3", "mp4", "mov",
    "avi", "mkv", "webm", "m4v", "3gp", "mts", "m2ts", "mpg", "mpeg", "wmv", "dv",
];
const ABANDONED_AFTER: Duration = Duration::from_secs(60 * 60);

/// What the name of a temporary file says: the generation of the process that made it (none
/// in 0.1.0), when, and the extension. `None` for any other name.
fn parse_temporary_name(path: &Path) -> Option<(Option<u64>, SystemTime, &str)> {
    let name = path.file_name()?.to_str()?;
    let (_, rest) = name.strip_prefix('.')?.rsplit_once(TEMP_MARKER)?;
    let (numbers, ext) = rest.split_once('.')?;
    let numbers: Vec<_> = numbers.split('-').collect();
    let (generation, [pid, nonce, n]) = match numbers[..] {
        [generation, pid, nonce, n] => (Some(parse_generation(generation)?), [pid, nonce, n]),
        [pid, nonce, n] => (None, [pid, nonce, n]),
        _ => return None,
    };
    let is_number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    if ![pid, nonce, n].into_iter().all(is_number) || ext.is_empty() || ext.contains('.') {
        return None;
    }
    let made = SystemTime::UNIX_EPOCH.checked_add(Duration::from_nanos(nonce.parse().ok()?))?;
    Some((generation, made, ext))
}

/// Whether `path` is named like our own unfinished files, whoever left it. Every walk over
/// folders skips them: they are not the person's files, and they go away on their own.
pub(crate) fn is_temporary_output(path: &Path) -> bool {
    parse_temporary_name(path).is_some()
}

static SESSION: OnceLock<Session> = OnceLock::new();

/// Call once at startup, with the app's own local data folder: from then on this process's
/// temporary files can be told from a person's files, and from those of a process that died.
/// `sweeps`: whether this process also moves to the Trash what a dead one left, in each folder
/// it writes to. The MCP server does not: it promises to touch no file. If the folder cannot
/// be used, nothing is ever moved.
pub fn join_session(data_dir: &Path, sweeps: bool) {
    if let Some(session) = Session::open(data_dir, sweeps) {
        let _ = SESSION.set(session);
    }
}

/// A leftover that the person gives to the app is a photo or a video like any other: no job of
/// this process sweeps it.
fn spare(input: &Path) {
    if let Some(session) = SESSION
        .get()
        .filter(|s| s.made_by_the_dead(input).is_some())
    {
        let mut spared = session.spared.lock().unwrap_or_else(|e| e.into_inner());
        spared.insert(input.to_path_buf());
    }
}

/// Every process keeps `running.lock` locked (shared) while it lives, and the system lets go
/// when it dies, however it dies. A process that finds nobody else starts a new generation, a
/// random number it adds to the file, so every generation before the last one is dead.
/// The file starts with its own `file_id`: in a copy, on another computer, those generations
/// may be alive, so there the list starts empty.
struct Session {
    generation: u64,
    dead: Vec<u64>,
    sweeps: bool,
    swept: Mutex<HashMap<PathBuf, Instant>>,
    spared: Mutex<HashSet<PathBuf>>,
    _lock: File,
}

fn format_generation(generation: u64) -> String {
    format!("{generation:016x}")
}

fn parse_generation(text: &str) -> Option<u64> {
    let generation = u64::from_str_radix(text, 16).ok()?;
    (format_generation(generation) == text).then_some(generation)
}

/// A number that a copy of the file does not keep. On Windows some copy and backup tools do
/// keep it, the creation date: then the copy still knows the generations of the original.
fn file_id(file: &File) -> std::io::Result<u64> {
    let meta = file.metadata()?;
    #[cfg(unix)]
    return Ok(std::os::unix::fs::MetadataExt::ino(&meta));
    #[cfg(not(unix))]
    Ok(meta
        .created()?
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64))
}

/// The numbers in the file, damaged lines left out; empty if the file is a copy.
fn read_generations(lock: &mut File) -> std::io::Result<Vec<u64>> {
    let mut bytes = Vec::new();
    lock.rewind()?;
    lock.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut numbers = text.lines().filter_map(parse_generation);
    if numbers.next() != Some(file_id(lock)?) {
        return Ok(Vec::new());
    }
    Ok(numbers.collect())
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
            // Thousands of starts: forget them, which only means that what they left stays.
            let too_long = lock.metadata().ok()?.len() > 64 * 1024;
            if too_long || read_generations(&mut lock).ok()?.is_empty() {
                lock.set_len(0).ok()?;
                lock.rewind().ok()?;
                write!(lock, "{}", format_generation(file_id(&lock).ok()?)).ok()?;
            }
            lock.seek(SeekFrom::End(0)).ok()?;
            // The line break goes first: it ends a line that a power cut left half written.
            write!(lock, "\n{}", format_generation(getrandom::u64().ok()?)).ok()?;
            // The next power cut must not take it.
            lock.sync_data().ok()?;
            lock.unlock().ok()?;
        }
        lock.try_lock_shared().ok()?;
        // Read under the lock that keeps it still: another process may have won the gap.
        let mut dead = read_generations(&mut lock).ok()?;
        Some(Self {
            generation: dead.pop()?,
            dead,
            sweeps,
            swept: Mutex::default(),
            spared: Mutex::default(),
            _lock: lock,
        })
    }

    /// When `path` was made, if a dead process of this computer made it.
    fn made_by_the_dead(&self, path: &Path) -> Option<SystemTime> {
        let (generation, made, ext) = parse_temporary_name(path)?;
        let ours = self.dead.contains(&generation?)
            && TEMP_EXTENSIONS.contains(&ext.to_lowercase().as_str());
        ours.then_some(made)
    }

    /// Calls `discard` for what dead processes left in `dir`, a folder a job is about to write
    /// to. Looks once an hour at most, not once per file of a batch. Anything that fails is
    /// skipped.
    fn sweep(&self, dir: &Path, discard: impl Fn(&Path)) {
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
        let is_old = |t: SystemTime| t.elapsed().is_ok_and(|age| age > ABANDONED_AFTER);
        for entry in std::fs::read_dir(&real).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(made) = self.made_by_the_dead(&path) else {
                continue;
            };
            // The lock is the proof; this is for an ffmpeg that outlived the app. The date of
            // the file says when it last wrote, but photos and PDFs are given the date of the
            // original, so the time in the name must be old too.
            // Not `entry.metadata()`: on Windows that date is stale while a file is open.
            let abandoned = path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.modified().is_ok_and(is_old) && is_old(made));
            let spared = self.spared.lock().unwrap_or_else(|e| e.into_inner());
            if abandoned && !spared.contains(&path) {
                discard(&path);
            }
        }
    }
}

#[cfg(not(test))]
use crate::dedupe::move_to_trash;
#[cfg(test)]
use tests::move_to_trash;

/// To the Trash, never for good: a mistake here can be undone. Without a Trash the file stays.
fn discard(leftover: &Path) {
    #[cfg(unix)]
    if cfg!(target_os = "linux") && !is_on_the_disk_of_the_trash(leftover) {
        return;
    }
    // On its own thread: on Windows the call sets COM up in a way the HEIC decoder refuses.
    std::thread::scope(|scope| {
        let _ = scope.spawn(|| move_to_trash(leftover)).join();
    });
}

/// Whether `path` is on the disk of the person's own Trash. On any other the `trash` crate may
/// copy the file there, gigabytes perhaps: on Linux it does when it cannot make a second Trash.
#[cfg(unix)]
fn is_on_the_disk_of_the_trash(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let disk = |p: &Path| p.metadata().map(|m| m.dev()).ok();
    disk(path).is_some()
        && disk(path) == dirs::data_dir().and_then(|trash| trash.ancestors().find_map(disk))
}

/// Builds a hidden sibling path (`.{stem}.revault-tmp-{generation}-{pid}-{nonce}-{n}.{ext}`, the
/// generation only after `join_session`) next to `final_path`, used so encoders write to a temp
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
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    // Batches ask from many threads within one clock tick.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let generation = SESSION.get().map_or(String::new(), |session| {
        session.sweep(parent, discard);
        format!("{}-", format_generation(session.generation))
    });
    Ok(parent.join(format!(
        ".{stem}{TEMP_MARKER}{generation}{}-{nonce}-{n}.{ext}",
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
    // A result named like a temporary file would be hidden, and could go to the Trash.
    let mut free = |p: &Path| {
        !is_temporary_output(p)
            && p.symlink_metadata().is_err()
            && reserved.insert(same_name_key(p))
    };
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
    // A batch names every output before its first job starts, and sweeps.
    let _ = input.canonicalize().map(|input| spare(&input));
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

/// Whether `path` itself is where a system keeps what was thrown away. An external disk brings the
/// folders of every system it was used on, and a network disk has its own (QNAP, Samba, Synology).
/// An ordinary folder called "Trash" is not one.
pub(crate) fn is_trash(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let of_a_user = |uid: &str| !uid.is_empty() && uid.bytes().all(|b| b.is_ascii_digit());
    matches!(
        name,
        ".Trash" | ".Trashes" | "@Recycle" | ".recycle" | "#recycle"
    ) || name.strip_prefix(".Trash-").is_some_and(of_a_user)
        || name.eq_ignore_ascii_case("$Recycle.Bin")
        || path.ends_with(".local/share/Trash")
        || (cfg!(target_os = "linux")
            && dirs::data_dir().is_some_and(|data| data.join("Trash") == path))
}

/// Refuses `path` when it is, or sits inside, the Trash. Expects a canonical path.
pub(crate) fn reject_trash(path: &Path) -> Result<(), String> {
    if path.ancestors().any(is_trash) {
        return Err(format!(
            "{} is in the Trash: Revault does not look for copies there",
            path.display()
        ));
    }
    Ok(())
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
    if is_temporary_output(&canonical) {
        return Err(format!("{} is an unfinished file", canonical.display()));
    }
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
    fn the_trash_of_every_system_is_told_from_a_folder_called_trash() {
        for trash in [
            "/Users/a/.Trash",
            "/Volumes/USB/.Trashes",
            "/media/usb/.Trash-1000",
            "/home/a/.local/share/Trash",
            "/x/$RECYCLE.BIN",
            "/x/$Recycle.Bin",
            "/Volumes/nas/@Recycle",
            "/Volumes/nas/.recycle",
            "/Volumes/nas/#recycle",
        ] {
            let trash = Path::new(trash);
            assert!(is_trash(trash), "{trash:?}");
            assert!(!is_trash(&trash.join("501")), "only the folder itself");
            assert!(reject_trash(&trash.join("501/IMG_1.jpg")).is_err());
        }
        for folder in [
            "/a/Trash",
            "/a/trash",
            "/a/.Trash-old",
            "/a/.Trash-",
            "/a/recycle",
            "/",
        ] {
            assert!(!is_trash(Path::new(folder)), "{folder}");
        }
        assert!(reject_trash(Path::new("/a/Trash/IMG_1.jpg")).is_ok());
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

    /// The person's own Trash is not for tests: only a GitHub runner's is used.
    pub(super) fn move_to_trash(path: &Path) -> Result<(), String> {
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            return crate::dedupe::move_to_trash(path).map_err(|e| e.to_string());
        }
        let trash = path.ancestors().nth(2).unwrap().join("trash");
        fs::create_dir_all(&trash).unwrap();
        fs::rename(path, trash.join(path.file_name().unwrap())).map_err(|e| e.to_string())
    }

    /// One process of the app or of the MCP server, for `start`. On its own it checks nothing.
    #[test]
    fn a_process_that_writes_until_killed() {
        let Ok(dir) = std::env::var("REVAULT_TEST_SESSION") else {
            return;
        };
        let dir = Path::new(&dir);
        let role = std::env::var("REVAULT_TEST_ROLE").unwrap();
        join_session(&dir.join("data"), role != "mcp");
        // What a page, or the start of a batch, does with every file dropped on it.
        for file in fs::read_dir(dir.join("videos")).unwrap().flatten() {
            match role.as_str() {
                "app given it" => drop(validate_input_path(file.path().to_str().unwrap(), false)),
                "app with a batch" => drop(output_path(
                    &file.path(),
                    None,
                    "_x",
                    "mp4",
                    &mut HashSet::new(),
                )),
                _ => {}
            }
        }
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

    /// Starts such a process, and makes the file it writes look two hours old.
    fn start(role: &str, dir: &Path) -> Running {
        use std::io::BufRead;
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("paths::tests::a_process_that_writes_until_killed")
            .env("REVAULT_TEST_SESSION", dir)
            .env("REVAULT_TEST_ROLE", role)
            // Linux: the Trash is in here, on the same disk as the file.
            .env("XDG_DATA_HOME", dir.join("data"))
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = std::io::BufReader::new(child.stdout.take().unwrap());
        let temp = stdout
            .lines()
            .map_while(Result::ok)
            .find_map(|l| l.strip_prefix("writing ").map(PathBuf::from))
            .expect("the process wrote its temporary file");
        let (_, made, _) = parse_temporary_name(&temp).unwrap();
        let name = temp.file_name().unwrap().to_str().unwrap();
        let name = name.replace(&nanos(made), &nanos(made - 2 * ABANDONED_AFTER));
        let old = temp.with_file_name(name);
        fs::rename(&temp, &old).unwrap();
        make_old(&old);
        Running(child, old)
    }

    fn nanos(time: SystemTime) -> String {
        let since = time.duration_since(SystemTime::UNIX_EPOCH).unwrap();
        since.as_nanos().to_string()
    }

    fn make_old(path: &Path) {
        let file = File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - 2 * ABANDONED_AFTER)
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
    fn the_next_start_moves_what_a_killed_process_left_to_the_trash() {
        let (_guard, dir) = real_tempdir();
        let mut discarded = Vec::new();
        for role in ["app", "mcp"] {
            let killed = start(role, &dir);
            let leftover = killed.1.clone();
            drop(killed);
            assert!(leftover.exists(), "a kill leaves the file behind");

            let server = start("mcp", &dir).1.clone();
            assert!(leftover.exists(), "the MCP server touches nothing");

            let app = start("app", &dir).1.clone();
            assert!(!leftover.exists(), "{role}: {}", leftover.display());
            assert!(!server.exists() && app.exists());
            discarded.extend([leftover, server]);
            fs::remove_file(app).unwrap();
        }
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            let trash = |path: &PathBuf| dir.join("trash").join(path.file_name().unwrap());
            assert!(discarded.iter().all(|path| trash(path).exists()));
        }
    }

    #[test]
    fn a_leftover_the_person_gives_to_the_app_is_not_swept_by_its_job() {
        for role in ["app given it", "app with a batch"] {
            let (_guard, dir) = real_tempdir();
            let leftover = start("app", &dir).1.clone();
            let _app = start(role, &dir);
            assert!(leftover.exists(), "{role}");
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

    /// A session of the app, and the generation of one before it that is over.
    fn sessions(data: &Path) -> (Session, u64) {
        let dead = open_when(data, |_| true).generation;
        let session = open_when(data, |s| s.generation != dead);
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

    /// The end of a temporary file's name, made two hours ago.
    fn mark(generation: u64) -> String {
        let made = nanos(SystemTime::now() - 2 * ABANDONED_AFTER);
        format!(".revault-tmp-{}-1-{made}", format_generation(generation))
    }

    fn sweep(session: &Session, dir: &Path) {
        session.swept.lock().unwrap().clear();
        session.sweep(dir, |leftover| fs::remove_file(leftover).unwrap());
    }

    #[test]
    fn only_the_exact_name_of_a_dead_session_is_discarded() {
        let (_guard, dir) = real_tempdir();
        let (session, dead) = sessions(&dir.join("data"));
        let folder = dir.join("videos");
        let gone = mark(dead);
        let upper = format!("{dead:016X}");
        let kept: Vec<_> = [
            "clip.mp4".to_string(),
            ".clip.revault-tmp-1-2-3.mp4".into(), // 0.1.0
            ".clip.revault-tmp.mp4".into(),
            format!(".clip{}-3.mp4", mark(session.generation)),
            format!(".clip{}-3.mp4", mark(!dead)), // another computer
            format!(".clip.revault-tmp-{upper}F-1-2-3.mp4"),
            format!("clip{gone}-3.mp4"),
            format!(".clip{gone}.mp4"),
            format!(".clip{gone}-3-4.mp4"),
            format!(".clip{gone}-x.mp4"),
            format!(".clip{gone}--3.mp4"),
            format!(".clip{gone}-3 copy.mp4"),
            format!(".clip{gone}-3.mp4.bak"),
            format!(".clip{gone}-3"),
            format!(".clip{gone}-3.txt"),
            format!(".clip{gone}-3.docx"),
            // Made just now.
            format!(
                ".clip.revault-tmp-{}-1-{}-3.mp4",
                format_generation(dead),
                nanos(SystemTime::now())
            ),
        ]
        .map(|name| old_file(folder.join(name)))
        .into();
        // Written just now.
        let recent = folder.join(format!(".recent{gone}-3.mp4"));
        fs::write(&recent, b"x").unwrap();
        let a_folder = folder.join(format!(".folder{gone}-3.mp4"));
        fs::create_dir(&a_folder).unwrap();
        #[cfg(unix)] // Windows does not open a folder like this.
        File::open(&a_folder)
            .and_then(|f| f.set_modified(SystemTime::now() - 2 * ABANDONED_AFTER))
            .unwrap();
        fs::create_dir(folder.join("sub")).unwrap();
        let deeper = old_file(folder.join(format!("sub/.clip{gone}-3.mp4")));
        let leftovers = [
            old_file(folder.join(format!(".a.b{gone}-3.mp4"))),
            old_file(folder.join(format!(".a{gone}-3.JPG"))),
        ];

        sweep(&session, &folder);

        for path in kept.iter().chain([&recent, &a_folder, &deeper]) {
            assert!(path.exists(), "discarded {}", path.display());
        }
        assert!(leftovers.iter().all(|l| !l.exists()));
    }

    #[test]
    fn a_copy_of_the_data_folder_knows_nothing_about_the_original() {
        let (_guard, dir) = real_tempdir();
        let folder = dir.join("videos");
        let (here, dead) = sessions(&dir.join("data"));
        let live = old_file(folder.join(format!(".live{}-1.mp4", mark(here.generation))));
        let left = old_file(folder.join(format!(".left{}-1.mp4", mark(dead))));

        // Another computer, set up from a backup of this one.
        let copy = dir.join("copy");
        fs::create_dir(&copy).unwrap();
        fs::copy(dir.join("data/running.lock"), copy.join("running.lock")).unwrap();
        for _ in 0..2 {
            let there = open_when(&copy, |_| true);
            assert_ne!(there.generation, here.generation);
            sweep(&there, &folder);
            assert!(live.exists() && left.exists());
        }

        sweep(&here, &folder);
        assert!(live.exists() && !left.exists());
    }

    #[test]
    fn no_output_takes_the_name_of_a_temporary_file() {
        let (_guard, dir) = real_tempdir();
        // Text read from a photo: the same name, another extension.
        let photo = dir.join(format!(".scan{}-3.jpg", mark(7)));
        for ext in ["txt", "pdf"] {
            let out = output_path(&photo, None, "", ext, &mut HashSet::new()).unwrap();
            assert!(!is_temporary_output(&out), "{}", out.display());
        }
    }

    #[test]
    fn confine_refuses_an_unfinished_file() {
        let (_guard, dir) = real_tempdir();
        let leftover = old_file(dir.join(format!(".scan{}-3.jpg", mark(7))));
        let err = confine(leftover.to_str().unwrap(), &[dir]).unwrap_err();
        assert!(err.contains("unfinished"), "{err}");
    }

    #[test]
    fn libraries_and_missing_folders_are_left_alone() {
        let (_guard, dir) = real_tempdir();
        let (session, dead) = sessions(&dir.join("data"));
        let library = dir.join("Photos Library.photoslibrary/originals");
        fs::create_dir_all(&library).unwrap();
        let inside = old_file(library.join(format!(".a{}-3.jpg", mark(dead))));
        sweep(&session, &library);
        assert!(inside.exists());
        sweep(&session, &dir.join("unplugged"));
        sweep(&session, Path::new(""));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_never_followed_and_a_locked_folder_is_skipped() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let (_guard, dir) = real_tempdir();
        let (session, dead) = sessions(&dir.join("data"));
        let folder = dir.join("videos");
        let leftover = old_file(folder.join(format!(".a{}-3.jpg", mark(dead))));

        // The folder itself, and one above it.
        symlink(&folder, dir.join("link")).unwrap();
        sweep(&session, &dir.join("link"));
        symlink(&dir, dir.join("up")).unwrap();
        sweep(&session, &dir.join("up/videos"));
        assert!(leftover.exists());

        // A link with our name: neither it nor its target goes.
        let target = old_file(dir.join("mine.jpg"));
        let link = folder.join(format!(".b{}-3.jpg", mark(dead)));
        symlink(&target, &link).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
        sweep(&session, &folder);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(leftover.exists());

        sweep(&session, &folder);
        assert!(!leftover.exists());
        assert!(target.exists() && link.symlink_metadata().is_ok());
    }

    #[test]
    fn a_damaged_session_file_forgets_and_nothing_is_discarded() {
        let (_guard, dir) = real_tempdir();
        let (data, folder) = (dir.join("data"), dir.join("videos"));
        let (session, dead) = sessions(&data);
        drop(session);
        let lock = data.join("running.lock");
        let good = fs::read_to_string(&lock).unwrap();
        let leftover = old_file(folder.join(format!(".a{}-3.jpg", mark(dead))));
        let too_long = format!("{good}{}", "\n0".repeat(40_000));
        for damage in ["", &good[..10], &good[1..], &too_long] {
            fs::write(&lock, damage).unwrap();
            let session = open_when(&data, |_| true);
            sweep(&session, &folder);
            assert!(leftover.exists());
            assert!(session.dead.is_empty());
            // Two numbers and nothing else, in the only file there is.
            assert_eq!(fs::read_to_string(&lock).unwrap().len(), 16 + 1 + 16);
            assert_eq!(fs::read_dir(&data).unwrap().count(), 1);
        }
        // A last line cut short by a power failure does not spoil the next one.
        fs::write(&lock, &good[..good.len() - 5]).unwrap();
        let session = open_when(&data, |_| true);
        assert_eq!(session.dead, [dead]);
        // No folder to use: no session, so nothing is marked or discarded.
        assert!(Session::open(&lock, true).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn only_the_disk_of_the_trash_counts() {
        let trash = dirs::data_dir().unwrap();
        let nearest = trash.ancestors().find(|p| p.exists()).unwrap();
        assert!(is_on_the_disk_of_the_trash(nearest));
        assert!(!is_on_the_disk_of_the_trash(Path::new("/dev/null")));
        // Linux: another disk where anybody may write.
        assert!(!is_on_the_disk_of_the_trash(Path::new("/dev/shm")));
    }
}
