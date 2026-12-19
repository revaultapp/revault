//! Regression tests on a real 3-page PDF (see fixtures/README.md).
use lopdf::Document;
use revault_core::pdf::merge_split::{split_pdf, SplitMode};
use revault_core::pdf::optimize::{process_pdf, PdfOptions};
use revault_core::pdf::organize::{organize_pdf, PageEdit};
use revault_core::pdf::protect::{protect_pdf, unlock_pdf};

const MARKERS: [&str; 3] = ["RV-PAGE-1-MARKER", "RV-PAGE-2-MARKER", "RV-PAGE-3-MARKER"];

fn fixture() -> String {
    fixture_named("three_pages.pdf")
}

fn fixture_named(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

// three_pages.pdf encrypted by qpdf, user password "user-pw", owner "owner-pw".
const QPDF_ENCRYPTED: [&str; 3] = [
    "enc_rc4_128.pdf",
    "enc_aes_128.pdf",
    "enc_aes_256_objstm.pdf",
];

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

fn assert_unlocked_intact(path: &str, label: &str) {
    assert_only_pages(path, &[1, 2, 3]);
    let (doc, text) = pdf_text(path);
    assert!(!doc.trailer.has(b"Encrypt"), "{label}");
    // Info is a string, so this proves strings were decrypted, not only streams.
    assert!(text.contains("Test Author"), "{label}: Info not decrypted");
}

// The owner password on RC4/AES-128 used to authenticate but derive the wrong
// key (lopdf #584); AES-256 here also packs objects in object streams.
#[test]
fn unlock_qpdf_files_with_user_or_owner_password() {
    let dir = tempfile::tempdir().unwrap();
    for name in QPDF_ENCRYPTED {
        for password in ["user-pw", "owner-pw"] {
            let out = unlock_pdf(&fixture_named(name), password, dir.path().to_str()).unwrap();
            assert_eq!(out.page_count, 3);
            assert_unlocked_intact(&out.output_path, &format!("{name}/{password}"));
        }
        let err = unlock_pdf(&fixture_named(name), "not-it", dir.path().to_str()).unwrap_err();
        assert_eq!(err.to_string(), "Wrong password", "{name}");
        let err = protect_pdf(&fixture_named(name), "x", dir.path().to_str()).unwrap_err();
        assert!(
            err.to_string().contains("already password-protected"),
            "{name}"
        );
    }
    // 6 outputs, no stray file from the wrong-password attempts.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 6);
}

// Empty user password: lopdf decrypts on load, and decrypting again used to
// re-scramble RC4 content (lopdf #574).
#[test]
fn unlock_restrictions_only_pdf_needs_no_password() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture_named("enc_owner_only_rc4.pdf");
    let out = unlock_pdf(&path, "", dir.path().to_str()).unwrap();
    assert_unlocked_intact(&out.output_path, "empty password");
    let out = unlock_pdf(&path, "owner-pw", dir.path().to_str()).unwrap();
    assert_unlocked_intact(&out.output_path, "owner password");
}

#[test]
fn unlock_rejects_unencrypted_and_protect_round_trips_fixture() {
    let dir = tempfile::tempdir().unwrap();
    let err = unlock_pdf(&fixture(), "x", dir.path().to_str()).unwrap_err();
    assert_eq!(err.to_string(), "This PDF is not password-protected");

    let protected = protect_pdf(&fixture(), "s3cret", dir.path().to_str()).unwrap();
    let raw = std::fs::read(&protected.output_path).unwrap();
    assert!(!raw.windows(11).any(|w| w == b"Test Author"));
    let out = unlock_pdf(&protected.output_path, "s3cret", dir.path().to_str()).unwrap();
    assert_unlocked_intact(&out.output_path, "protect round trip");
}

/// Opens Protect output (and Unlock output of the qpdf files) in pdfium, the
/// engine behind Chrome's viewer. Ignored without the dylib; run with:
///   REVAULT_PDFIUM_PATH=resources/pdfium/libpdfium.dylib cargo test -p revault-core --test pdf_fixtures -- --ignored
/// One test on purpose: pdfium must not be driven from two threads at once.
#[test]
#[ignore]
fn protected_pdf_opens_in_pdfium_only_with_the_password() {
    use pdfium_render::prelude::*;
    use revault_core::pdf::from_images::{images_to_pdf, ImagesToPdfOptions, PageMargin, PageSize};

    let lib = std::env::var("REVAULT_PDFIUM_PATH").expect("set REVAULT_PDFIUM_PATH");
    let pdfium = Pdfium::new(Pdfium::bind_to_library(&lib).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().to_str();

    let text = |path: &str, password: Option<&str>| -> Vec<String> {
        let doc = pdfium.load_pdf_from_file(path, password).unwrap();
        doc.pages()
            .iter()
            .map(|p| p.text().unwrap().all())
            .collect()
    };

    let protected = protect_pdf(&fixture(), "pdfium-pw", out_dir).unwrap();
    assert!(pdfium
        .load_pdf_from_file(&protected.output_path, None)
        .is_err());
    assert!(pdfium
        .load_pdf_from_file(&protected.output_path, Some("wrong"))
        .is_err());
    let pages = text(&protected.output_path, Some("pdfium-pw"));
    assert_eq!(pages.len(), 3);
    for (page, marker) in pages.iter().zip(MARKERS) {
        assert!(page.contains(marker), "{page:?}");
    }

    let jpg = fixture_named("photo_gps_iptc.jpg");
    let opts = ImagesToPdfOptions {
        page_size: PageSize::Fit,
        margin: PageMargin::None,
    };
    let with_image = images_to_pdf(&[jpg], out_dir, opts).unwrap();
    let protected = protect_pdf(&with_image.output_path, "pdfium-pw", out_dir).unwrap();
    let doc = pdfium
        .load_pdf_from_file(&protected.output_path, Some("pdfium-pw"))
        .unwrap();
    let page = doc.pages().get(0).unwrap();
    let decoded: Vec<_> = page
        .objects()
        .iter()
        .filter_map(|o| o.as_image_object().map(|i| i.get_raw_image().unwrap()))
        .collect();
    assert_eq!(decoded.len(), 1);
    assert_eq!((decoded[0].width(), decoded[0].height()), (64, 48));

    for name in QPDF_ENCRYPTED {
        let out = unlock_pdf(&fixture_named(name), "owner-pw", out_dir).unwrap();
        let pages = text(&out.output_path, None);
        assert_eq!(pages.len(), 3, "{name}");
        for (page, marker) in pages.iter().zip(MARKERS) {
            assert!(page.contains(marker), "{name}: {page:?}");
        }
    }
}
