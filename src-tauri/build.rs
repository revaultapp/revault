fn main() {
    // bundle.resources lists this folder and tauri-build rejects a missing path. It stays
    // out of git (no placeholder file, which would ship in every installer) until
    // scripts/fetch-pdfium.sh fills it; an empty folder bundles nothing.
    std::fs::create_dir_all("resources/pdfium").expect("create src-tauri/resources/pdfium");
    tauri_build::build()
}
