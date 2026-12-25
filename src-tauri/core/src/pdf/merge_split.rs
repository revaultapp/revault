use crate::image::io::checked_size;
use crate::paths::{output_path, write_new};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct MergeResult {
    pub output_path: String,
    pub output_size: u64,
    pub page_count: usize,
}

#[derive(Debug, Clone, Copy)]
pub enum SplitMode {
    Range { start: u32, end: u32 },
    EachPage,
}

/// What a page can take from an ancestor Pages node (ISO 32000-1, 7.7.3.4).
const INHERITABLE: [&[u8]; 4] = [b"MediaBox", b"CropBox", b"Resources", b"Rotate"];

/// The value of `key` on the page or its nearest ancestor, as stored (a
/// reference stays a reference).
pub(crate) fn inherited<'a>(
    doc: &'a Document,
    page_dict: &'a Dictionary,
    key: &[u8],
) -> Option<&'a Object> {
    let mut node = page_dict;
    // Depth cap: a crafted /Parent cycle must not loop forever.
    for _ in 0..64 {
        if let Ok(value) = node.get(key) {
            return Some(value);
        }
        node = doc
            .get_dictionary(node.get(b"Parent").ok()?.as_reference().ok()?)
            .ok()?;
    }
    None
}

/// Copies onto a page what it inherits. Flattening the Pages tree (merge,
/// organize) gives every page a new Parent, and without this the page loses its
/// fonts, size or rotation.
pub(crate) fn bake_inherited(doc: &mut Document, page_id: ObjectId) -> lopdf::Result<()> {
    let page = doc.get_dictionary(page_id)?;
    let baked: Vec<(&[u8], Object)> = INHERITABLE
        .into_iter()
        .filter(|key| !page.has(key))
        .filter_map(|key| Some((key, inherited(doc, page, key)?.clone())))
        .collect();
    let page = doc.get_dictionary_mut(page_id)?;
    for (key, value) in baked {
        page.set(key, value);
    }
    Ok(())
}

/// Leaves in `doc` only the pages `kept` (1-based numbers), in that order, all
/// directly under the root of the page tree.
pub(crate) fn keep_pages(doc: &mut Document, kept: &[u32]) -> lopdf::Result<()> {
    let pages = doc.get_pages();
    let kept = kept
        .iter()
        .map(|n| {
            pages
                .get(n)
                .copied()
                .ok_or(lopdf::Error::PageNumberNotFound(*n))
        })
        .collect::<lopdf::Result<Vec<ObjectId>>>()?;
    for id in &kept {
        bake_inherited(doc, *id)?;
    }
    // delete_pages also strips every other reference to those pages (outline
    // entries, annotation /P), so prune can drop their content without leaks.
    // By object, not by number: a file can list the same page twice.
    let kept_ids: HashSet<ObjectId> = kept.iter().copied().collect();
    let deleted: Vec<u32> = pages
        .iter()
        .filter(|(_, id)| !kept_ids.contains(id))
        .map(|(n, _)| *n)
        .collect();
    doc.delete_pages(&deleted);
    let root_id = doc.catalog()?.get(b"Pages")?.as_reference()?;
    for id in &kept {
        doc.get_dictionary_mut(*id)?.set("Parent", root_id);
    }
    let kids: Vec<Object> = kept.iter().map(|id| (*id).into()).collect();
    let root = doc.get_dictionary_mut(root_id)?;
    root.set("Count", kids.len() as i64);
    root.set("Kids", kids);
    // Intermediate Pages nodes are now unreachable and go with the deleted pages.
    doc.prune_objects();
    Ok(())
}

pub fn merge_pdfs(
    paths: &[String],
    output_dir: Option<&str>,
) -> Result<MergeResult, Box<dyn Error>> {
    if paths.is_empty() {
        return Err("no input paths provided".into());
    }
    for p in paths {
        crate::paths::validate_input_path(p, false)?;
        checked_size(p)?;
    }

    let mut version = "1.4".to_string();
    let mut next_id = 1u32;
    let mut merged_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut merged_pages: Vec<(ObjectId, Dictionary)> = Vec::new();

    for path in paths {
        let mut doc = super::load(path).map_err(|e| {
            let name = Path::new(path).file_name().unwrap_or_default();
            format!("{}: {e}", name.to_string_lossy())
        })?;
        if doc.version > version {
            version = doc.version.clone();
        }
        doc.renumber_objects_with(next_id);
        next_id = doc.max_id + 1;

        for page_id in doc.get_pages().into_values() {
            bake_inherited(&mut doc, page_id)?;
            merged_pages.push((page_id, doc.get_dictionary(page_id)?.clone()));
        }

        for (id, obj) in doc.objects {
            if !matches!(obj.type_name(), Ok(b"Page") | Ok(b"Pages") | Ok(b"Catalog")) {
                merged_objects.insert(id, obj);
            }
        }
    }

    let mut document = Document::with_version(version);
    document.max_id = next_id - 1;
    document.objects = merged_objects;

    let pages_id = document.new_object_id();
    let kids: Vec<Object> = merged_pages
        .iter()
        .map(|(id, _)| Object::Reference(*id))
        .collect();
    let page_count = kids.len();

    for (page_id, mut page) in merged_pages {
        page.set("Parent", pages_id);
        document.objects.insert(page_id, page.into());
    }

    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => page_count as i64,
        }),
    );

    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);

    let output = output_path(
        Path::new(&paths[0]),
        output_dir,
        "_merged",
        "pdf",
        &mut HashSet::new(),
    )?;

    let mut buffer = Vec::new();
    document.save_to(&mut buffer)?;
    write_new(&output, &buffer)?;
    let output_size = buffer.len() as u64;

    Ok(MergeResult {
        output_path: output.to_string_lossy().into_owned(),
        output_size,
        page_count,
    })
}

pub fn split_pdf(
    input: &str,
    mode: SplitMode,
    output_dir: Option<&str>,
) -> Result<Vec<String>, Box<dyn Error>> {
    crate::paths::validate_input_path(input, false)?;
    checked_size(input)?;
    let mut doc = super::load(input)?;
    let page_count = doc.get_pages().len() as u32;

    let p = Path::new(input);
    let mut reserved = HashSet::new();

    match mode {
        SplitMode::Range { start, end } => {
            if start < 1 || end < start || end > page_count {
                return Err(format!(
                    "page range {start}-{end} out of bounds (document has {page_count} pages)"
                )
                .into());
            }
            let suffix = format!("_pages_{start}-{end}");
            let output = output_path(p, output_dir, &suffix, "pdf", &mut reserved)?;
            keep_pages(&mut doc, &(start..=end).collect::<Vec<_>>())?;
            let mut buffer = Vec::new();
            doc.save_to(&mut buffer)?;
            write_new(&output, &buffer)?;
            Ok(vec![output.to_string_lossy().into_owned()])
        }
        SplitMode::EachPage => {
            let mut outputs = Vec::with_capacity(page_count as usize);
            let written = (|| -> Result<(), Box<dyn Error>> {
                // Pages come out of a copy of their block, not of the whole
                // document, which would take the square of the page count.
                const BLOCK: u32 = 64;
                for first in (1..=page_count).step_by(BLOCK as usize) {
                    let last = page_count.min(first + BLOCK - 1);
                    let mut block = doc.clone();
                    keep_pages(&mut block, &(first..=last).collect::<Vec<_>>())?;
                    for n in first..=last {
                        let suffix = format!("_page_{n}");
                        let output = output_path(p, output_dir, &suffix, "pdf", &mut reserved)?;
                        let mut sub = block.clone();
                        keep_pages(&mut sub, &[n - first + 1])?;
                        let mut buffer = Vec::new();
                        sub.save_to(&mut buffer)?;
                        write_new(&output, &buffer)?;
                        outputs.push(output.to_string_lossy().into_owned());
                    }
                }
                Ok(())
            })();
            // Not half a split: the caller only learns of the error.
            if let Err(e) = written {
                for output in &outputs {
                    let _ = std::fs::remove_file(output);
                }
                return Err(e);
            }
            Ok(outputs)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};
    use std::fs;

    #[test]
    fn inherited_walks_up_the_tree_and_stops_on_a_parent_cycle() {
        let mut doc = Document::with_version("1.4");
        let root_id = doc.new_object_id();
        let page_id = doc.new_object_id();
        doc.objects.insert(
            root_id,
            Object::Dictionary(dictionary! { "Type" => "Pages", "Rotate" => 90 }),
        );
        doc.objects.insert(
            page_id,
            Object::Dictionary(dictionary! { "Type" => "Page", "Parent" => root_id }),
        );
        let page = doc.get_dictionary(page_id).unwrap();
        assert_eq!(inherited(&doc, page, b"Rotate"), Some(&Object::Integer(90)));
        assert_eq!(inherited(&doc, page, b"CropBox"), None);

        // A crafted /Parent loop must end, not hang.
        let looped = dictionary! { "Type" => "Page", "Parent" => page_id };
        doc.objects.insert(page_id, Object::Dictionary(looped));
        let page = doc.get_dictionary(page_id).unwrap();
        assert_eq!(inherited(&doc, page, b"MediaBox"), None);
    }

    fn multi_page_pdf(page_count: u32) -> Document {
        let mut doc = Document::with_version("1.4");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for _ in 0..page_count {
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
            });
            kids.push(Object::Reference(page_id));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => page_count as i64,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        doc
    }

    fn save_doc(doc: &mut Document) -> Vec<u8> {
        let mut buf = Vec::new();
        doc.save_to(&mut buf).unwrap();
        buf
    }

    #[test]
    fn merge_combines_page_counts() {
        let dir = tempfile::tempdir().unwrap();
        let path_a = dir.path().join("a.pdf");
        let path_b = dir.path().join("b.pdf");
        fs::write(&path_a, save_doc(&mut multi_page_pdf(2))).unwrap();
        fs::write(&path_b, save_doc(&mut multi_page_pdf(3))).unwrap();

        let paths = vec![
            path_a.to_str().unwrap().to_string(),
            path_b.to_str().unwrap().to_string(),
        ];
        let result = merge_pdfs(&paths, None).unwrap();

        assert_eq!(result.page_count, 5);
        let out_doc = Document::load(&result.output_path).unwrap();
        assert_eq!(out_doc.get_pages().len(), 5);
    }

    #[test]
    fn merge_single_input_is_degenerate_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path_a = dir.path().join("a.pdf");
        fs::write(&path_a, save_doc(&mut multi_page_pdf(3))).unwrap();

        let paths = vec![path_a.to_str().unwrap().to_string()];
        let result = merge_pdfs(&paths, None).unwrap();

        assert_eq!(result.page_count, 3);
    }

    #[test]
    fn merge_empty_paths_returns_error() {
        assert!(merge_pdfs(&[], None).is_err());
    }

    #[test]
    fn merge_no_clobber_when_output_exists() {
        let dir = tempfile::tempdir().unwrap();
        let path_a = dir.path().join("a.pdf");
        let path_b = dir.path().join("b.pdf");
        fs::write(&path_a, save_doc(&mut multi_page_pdf(1))).unwrap();
        fs::write(&path_b, save_doc(&mut multi_page_pdf(1))).unwrap();
        // Pre-occupy the name merge_pdfs would naturally pick.
        fs::write(dir.path().join("a_merged.pdf"), b"existing").unwrap();

        let paths = vec![
            path_a.to_str().unwrap().to_string(),
            path_b.to_str().unwrap().to_string(),
        ];
        let result = merge_pdfs(&paths, None).unwrap();

        assert_ne!(
            result.output_path,
            dir.path().join("a_merged.pdf").to_str().unwrap()
        );
    }

    #[test]
    fn split_range_returns_page_subset() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("doc.pdf");
        fs::write(&input, save_doc(&mut multi_page_pdf(5))).unwrap();

        let outputs = split_pdf(
            input.to_str().unwrap(),
            SplitMode::Range { start: 2, end: 4 },
            None,
        )
        .unwrap();

        assert_eq!(outputs.len(), 1);
        let out_doc = Document::load(&outputs[0]).unwrap();
        assert_eq!(out_doc.get_pages().len(), 3);
    }

    #[test]
    fn split_parts_do_not_carry_other_pages_content() {
        let mut doc = multi_page_pdf(2);
        let pages: Vec<_> = doc.get_pages().values().copied().collect();
        for (n, page_id) in pages.iter().enumerate() {
            let content = format!("BT (PAGE-{}-SECRET) Tj ET", n + 1).into_bytes();
            let content_id = doc.add_object(Stream::new(dictionary! {}, content));
            doc.get_dictionary_mut(*page_id)
                .unwrap()
                .set("Contents", content_id);
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("doc.pdf");
        fs::write(&input, save_doc(&mut doc)).unwrap();
        let has = |path: &str, needle: &[u8]| {
            fs::read(path)
                .unwrap()
                .windows(needle.len())
                .any(|w| w == needle)
        };

        let range = split_pdf(
            input.to_str().unwrap(),
            SplitMode::Range { start: 1, end: 1 },
            None,
        )
        .unwrap();
        let each = split_pdf(input.to_str().unwrap(), SplitMode::EachPage, None).unwrap();

        assert!(has(&range[0], b"PAGE-1-SECRET"));
        assert!(!has(&range[0], b"PAGE-2-SECRET"));
        assert!(!has(&each[0], b"PAGE-2-SECRET"));
        assert!(has(&each[1], b"PAGE-2-SECRET"));
        assert!(!has(&each[1], b"PAGE-1-SECRET"));
    }

    #[test]
    fn split_range_out_of_bounds_returns_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("doc.pdf");
        fs::write(&input, save_doc(&mut multi_page_pdf(5))).unwrap();

        let err = split_pdf(
            input.to_str().unwrap(),
            SplitMode::Range { start: 3, end: 9 },
            None,
        )
        .unwrap_err();

        assert!(err.to_string().contains("out of bounds"));
        assert!(err.to_string().contains("5 pages"));
    }

    #[test]
    fn split_each_page_produces_n_outputs() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("doc.pdf");
        fs::write(&input, save_doc(&mut multi_page_pdf(4))).unwrap();

        let outputs = split_pdf(input.to_str().unwrap(), SplitMode::EachPage, None).unwrap();

        assert_eq!(outputs.len(), 4);
        for output in &outputs {
            let out_doc = Document::load(output).unwrap();
            assert_eq!(out_doc.get_pages().len(), 1);
        }
    }

    /// Two 300x200 pages, "<text> 1" and "<text> 2", that take font, size, crop and
    /// a quarter turn from the root of the page tree, two levels up. Page 2 has
    /// a /Rotate of its own, 180.
    fn inheriting_pdf(path: &Path, text: &str) -> String {
        let mut doc = Document::with_version("1.4");
        let root_id = doc.new_object_id();
        let middle_id = doc.new_object_id();
        let mut kids: Vec<Object> = Vec::new();
        for n in 1..=2 {
            let content = format!("BT /F1 24 Tf 40 90 Td ({text} {n}) Tj ET").into_bytes();
            let content_id = doc.add_object(Stream::new(dictionary! {}, content));
            let mut page = dictionary! {
                "Type" => "Page", "Parent" => middle_id, "Contents" => content_id,
            };
            if n == 2 {
                page.set("Rotate", 180);
            }
            kids.push(doc.add_object(page).into());
        }
        let middle = dictionary! {
            "Type" => "Pages", "Parent" => root_id, "Kids" => kids, "Count" => 2,
        };
        doc.objects.insert(middle_id, middle.into());
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let root = dictionary! {
            "Type" => "Pages", "Kids" => vec![middle_id.into()], "Count" => 2,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
            "MediaBox" => vec![0.into(), 0.into(), 300.into(), 200.into()],
            "CropBox" => vec![0.into(), 0.into(), 280.into(), 180.into()],
            "Rotate" => 90,
        };
        doc.objects.insert(root_id, root.into());
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root_id });
        doc.trailer.set("Root", catalog_id);
        doc.save(path).unwrap();
        path.to_str().unwrap().to_string()
    }

    /// Each output with the pages it should have, as (text, rotation).
    fn inheriting_outputs(dir: &Path) -> Vec<(String, Vec<(&'static str, i64)>)> {
        let a = inheriting_pdf(&dir.join("a.pdf"), "ALPHA");
        let b = inheriting_pdf(&dir.join("b.pdf"), "BRAVO");
        let merged = merge_pdfs(&[a.clone(), b], None).unwrap().output_path;
        let range = split_pdf(&a, SplitMode::Range { start: 1, end: 2 }, None).unwrap();
        let each = split_pdf(&a, SplitMode::EachPage, None).unwrap();
        let (a1, a2) = (("ALPHA 1", 90), ("ALPHA 2", 180));
        vec![
            (merged, vec![a1, a2, ("BRAVO 1", 90), ("BRAVO 2", 180)]),
            (range[0].clone(), vec![a1, a2]),
            (each[0].clone(), vec![a1]),
            (each[1].clone(), vec![a2]),
        ]
    }

    #[test]
    fn pages_keep_what_they_inherit() {
        let dir = tempfile::tempdir().unwrap();
        for (path, expected) in inheriting_outputs(dir.path()) {
            let doc = Document::load(&path).unwrap();
            let pages = doc.get_pages();
            assert_eq!(pages.len(), expected.len(), "{path}");
            for (id, (text, rotate)) in pages.into_values().zip(expected) {
                assert!(
                    String::from_utf8_lossy(&doc.get_page_content(id)).contains(text),
                    "{path}: {text}"
                );
                let page = doc.get_dictionary(id).unwrap();
                let value = |key: &[u8]| inherited(&doc, page, key).unwrap();
                assert_eq!(value(b"Rotate").as_i64().unwrap(), rotate, "{path}: {text}");
                for (key, width) in [(&b"MediaBox"[..], 300), (b"CropBox", 280)] {
                    let rect = value(key).as_array().unwrap();
                    assert_eq!(rect[2].as_i64().unwrap(), width, "{path}: {text}");
                }
                let fonts = value(b"Resources").as_dict().unwrap().get(b"Font").unwrap();
                let font = fonts.as_dict().unwrap().get(b"F1").unwrap();
                assert!(
                    doc.get_dictionary(font.as_reference().unwrap()).is_ok(),
                    "{path}: {text}"
                );
            }
        }
    }

    /// Opens the outputs in pdfium and checks the text and the orientation.
    /// Run with REVAULT_PDFIUM_PATH=<libpdfium> cargo test -- --ignored
    #[test]
    #[ignore = "needs pdfium"]
    fn pages_that_inherit_render_in_pdfium() {
        use base64::Engine;
        let lib_path = std::env::var("REVAULT_PDFIUM_PATH").expect("set REVAULT_PDFIUM_PATH");
        let lib_dir = Path::new(&lib_path).parent().unwrap();
        let dir = tempfile::tempdir().unwrap();
        for (path, expected) in inheriting_outputs(dir.path()) {
            let texts = crate::pdf::render::page_texts(lib_dir, &path).unwrap();
            let thumbs = crate::pdf::render::page_thumbnails(
                lib_dir,
                &path,
                crate::pdf::render::PageSelection::All,
            )
            .unwrap();
            assert_eq!(texts.len(), expected.len(), "{path}");
            for ((found, thumb), (text, rotate)) in texts.iter().zip(&thumbs).zip(expected) {
                assert_eq!(found.trim(), text, "{path}");
                let jpeg = thumb.strip_prefix("data:image/jpeg;base64,").unwrap();
                let jpeg = base64::engine::general_purpose::STANDARD.decode(jpeg);
                let img = image::load_from_memory(&jpeg.unwrap()).unwrap().to_luma8();
                assert_eq!(img.height() > img.width(), rotate == 90, "{path}: {text}");
                let ink = img.pixels().any(|p| p.0[0] < 100);
                assert!(ink, "{path}: {text} is blank");
            }
        }
    }

    #[test]
    fn split_names_every_page_right_even_one_listed_twice() {
        // More than two blocks of pages.
        let mut doc = multi_page_pdf(130);
        let pages: Vec<_> = doc.get_pages().into_values().collect();
        for (n, id) in pages.iter().enumerate() {
            let content = format!("BT (PAGE-{}) Tj ET", n + 1).into_bytes();
            let content_id = doc.add_object(Stream::new(dictionary! {}, content));
            doc.get_dictionary_mut(*id)
                .unwrap()
                .set("Contents", content_id);
        }
        let root_id = doc.catalog().unwrap().get(b"Pages").unwrap();
        let root_id = root_id.as_reference().unwrap();
        let mut order: Vec<usize> = (1..=130).collect();
        order[2] = 1;
        let kids: Vec<Object> = order.iter().map(|n| pages[n - 1].into()).collect();
        doc.get_dictionary_mut(root_id).unwrap().set("Kids", kids);
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("doc.pdf");
        fs::write(&input, save_doc(&mut doc)).unwrap();

        let outputs = split_pdf(input.to_str().unwrap(), SplitMode::EachPage, None).unwrap();

        assert_eq!(outputs.len(), 130);
        for ((output, page), n) in outputs.iter().zip(order).zip(1..) {
            assert!(output.ends_with(&format!("_page_{n}.pdf")), "{output}");
            let doc = Document::load(output).unwrap();
            let ids: Vec<_> = doc.get_pages().into_values().collect();
            assert_eq!(ids.len(), 1, "{output}");
            let content = format!("BT (PAGE-{page}) Tj ET");
            assert!(doc.get_page_content(ids[0]).starts_with(content.as_bytes()));
        }
    }

    #[test]
    fn a_failed_split_leaves_only_the_files_that_were_there() {
        let dir = tempfile::tempdir().unwrap();
        // The longest stem that fits page 2's name in the 255 a file name may
        // have. That name is taken, and "_page_2_2" no longer fits.
        let stem = "x".repeat(255 - "_page_2.pdf".len());
        let input = dir.path().join(format!("{stem}.pdf"));
        fs::write(&input, save_doc(&mut multi_page_pdf(3))).unwrap();
        let taken = dir.path().join(format!("{stem}_page_2.pdf"));
        fs::write(&taken, b"existing").unwrap();

        split_pdf(input.to_str().unwrap(), SplitMode::EachPage, None).unwrap_err();

        assert!(!dir.path().join(format!("{stem}_page_1.pdf")).exists());
        assert_eq!(fs::read(&taken).unwrap(), b"existing");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn split_no_clobber_when_output_exists() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("doc.pdf");
        fs::write(&input, save_doc(&mut multi_page_pdf(4))).unwrap();
        // Pre-occupy the name split_pdf would naturally pick for pages 1-2.
        fs::write(dir.path().join("doc_pages_1-2.pdf"), b"existing").unwrap();

        let outputs = split_pdf(
            input.to_str().unwrap(),
            SplitMode::Range { start: 1, end: 2 },
            None,
        )
        .unwrap();

        assert_ne!(
            outputs[0],
            dir.path().join("doc_pages_1-2.pdf").to_str().unwrap()
        );
    }
}
