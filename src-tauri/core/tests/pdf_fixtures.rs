//! Regression tests on a real 3-page PDF (see fixtures/README.md).
use lopdf::Document;
use revault_core::pdf::merge_split::{split_pdf, SplitMode};
use revault_core::pdf::optimize::{process_pdf, PdfOptions};
use revault_core::pdf::organize::{organize_pdf, PageEdit};

const MARKERS: [&str; 3] = ["RV-PAGE-1-MARKER", "RV-PAGE-2-MARKER", "RV-PAGE-3-MARKER"];

fn fixture() -> String {
    format!(
        "{}/tests/fixtures/three_pages.pdf",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// Every object in the file, with streams decoded: what a reader could recover,
/// referenced or not.
fn pdf_text(path: &str) -> (Document, String) {
    let doc = Document::load(path).unwrap();
    let mut text = String::new();
    for obj in doc.objects.values() {
        text.push_str(&format!("{obj:?}\n"));
        if let Ok(s) = obj.as_stream() {
            let content = s
                .decompressed_content()
                .unwrap_or_else(|_| s.content.clone());
            text.push_str(&String::from_utf8_lossy(&content));
        }
    }
    (doc, text)
}

fn assert_only_pages(path: &str, pages: &[usize]) {
    let (doc, text) = pdf_text(path);
    assert_eq!(doc.get_pages().len(), pages.len(), "{path}");
    for (i, marker) in MARKERS.iter().enumerate() {
        assert_eq!(
            text.contains(marker),
            pages.contains(&(i + 1)),
            "{path}: {marker}"
        );
    }
}

#[test]
fn fixture_has_three_marked_pages_and_author() {
    let (_, text) = pdf_text(&fixture());
    assert!(MARKERS.iter().all(|m| text.contains(m)));
    assert!(text.contains("Test Author") && text.contains("TestWriter"));
}

#[test]
fn split_each_page_contains_only_its_page() {
    let dir = tempfile::tempdir().unwrap();
    let parts = split_pdf(&fixture(), SplitMode::EachPage, dir.path().to_str()).unwrap();
    assert_eq!(parts.len(), 3);
    for (i, part) in parts.iter().enumerate() {
        assert_only_pages(part, &[i + 1]);
    }
}

#[test]
fn split_range_contains_only_its_pages() {
    let dir = tempfile::tempdir().unwrap();
    let mode = SplitMode::Range { start: 2, end: 3 };
    let parts = split_pdf(&fixture(), mode, dir.path().to_str()).unwrap();
    assert_eq!(parts.len(), 1);
    assert_only_pages(&parts[0], &[2, 3]);
}

#[test]
fn metadata_strip_removes_author_and_creator() {
    let dir = tempfile::tempdir().unwrap();
    for compress_streams in [false, true] {
        let out = dir.path().join(format!("out_{compress_streams}.pdf"));
        let out = out.to_str().unwrap();
        let opts = PdfOptions {
            strip_metadata: true,
            compress_streams,
            compress_images: false,
        };
        process_pdf(&fixture(), out, opts).unwrap();
        let (doc, text) = pdf_text(out);
        assert!(!doc.trailer.has(b"Info"));
        for leak in ["Test Author", "TestWriter"] {
            assert!(
                !text.contains(leak),
                "compress={compress_streams}: {leak} left"
            );
        }
        assert_only_pages(out, &[1, 2, 3]);
    }
}

#[test]
fn organize_reorders_rotates_and_drops_pages() {
    let dir = tempfile::tempdir().unwrap();
    let pages = [
        PageEdit {
            page: 3,
            rotate: 90,
        },
        PageEdit {
            page: 1,
            rotate: -90,
        },
    ];
    let out = organize_pdf(&fixture(), &pages, dir.path().to_str()).unwrap();
    assert_only_pages(&out, &[1, 3]);
    let doc = Document::load(&out).unwrap();
    let order: Vec<(String, i64)> = doc
        .get_pages()
        .into_values()
        .map(|id| {
            let content = String::from_utf8_lossy(&doc.get_page_content(id)).into_owned();
            let marker = MARKERS.iter().find(|m| content.contains(*m)).unwrap();
            let page = doc.get_dictionary(id).unwrap();
            let rotate = page.get(b"Rotate").unwrap().as_i64().unwrap();
            (marker.to_string(), rotate)
        })
        .collect();
    assert_eq!(
        order,
        [
            ("RV-PAGE-3-MARKER".into(), 90),
            ("RV-PAGE-1-MARKER".into(), 270)
        ]
    );
}
