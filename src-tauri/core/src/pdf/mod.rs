pub mod from_docx;
pub mod from_images;
pub mod merge_split;
pub mod optimize;
pub mod organize;
pub mod protect;
pub mod render;
pub mod searchable;
pub mod sign;

use lopdf::{xref::XrefRecovery, Document};

pub(crate) const PASSWORD_PROTECTED: &str = "This PDF is password-protected — unlock it first";
pub(crate) const DAMAGED: &str = "This file is not a valid PDF or is corrupted";

/// Opens a PDF to read or rewrite it. Every tool that loads one with lopdf
/// goes through here: `Document::load` answers `Ok` for a file it has no
/// password for or that was cut off, without the objects it could not read,
/// and saving that writes a file that lost them for good.
pub fn load(input: &str) -> Result<Document, String> {
    let mut doc = Document::load(input).map_err(|e| match e {
        lopdf::Error::IO(e) => e.to_string(),
        _ => DAMAGED.to_string(),
    })?;
    // lopdf drops /Encrypt once it has decrypted the file (an empty user
    // password), so one that is still there means the objects were not read.
    if doc.trailer.has(b"Encrypt") {
        return Err(PASSWORD_PROTECTED.into());
    }
    require_whole(&mut doc)?;
    Ok(doc)
}

/// Fails if the document has no pages or lost one, or if lopdf had to rebuild
/// its cross-reference table and something the document uses was not found.
/// With an intact table a reference to nothing is legal (it reads as null) and
/// common, so it only counts as damage in a rebuilt one.
pub(crate) fn require_whole(doc: &mut Document) -> Result<(), String> {
    let pages = doc.get_pages();
    if pages.is_empty() || pages.values().any(|id| doc.get_dictionary(*id).is_err()) {
        return Err(DAMAGED.into());
    }
    if doc.xref_recovery == Some(XrefRecovery::Reconstructed) {
        let used = doc.traverse_objects(|_| {});
        if used.iter().any(|id| !doc.objects.contains_key(id)) {
            return Err(DAMAGED.into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Object, Stream};
    use std::path::Path;

    /// A 3-page PDF laid out from the root down: object 1 the catalog, 2 the
    /// page tree, 3 to 5 the pages, 6 the content they share.
    fn three_pages() -> Vec<u8> {
        let mut doc = Document::with_version("1.7");
        let catalog_id = doc.new_object_id();
        let pages_id = doc.new_object_id();
        let content_id = (6, 0);
        let kids: Vec<Object> = (0..3)
            .map(|_| {
                doc.add_object(dictionary! {
                    "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
                    "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
                })
                .into()
            })
            .collect();
        let content = Stream::new(dictionary! {}, b"0 0 50 50 re f".to_vec());
        assert_eq!(doc.add_object(content), content_id);
        let pages = dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 3 };
        doc.objects.insert(pages_id, pages.into());
        let catalog = dictionary! { "Type" => "Catalog", "Pages" => pages_id };
        doc.objects.insert(catalog_id, catalog.into());
        doc.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    fn cut_at(bytes: &[u8], marker: &[u8]) -> Vec<u8> {
        let at = bytes.windows(marker.len()).position(|w| w == marker);
        bytes[..at.unwrap()].to_vec()
    }

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> String {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_string()
    }

    /// What every tool that writes a PDF answers for `input`.
    fn every_writer(input: &str) -> Vec<(&'static str, Result<(), String>)> {
        fn done<T>(r: Result<T, Box<dyn std::error::Error>>) -> Result<(), String> {
            r.map(|_| ()).map_err(|e| e.to_string())
        }
        let opts = optimize::PdfOptions {
            strip_metadata: true,
            compress_streams: true,
            compress_images: true,
        };
        let optimized = optimize::process_batch(&[input.into()], None, opts).remove(0);
        let range = merge_split::SplitMode::Range { start: 1, end: 1 };
        let each = merge_split::SplitMode::EachPage;
        let edit = organize::PageEdit { page: 1, rotate: 0 };
        let signature = sign::SignatureImage::Drawn { png: String::new() };
        let place = sign::Placement {
            page: 1,
            x: 0.0,
            y: 0.0,
            width: 0.5,
        };
        let none = Path::new("/nonexistent");
        let cancelled = std::sync::atomic::AtomicBool::new(false);
        vec![
            ("optimize", optimized.error.map_or(Ok(()), Err)),
            (
                "merge",
                done(merge_split::merge_pdfs(&[input.into()], None)),
            ),
            (
                "split range",
                done(merge_split::split_pdf(input, range, None)),
            ),
            (
                "split each",
                done(merge_split::split_pdf(input, each, None)),
            ),
            (
                "organize",
                done(organize::organize_pdf(input, &[edit], None)),
            ),
            ("sign", done(sign::sign_pdf(input, &signature, place, None))),
            ("protect", done(protect::protect_pdf(input, "pw", None))),
            (
                "searchable",
                searchable::make_searchable(none, none, input, None, &cancelled, |_| {})
                    .map(|_| ())
                    .map_err(|e| format!("{e:?}")),
            ),
        ]
    }

    fn assert_every_writer_refuses(dir: &Path, input: &str, reason: &str) {
        let before = std::fs::read_dir(dir).unwrap().count();
        for (tool, result) in every_writer(input) {
            let err = result.expect_err(tool);
            assert!(err.contains(reason), "{tool} on {input}: {err}");
        }
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), before, "{input}");
    }

    #[test]
    fn no_tool_writes_a_file_from_a_truncated_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let whole = three_pages();
        // A linearized ("fast web view") PDF keeps a trailer up front, so a
        // cut-off download can still name its catalog.
        let mut tree_cut = cut_at(&whole, b"2 0 obj");
        tree_cut.extend(b"trailer\n<</Size 7/Root 1 0 R>>\n");
        for (name, bytes) in [
            ("tree_cut.pdf", tree_cut),
            ("last_page_cut.pdf", cut_at(&whole, b"5 0 obj")),
            ("content_cut.pdf", cut_at(&whole, b"6 0 obj")),
            ("mid_content.pdf", cut_at(&whole, b"50 re f")),
            ("catalog_cut.pdf", cut_at(&whole, b"1 0 obj")),
        ] {
            let input = write(dir.path(), name, &bytes);
            assert_every_writer_refuses(dir.path(), &input, DAMAGED);
        }
    }

    #[test]
    fn no_tool_writes_a_file_from_a_locked_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let plain = write(dir.path(), "plain.pdf", &three_pages());
        let locked = protect::protect_pdf(&plain, "pw", None).unwrap();
        assert_every_writer_refuses(dir.path(), &locked.output_path, "password-protected");
    }

    #[test]
    fn malformed_but_complete_pdfs_still_load() {
        let dir = tempfile::tempdir().unwrap();
        let no_startxref = cut_at(&three_pages(), b"startxref");
        // An intact table with a reference to an object that was never there.
        let mut doc = Document::load_mem(&three_pages()).unwrap();
        doc.objects.remove(&(6, 0));
        let mut null_reference = Vec::new();
        doc.save_to(&mut null_reference).unwrap();
        for bytes in [no_startxref, null_reference] {
            let input = write(dir.path(), "malformed.pdf", &bytes);
            assert_eq!(load(&input).unwrap().get_pages().len(), 3);
        }
    }

    #[test]
    fn a_bad_file_fails_alone_in_a_batch_and_by_name_in_a_merge() {
        let dir = tempfile::tempdir().unwrap();
        let good = write(dir.path(), "good.pdf", &three_pages());
        let locked = protect::protect_pdf(&good, "pw", None).unwrap().output_path;
        let opts = optimize::PdfOptions {
            strip_metadata: true,
            compress_streams: true,
            compress_images: false,
        };
        let paths = [locked, good];
        let results = optimize::process_batch(&paths, None, opts);
        assert_eq!(results[0].error.as_deref(), Some(PASSWORD_PROTECTED));
        assert_eq!(results[1].error, None);
        assert_eq!(load(&results[1].output_path).unwrap().get_pages().len(), 3);

        let err = merge_split::merge_pdfs(&paths, None)
            .unwrap_err()
            .to_string();
        assert_eq!(err, format!("good_protected.pdf: {PASSWORD_PROTECTED}"));
        assert!(!dir.path().join("good_protected_merged.pdf").exists());
    }
}
