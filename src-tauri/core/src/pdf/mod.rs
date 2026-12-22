pub mod from_docx;
pub mod from_images;
pub mod merge_split;
pub mod optimize;
pub mod organize;
pub mod protect;
pub mod render;
pub mod searchable;
pub mod sign;

use lopdf::xref::{XrefEntry, XrefRecovery};
use lopdf::{DecompressError, Document, Object, ObjectId};

pub(crate) const PASSWORD_PROTECTED: &str = "This PDF is password-protected — unlock it first";
pub(crate) const DAMAGED: &str = "This file is not a valid PDF or is corrupted";

/// Opens a PDF to read or rewrite it. Every tool that loads one with lopdf
/// goes through here: `Document::load` answers `Ok` for a file it has no
/// password for or that is damaged, without the objects it could not read,
/// and saving that writes a file that lost them for good.
pub fn load(input: &str) -> Result<Document, String> {
    let mut doc = Document::load(input).map_err(load_error)?;
    // lopdf drops /Encrypt once it has decrypted the file (an empty user
    // password), so one that is still there means the objects were not read.
    if doc.trailer.has(b"Encrypt") {
        return Err(PASSWORD_PROTECTED.into());
    }
    require_whole(&mut doc)?;
    Ok(doc)
}

pub(crate) fn load_error(e: lopdf::Error) -> String {
    match e {
        // The disk, or a stream over lopdf's size limit: the file may be fine.
        lopdf::Error::IO(e) => e.to_string(),
        lopdf::Error::Decompress(e @ DecompressError::MemoryLimitExceeded { .. }) => e.to_string(),
        _ => DAMAGED.to_string(),
    }
}

/// Fails if the document has no pages, or uses something lopdf could not read.
pub(crate) fn require_whole(doc: &mut Document) -> Result<(), String> {
    let rebuilt = doc.xref_recovery == Some(XrefRecovery::Reconstructed);
    let used = doc.traverse_objects(|_| {});
    let pages = doc.get_pages();
    if pages.is_empty()
        || pages.values().any(|id| doc.get_dictionary(*id).is_err())
        || used.iter().any(|id| unread(doc, *id, rebuilt))
        // lopdf keeps the ciphertext of an object it fails to decrypt, and takes
        // a locked file cut off right before its encryption dictionary for a
        // plain one. Saved, that is lost for good.
        // shortcut: only streams that start with Flate or JPEG data are checked,
        // not JPX, CCITT, unfiltered ones or strings; add those if a file needs it.
        || (rebuilt || doc.was_encrypted()) && !protect::streams_decrypted(doc)
    {
        return Err(DAMAGED.into());
    }
    Ok(())
}

/// Whether the file has an object `id` that lopdf skipped or read without its
/// data. A reference to an object the file never had is legal (it reads as
/// null) and common; a rebuilt cross-reference table can't tell the two apart.
fn unread(doc: &Document, id: ObjectId, rebuilt: bool) -> bool {
    match doc.objects.get(&id) {
        // lopdf leaves a stream empty when it can't resolve its /Length.
        Some(Object::Stream(s)) => {
            s.start_position.is_some()
                && s.content.is_empty()
                && s.dict
                    .get_deref(b"Length", doc)
                    .and_then(Object::as_i64)
                    .ok()
                    != Some(0)
        }
        Some(_) => false,
        None => {
            rebuilt
                || match doc.reference_table.get(id.0) {
                    // Some writers list an object that never existed at offset 0.
                    Some(XrefEntry::Normal { offset, generation }) => {
                        *offset > 0 && *generation == id.1
                    }
                    Some(XrefEntry::Compressed { .. }) => id.1 == 0,
                    _ => false,
                }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, xref::XrefType, SaveOptions, Stream};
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

    /// The bytes with `from` replaced by `to`, everything after it shifted if
    /// the lengths differ.
    fn swap(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
        let mut out = cut_at(bytes, from);
        out.extend(to);
        out.extend(&bytes[out.len() - to.len() + from.len()..]);
        out
    }

    /// What every tool that writes from a PDF answers for `input`.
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
        let images = render::PdfToImagesOptions {
            format: render::RasterFormat::Png,
            dpi: 72,
            pages: render::PageSelection::All,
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
            ("unlock", done(protect::unlock_pdf(input, "wrong", None))),
            (
                "to images",
                render::pdf_to_images(none, input, None, images, Default::default(), |_| {})
                    .map(|_| ())
                    .map_err(|e| format!("{e:?}")),
            ),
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
            let reason = match tool {
                "unlock" if reason == PASSWORD_PROTECTED => "Wrong password",
                _ => reason,
            };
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
    fn no_tool_writes_a_file_from_a_pdf_with_an_unreadable_object() {
        let dir = tempfile::tempdir().unwrap();
        let whole = three_pages();
        // The same pages with a note, each object in an object stream of its
        // own; the last one, the note's, is garbled.
        let mut doc = Document::load_mem(&whole).unwrap();
        let note = doc.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Text" });
        let page = doc.get_dictionary_mut((3, 0)).unwrap();
        page.set("Annots", vec![note.into()]);
        let mut packed = Vec::new();
        let options = SaveOptions::builder()
            .use_object_streams(true)
            .use_xref_streams(true)
            .max_objects_per_stream(1)
            .build();
        doc.save_with_options(&mut packed, options).unwrap();
        let last = |bytes: &[u8], marker: &[u8]| {
            let mut windows = bytes.windows(marker.len());
            windows.rposition(|w| w == marker).unwrap()
        };
        let container = last(&packed, b"/ObjStm");
        let members = container + cut_at(&packed[container..], b"stream\n").len() + 7;
        packed[members..members + 5].fill(0xff);
        for (name, bytes) in [
            ("content.pdf", swap(&whole, b"6 0 obj", b"xxxxxxx")),
            ("packed.pdf", packed),
            // An edit by hand moved the last object and the table itself.
            ("moved.pdf", swap(&whole, b"5 0 obj", b"5 0 obj     ")),
            ("no_length.pdf", swap(&whole, b"/Length", b"/Lxngth")),
        ] {
            let input = write(dir.path(), name, &bytes);
            assert_every_writer_refuses(dir.path(), &input, DAMAGED);
        }
    }

    #[test]
    fn unlock_refuses_a_damaged_or_cut_off_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let plain = write(dir.path(), "plain.pdf", &three_pages());
        let locked = protect::protect_pdf(&plain, "pw", None).unwrap();
        let locked = std::fs::read(locked.output_path).unwrap();
        // Encryption dictionary (8) and trailer (9) up front, as in a
        // linearized file, then the objects up to the cut.
        let mut linearized = b"%PDF-1.7\n".to_vec();
        let tail = cut_at(&locked, b"8 0 obj").len();
        linearized.extend(cut_at(&locked[tail..], b"startxref"));
        let body = cut_at(&locked, b"1 0 obj").len();
        linearized.extend(cut_at(&locked[body..], b"6 0 obj"));
        for (name, bytes) in [
            ("cut_linearized.pdf", linearized),
            ("object.pdf", swap(&locked, b"6 0 obj", b"xxxxxxx")),
            ("cut.pdf", cut_at(&locked, b"6 0 obj")),
            ("not_a.pdf", b"a photo".to_vec()),
        ] {
            let input = write(dir.path(), name, &bytes);
            let err = protect::unlock_pdf(&input, "pw", None).unwrap_err();
            assert_eq!(err.to_string(), DAMAGED, "{name}");
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 6);
    }

    #[test]
    fn no_tool_writes_ciphertext_from_a_locked_pdf_cut_at_its_encryption_dictionary() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::load_mem(&three_pages()).unwrap();
        // Long enough that lopdf keeps it compressed.
        let content = b"0 0 50 50 re f\n".repeat(20);
        let content_id = (6, 0);
        doc.objects
            .insert(content_id, Stream::new(dictionary! {}, content).into());
        doc.compress();
        let plain = dir.path().join("plain.pdf");
        doc.save(&plain).unwrap();
        let locked = protect::protect_pdf(plain.to_str().unwrap(), "pw", None).unwrap();
        let locked = std::fs::read(locked.output_path).unwrap();
        let input = write(dir.path(), "cut.pdf", &cut_at(&locked, b"9 0 obj"));
        assert!(Document::load(&input).unwrap().get_pages().len() == 3);
        assert_every_writer_refuses(dir.path(), &input, DAMAGED);
    }

    #[test]
    fn no_tool_writes_ciphertext_as_a_photo_from_a_cut_off_locked_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.jpg");
        image::RgbImage::new(64, 64).save(&photo).unwrap();
        let fit = from_images::ImagesToPdfOptions {
            page_size: from_images::PageSize::Fit,
            margin: from_images::PageMargin::None,
        };
        let photo = photo.to_str().unwrap().to_string();
        let plain = from_images::images_to_pdf(&[photo], None, fit).unwrap();
        load(&plain.output_path).unwrap();
        let locked = protect::protect_pdf(&plain.output_path, "pw", None).unwrap();
        let locked = std::fs::read(locked.output_path).unwrap();
        let mut cut = cut_at(&locked, b"/Standard");
        cut.truncate(cut.windows(7).rposition(|w| w == b"endobj\n").unwrap() + 7);
        let input = write(dir.path(), "cut.pdf", &cut);
        assert_eq!(Document::load(&input).unwrap().get_pages().len(), 1);
        assert_every_writer_refuses(dir.path(), &input, DAMAGED);
    }

    #[test]
    fn no_tool_writes_a_file_from_a_locked_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let plain = write(dir.path(), "plain.pdf", &three_pages());
        let locked = protect::protect_pdf(&plain, "pw", None).unwrap();
        assert_every_writer_refuses(dir.path(), &locked.output_path, PASSWORD_PROTECTED);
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
        // The same, listed as an object at offset 0.
        let mut doc = Document::load_mem(&three_pages()).unwrap();
        doc.reference_table.cross_reference_type = XrefType::CrossReferenceTable;
        let mut table = Vec::new();
        doc.save_to(&mut table).unwrap();
        let listed = format!("{:010} 00000 n", cut_at(&table, b"6 0 obj").len());
        let at_zero = swap(&table, listed.as_bytes(), b"0000000000 00000 n");
        for bytes in [no_startxref, null_reference, at_zero] {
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
