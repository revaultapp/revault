use super::merge_split::inherited;
use crate::image::io::checked_size;
use crate::paths::resolve_output_dir;
use lopdf::{Document, Object};
use serde::Deserialize;
use std::collections::HashSet;
use std::error::Error;
use std::path::Path;

/// One page of the output, in output order: `page` is its 1-based number in
/// the input, `rotate` the clockwise degrees added to its current rotation.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct PageEdit {
    pub page: u32,
    pub rotate: i64,
}

const INHERITABLE: [&[u8]; 4] = [b"MediaBox", b"CropBox", b"Resources", b"Rotate"];

/// Writes `<stem>_organized.pdf` with exactly `pages`, in that order and
/// rotation. Input pages left out are deleted.
pub fn organize_pdf(
    input: &str,
    pages: &[PageEdit],
    output_dir: Option<&str>,
) -> Result<String, Box<dyn Error>> {
    crate::paths::validate_input_path(input, false)?;
    checked_size(input)?;
    let mut doc = Document::load(input)?;
    let page_ids = doc.get_pages();
    let page_count = page_ids.len() as u32;

    if pages.is_empty() {
        return Err("cannot delete every page of a PDF".into());
    }
    let mut kept = HashSet::with_capacity(pages.len());
    for edit in pages {
        if edit.page < 1 || edit.page > page_count {
            return Err(format!(
                "page {} out of bounds (document has {page_count} pages)",
                edit.page
            )
            .into());
        }
        if !kept.insert(edit.page) {
            return Err(format!("page {} is listed twice", edit.page).into());
        }
        if edit.rotate % 90 != 0 {
            return Err(format!("rotation {} is not a multiple of 90", edit.rotate).into());
        }
    }

    for edit in pages {
        let id = page_ids[&edit.page];
        let page = doc.get_dictionary(id)?;
        let baked: Vec<(&[u8], Object)> = INHERITABLE
            .into_iter()
            .filter(|key| !page.has(key))
            .filter_map(|key| Some((key, inherited(&doc, page, key)?.clone())))
            .collect();
        let page = doc.get_dictionary_mut(id)?;
        for (key, value) in baked {
            page.set(key, value);
        }
        let current = page
            .get(b"Rotate")
            .and_then(Object::as_float)
            .map_or(0, |r| (r.round() as i64).rem_euclid(360));
        // Both terms reduced first: a crafted /Rotate near i64::MAX must not overflow.
        page.set("Rotate", (current + edit.rotate.rem_euclid(360)) % 360);
    }

    // delete_pages also strips every other reference to those pages (outline
    // entries, annotation /P), so prune can drop their content without leaks.
    let deleted: Vec<u32> = (1..=page_count).filter(|n| !kept.contains(n)).collect();
    doc.delete_pages(&deleted);
    let pages_id = doc.catalog()?.get(b"Pages")?.as_reference()?;
    for edit in pages {
        doc.get_dictionary_mut(page_ids[&edit.page])?
            .set("Parent", pages_id);
    }
    let kids: Vec<Object> = pages.iter().map(|e| page_ids[&e.page].into()).collect();
    let root = doc.get_dictionary_mut(pages_id)?;
    root.set("Kids", kids);
    root.set("Count", pages.len() as i64);
    // Intermediate Pages nodes are now unreachable and go with the deleted pages.
    doc.prune_objects();

    let p = Path::new(input);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let dir = resolve_output_dir(output_dir, p.parent().unwrap_or(Path::new(".")))?;
    let output = crate::paths::first_available_path(
        &dir.join(format!("{stem}_organized.pdf")),
        &mut HashSet::new(),
    );
    let mut buffer = Vec::new();
    doc.save_to(&mut buffer)?;
    std::fs::write(&output, &buffer)?;
    Ok(output.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};
    use std::fs;

    fn edit(page: u32, rotate: i64) -> PageEdit {
        PageEdit { page, rotate }
    }

    // Root (Rotate 90) -> middle node (MediaBox 300x200) -> 3 pages with
    // content PAGE-n; page 2 has its own Rotate 180; an outline entry points
    // at page 2.
    fn nested_doc(dir: &Path) -> String {
        let mut doc = Document::with_version("1.7");
        let root_id = doc.new_object_id();
        let middle_id = doc.new_object_id();
        let mut kids = Vec::new();
        for n in 1..=3 {
            let content = format!("BT (PAGE-{n}) Tj ET").into_bytes();
            let content_id = doc.add_object(Stream::new(dictionary! {}, content));
            let mut page = dictionary! {
                "Type" => "Page", "Parent" => middle_id, "Contents" => content_id,
            };
            if n == 2 {
                page.set("Rotate", 180);
            }
            kids.push(Object::Reference(doc.add_object(page)));
        }
        let outline_id = doc.add_object(dictionary! {
            "Title" => Object::string_literal("Two"),
            "Dest" => vec![kids[1].clone(), "Fit".into()],
        });
        let outlines_id = doc.add_object(dictionary! {
            "Type" => "Outlines", "First" => outline_id, "Last" => outline_id, "Count" => 1,
        });
        doc.objects.insert(
            middle_id,
            dictionary! {
                "Type" => "Pages", "Parent" => root_id, "Kids" => kids, "Count" => 3,
                "MediaBox" => vec![0.into(), 0.into(), 300.into(), 200.into()],
            }
            .into(),
        );
        doc.objects.insert(
            root_id,
            dictionary! {
                "Type" => "Pages", "Kids" => vec![middle_id.into()], "Count" => 3, "Rotate" => 90,
            }
            .into(),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog", "Pages" => root_id, "Outlines" => outlines_id,
        });
        doc.trailer.set("Root", catalog_id);
        let path = dir.join("nested.pdf");
        doc.save(&path).unwrap();
        path.to_str().unwrap().to_string()
    }

    fn page_dicts(path: &str) -> (Document, Vec<lopdf::ObjectId>) {
        let doc = Document::load(path).unwrap();
        let ids = doc.get_pages().into_values().collect();
        (doc, ids)
    }

    #[test]
    fn reorders_rotates_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let input = nested_doc(dir.path());

        let out = organize_pdf(&input, &[edit(3, 90), edit(1, -90)], None).unwrap();

        assert!(out.ends_with("nested_organized.pdf"));
        let (doc, ids) = page_dicts(&out);
        assert_eq!(ids.len(), 2);
        assert!(doc.get_page_content(ids[0]).starts_with(b"BT (PAGE-3)"));
        assert!(doc.get_page_content(ids[1]).starts_with(b"BT (PAGE-1)"));
        let rotate = |id| {
            doc.get_dictionary(id)
                .unwrap()
                .get(b"Rotate")
                .unwrap()
                .as_i64()
                .unwrap()
        };
        // Inherited 90 from the root, plus the edit.
        assert_eq!(rotate(ids[0]), 180);
        assert_eq!(rotate(ids[1]), 0);
        // The middle node is gone, so its MediaBox must be on the page itself.
        let media_box = doc
            .get_dictionary(ids[0])
            .unwrap()
            .get(b"MediaBox")
            .unwrap();
        assert_eq!(media_box.as_array().unwrap()[2].as_i64().unwrap(), 300);
    }

    #[test]
    fn own_rotate_composes_and_wraps() {
        let dir = tempfile::tempdir().unwrap();
        let input = nested_doc(dir.path());
        // A crafted /Rotate that saturates to i64::MAX when read must not overflow.
        let mut doc = Document::load(&input).unwrap();
        let page3 = doc.get_pages()[&3];
        doc.get_dictionary_mut(page3).unwrap().set("Rotate", 1e30);
        doc.save(&input).unwrap();

        let out = organize_pdf(&input, &[edit(2, 270), edit(3, i64::MAX - 7)], None).unwrap();

        let (doc, ids) = page_dicts(&out);
        let rotate = |id| {
            doc.get_dictionary(id)
                .unwrap()
                .get(b"Rotate")
                .unwrap()
                .as_i64()
                .unwrap()
        };
        assert_eq!(rotate(ids[0]), 90);
        assert!((0..360).contains(&rotate(ids[1])));
    }

    #[test]
    fn deleted_pages_leave_no_content_behind() {
        let dir = tempfile::tempdir().unwrap();
        let input = nested_doc(dir.path());

        // Page 2 is also the outline's destination: that reference must not keep it alive.
        let out = organize_pdf(&input, &[edit(1, 0), edit(3, 0)], None).unwrap();

        let (doc, _) = page_dicts(&out);
        let has = |needle: &[u8]| {
            doc.objects.values().any(|o| {
                o.as_stream()
                    .is_ok_and(|s| s.content.windows(needle.len()).any(|w| w == needle))
            })
        };
        assert!(has(b"PAGE-1") && has(b"PAGE-3"));
        assert!(!has(b"PAGE-2"));
        let page_objects = doc
            .objects
            .values()
            .filter(|o| matches!(o.type_name(), Ok(b"Page")))
            .count();
        assert_eq!(page_objects, 2);
    }

    #[test]
    fn rejects_invalid_edits() {
        let dir = tempfile::tempdir().unwrap();
        let input = nested_doc(dir.path());
        for (pages, msg) in [
            (vec![], "every page"),
            (vec![edit(4, 0)], "out of bounds"),
            (vec![edit(0, 0)], "out of bounds"),
            (vec![edit(1, 0), edit(1, 90)], "twice"),
            (vec![edit(1, 45)], "multiple of 90"),
        ] {
            let err = organize_pdf(&input, &pages, None).unwrap_err();
            assert!(err.to_string().contains(msg), "{err}");
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn never_clobbers_an_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let input = nested_doc(dir.path());
        let taken = dir.path().join("nested_organized.pdf");
        fs::write(&taken, b"existing").unwrap();

        let out = organize_pdf(&input, &[edit(1, 0)], None).unwrap();

        assert_ne!(out, taken.to_str().unwrap());
        assert_eq!(fs::read(&taken).unwrap(), b"existing");
    }

    /// Opens the output in pdfium and checks the rendered orientation.
    /// Run with REVAULT_PDFIUM_PATH=<libpdfium> cargo test -- --ignored
    #[test]
    #[ignore]
    fn output_renders_in_pdfium_with_new_orientation() {
        let lib_path = std::env::var("REVAULT_PDFIUM_PATH")
            .expect("set REVAULT_PDFIUM_PATH to the pdfium dylib to run this test");
        let lib_dir = Path::new(&lib_path).parent().unwrap();
        let fixture = format!(
            "{}/tests/fixtures/three_pages.pdf",
            env!("CARGO_MANIFEST_DIR")
        );
        let dir = tempfile::tempdir().unwrap();

        // Fixture pages are 300x200 landscape.
        let out = organize_pdf(
            &fixture,
            &[edit(2, 90), edit(3, 0), edit(1, 180)],
            dir.path().to_str(),
        )
        .unwrap();
        let thumbs = crate::pdf::render::page_thumbnails(lib_dir, &out).unwrap();

        use base64::Engine;
        let sizes: Vec<(u32, u32)> = thumbs
            .iter()
            .map(|uri| {
                let b64 = uri.strip_prefix("data:image/jpeg;base64,").unwrap();
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .unwrap();
                let img = image::load_from_memory(&bytes).unwrap();
                (img.width(), img.height())
            })
            .collect();
        assert_eq!(sizes.len(), 3);
        assert!(
            sizes[0].1 > sizes[0].0,
            "rotated page is portrait: {sizes:?}"
        );
        assert!(
            sizes[1].0 > sizes[1].1,
            "unrotated page is landscape: {sizes:?}"
        );
        assert!(sizes[2].0 > sizes[2].1, "180 keeps landscape: {sizes:?}");
    }
}
