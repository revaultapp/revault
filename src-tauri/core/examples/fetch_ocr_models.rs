//! Downloads the pinned OCR models with the app's own downloader (hash
//! checked), for the ignored OCR tests: CI runs it, then sets
//! REVAULT_OCR_MODELS to the same folder.
//!   cargo run -p revault-core --example fetch_ocr_models -- <dir>

use std::path::Path;
use std::sync::atomic::AtomicBool;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: fetch_ocr_models <dir>");
    revault_core::tools::ocr_models::download(Path::new(&dir), &AtomicBool::new(false), |_, _| {})
        .unwrap_or_else(|e| panic!("model download failed: {e:?}"));
    println!("OCR models ready in {dir}");
}
