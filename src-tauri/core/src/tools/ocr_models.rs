//! PP-OCRv6 small models (Apache-2.0), downloaded on first use from
//! PaddlePaddle's official Hugging Face repos, pinned to a commit and checked
//! against a SHA-256 computed locally over the downloaded bytes.
//! Updating a model means changing its revision, hash and size together.

use super::{fetch_verified, sha256_hex};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

struct ModelFile {
    name: &'static str,
    url: &'static str,
    sha256: &'static str,
    size: u64,
}

/// Detector, recognizer, and the recognizer's `inference.yml` (it holds the
/// character dictionary), in the order `read_verified` returns them.
const FILES: [ModelFile; 3] = [
    ModelFile {
        name: "det.onnx",
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/28fe5895c24fd108c19eb3e8479f4ab385fbfc62/inference.onnx",
        sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
        size: 9_880_512,
    },
    ModelFile {
        name: "rec.onnx",
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.onnx",
        sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
        size: 21_159_378,
    },
    ModelFile {
        name: "rec.yml",
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.yml",
        sha256: "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1",
        size: 150_579,
    },
];

/// Where the models live inside the app data directory.
pub fn models_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("models").join("pp-ocrv6-small")
}

/// Cheap presence check for the UI; `read_verified` does the real check.
pub fn installed(models_dir: &Path) -> bool {
    FILES.iter().all(|f| {
        std::fs::metadata(models_dir.join(f.name))
            .map(|m| m.len() == f.size)
            .unwrap_or(false)
    })
}

/// Reads every model file and checks its pinned hash. A damaged file is
/// deleted, so `installed` reports false and the UI offers the download again.
pub(crate) fn read_verified(models_dir: &Path) -> Result<[Vec<u8>; 3], String> {
    let mut out: [Vec<u8>; 3] = Default::default();
    for (slot, f) in out.iter_mut().zip(&FILES) {
        let path = models_dir.join(f.name);
        let bytes = std::fs::read(&path)
            .map_err(|_| "The text recognition models are not installed".to_string())?;
        if sha256_hex(&bytes) != f.sha256 {
            let _ = std::fs::remove_file(&path);
            return Err(
                "The text recognition models are damaged — download them again".to_string(),
            );
        }
        *slot = bytes;
    }
    Ok(out)
}

/// Downloads the missing model files into `models_dir`. Progress is reported
/// over the whole set; a file only lands under its final name after its hash
/// matched, so a cancel or failure never leaves a half-written model behind.
pub fn download(
    models_dir: &Path,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<(), crate::Error> {
    std::fs::create_dir_all(models_dir)
        .map_err(|e| format!("Could not create the models folder: {e}"))?;
    let total: u64 = FILES.iter().map(|f| f.size).sum();
    let mut done = 0u64;
    for f in &FILES {
        let path = models_dir.join(f.name);
        if std::fs::metadata(&path)
            .map(|m| m.len() == f.size)
            .unwrap_or(false)
        {
            done += f.size;
            progress(done, total);
            continue;
        }
        let bytes = fetch_verified(f.url, f.sha256, f.size, cancelled, |n, _| {
            progress(done + n, total)
        })?;
        let tmp = models_dir.join(format!("{}.download.tmp", f.name));
        std::fs::File::create(&tmp)
            .and_then(|mut file| file.write_all(&bytes))
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                format!("Could not save the model: {e}")
            })?;
        done += f.size;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_pinned_to_a_commit() {
        for f in &FILES {
            assert!(f.url.starts_with("https://huggingface.co/PaddlePaddle/"));
            assert!(!f.url.contains("/main/"), "{} follows a branch", f.name);
            let rev = f
                .url
                .split("/resolve/")
                .nth(1)
                .unwrap()
                .split('/')
                .next()
                .unwrap();
            assert_eq!(rev.len(), 40, "{} is not pinned to a commit", f.name);
            assert_eq!(f.sha256.len(), 64);
        }
    }

    #[test]
    fn installed_needs_every_file_at_its_pinned_size() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!installed(dir.path()));
        for f in &FILES {
            std::fs::write(dir.path().join(f.name), vec![0u8; f.size as usize]).unwrap();
        }
        assert!(installed(dir.path()));
        std::fs::write(dir.path().join("rec.yml"), b"short").unwrap();
        assert!(!installed(dir.path()));
    }

    #[test]
    fn a_damaged_model_is_rejected_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        for f in &FILES {
            std::fs::write(dir.path().join(f.name), vec![0u8; f.size as usize]).unwrap();
        }
        let err = read_verified(dir.path()).unwrap_err();
        assert!(err.contains("damaged"), "{err}");
        assert!(!dir.path().join("det.onnx").exists());
        assert!(!installed(dir.path()));
    }

    #[test]
    fn a_cancelled_download_stops_before_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let r = download(dir.path(), &AtomicBool::new(true), |_, _| {});
        assert_eq!(r.unwrap_err(), crate::Error::Cancelled);
        assert!(!dir.path().join("det.onnx").exists());
    }
}
