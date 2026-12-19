//! Scanned PDF → searchable PDF: OCR each page image and lay an invisible
//! text layer (render mode 3) over it, so the page looks the same but its
//! text can be selected, copied and searched. The original page content is
//! never re-encoded.
//!
//! The layer uses a glyphless font, as Tesseract and OCRmyPDF do: a Type0 /
//! Identity-H font whose every CID draws the same empty glyph of Occulta
//! (OCRmyPDF's glyphless font, Apache-2.0), with a ToUnicode CMap mapping
//! each CID to the UTF-16 code unit of the same value. Any script in the
//! Basic Multilingual Plane searches and copies without per-language fonts.

use crate::ocr::{Engine, Line};
use crate::pdf::render::{render_for_ocr, OcrPage, RasterizeProgress};
use crate::pdf::sign::{draw_xobject, page_geometry, PageGeometry};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

static OCCULTA: &[u8] = include_bytes!("Occulta.ttf");
/// Occulta's glyph 1: blank, 500 units wide.
const BLANK_GLYPH: u8 = 1;
/// Glyph advance as a fraction of the font size (500 / 1000 units).
const ADVANCE: f32 = 0.5;
/// Page raster resolution: 300 DPI is what OCR engines are tuned for.
const OCR_DPI: u32 = 300;

#[derive(Debug, Clone, Serialize)]
pub struct SearchableResult {
    pub output_path: String,
    pub output_size: u64,
    pub page_count: u32,
    /// Pages that got a text layer; the rest already had text.
    pub ocr_pages: u32,
}

/// Writes `{stem}_searchable.pdf` (never overwriting) next to the input or in
/// `output_dir`. `progress` reports pages done out of the total.
pub fn make_searchable(
    lib_dir: &Path,
    models_dir: &Path,
    input: &str,
    output_dir: Option<&str>,
    cancelled: &AtomicBool,
    progress: impl Fn(RasterizeProgress),
) -> Result<SearchableResult, crate::Error> {
    crate::paths::validate_input_path(input, false)?;
    crate::image::io::checked_size(input).map_err(|e| e.to_string())?;
    let mut doc = Document::load(input).map_err(|e| format!("Cannot open PDF: {e}"))?;
    if doc.is_encrypted() || doc.was_encrypted() {
        return Err("This PDF is password-protected — unlock it first".into());
    }
    let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let engine = Engine::load(models_dir)?;

    // pdfium renders on its own thread while this one runs OCR; the bounded
    // channel keeps a single page raster waiting at a time.
    let (tx, rx) = mpsc::sync_channel::<OcrPage>(1);
    let total = page_ids.len() as u32;
    let mut layers: Vec<(ObjectId, (u32, u32), Vec<Line>)> = Vec::new();
    let rendered = std::thread::scope(|s| {
        let renderer = s.spawn(|| render_for_ocr(lib_dir, input, OCR_DPI, page_ids.len(), tx));
        let ocr = (|| {
            for (i, page) in rx.iter().enumerate() {
                if cancelled.load(Ordering::SeqCst) {
                    return Err(crate::Error::Cancelled);
                }
                if let (Some(img), Some(&page_id)) = (page, page_ids.get(i)) {
                    let lines = crate::image::budget::with_decode_budget(|| {
                        crate::image::budget::reserve(img.width() as u64 * img.height() as u64);
                        engine.recognize(&img, cancelled)
                    })?;
                    layers.push((page_id, img.dimensions(), lines));
                }
                progress(RasterizeProgress {
                    current: i as u32 + 1,
                    total,
                });
            }
            Ok(())
        })();
        drop(rx); // unblocks the renderer if OCR stopped early
        let rendered = renderer
            .join()
            .unwrap_or_else(|_| Err("PDF render thread panicked".into()));
        ocr.and(rendered)
    });
    rendered?;
    if layers.is_empty() {
        return Err("Every page of this PDF already has selectable text".into());
    }

    let font = add_glyphless_font(&mut doc).map_err(|e| e.to_string())?;
    let ocr_pages = layers.len() as u32;
    for (page_id, size, lines) in layers {
        add_text_layer(&mut doc, page_id, font, size, &lines).map_err(|e| e.to_string())?;
    }

    let input_path = Path::new(input);
    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let dir = crate::paths::resolve_output_dir(
        output_dir,
        input_path.parent().unwrap_or(Path::new(".")),
    )?;
    let output = crate::paths::first_available_path(
        &dir.join(format!("{stem}_searchable.pdf")),
        &mut HashSet::new(),
    );
    let mut buffer = Vec::new();
    doc.save_to(&mut buffer).map_err(|e| e.to_string())?;
    std::fs::write(&output, &buffer).map_err(|e| format!("Could not write the PDF: {e}"))?;
    Ok(SearchableResult {
        output_path: output.to_string_lossy().into_owned(),
        output_size: buffer.len() as u64,
        page_count: total,
        ocr_pages,
    })
}

/// Adds the Type0 glyphless font and returns its object id.
fn add_glyphless_font(doc: &mut Document) -> Result<ObjectId, lopdf::Error> {
    let mut file = Stream::new(
        dictionary! { "Length1" => OCCULTA.len() as i64 },
        OCCULTA.to_vec(),
    );
    file.compress()?;
    let file_id = doc.add_object(file);
    let descriptor_id = doc.add_object(dictionary! {
        "Type" => "FontDescriptor",
        "FontName" => "Occulta",
        "Flags" => 4,
        "FontBBox" => vec![0.into(), 0.into(), 1000.into(), 1000.into()],
        "ItalicAngle" => 0,
        "Ascent" => 1000,
        "Descent" => 0,
        "CapHeight" => 1000,
        "StemV" => 80,
        "FontFile2" => file_id,
    });
    // Every 2-byte CID draws the blank glyph.
    let mut gid_map = Stream::new(dictionary! {}, [0, BLANK_GLYPH].repeat(65536));
    gid_map.compress()?;
    let gid_map_id = doc.add_object(gid_map);
    let cid_font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "CIDFontType2",
        "BaseFont" => "Occulta",
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"),
            "Supplement" => 0,
        },
        "FontDescriptor" => descriptor_id,
        "DW" => (ADVANCE * 1000.0) as i64,
        "CIDToGIDMap" => gid_map_id,
    });
    let mut to_unicode = Stream::new(dictionary! {}, to_unicode_cmap().into_bytes());
    to_unicode.compress()?;
    let to_unicode_id = doc.add_object(to_unicode);
    Ok(doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type0",
        "BaseFont" => "Occulta",
        "Encoding" => "Identity-H",
        "DescendantFonts" => vec![cid_font_id.into()],
        "ToUnicode" => to_unicode_id,
    }))
}

/// Identity CID → UTF-16 map for the whole 2-byte range. A bfrange may only
/// vary its last byte and a block holds at most 100 ranges (ISO 32000-1, 9.10.3).
fn to_unicode_cmap() -> String {
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let highs: Vec<u32> = (0..=0xFF).collect();
    for block in highs.chunks(100) {
        cmap.push_str(&format!("{} beginbfrange\n", block.len()));
        for hi in block {
            cmap.push_str(&format!("<{hi:02X}00> <{hi:02X}FF> <{hi:02X}00>\n"));
        }
        cmap.push_str("endbfrange\n");
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    cmap
}

/// Puts the invisible text of `lines` (found on a `raster` pixel image of the
/// page as displayed) in a Form XObject drawn over the page.
fn add_text_layer(
    doc: &mut Document,
    page_id: ObjectId,
    font: ObjectId,
    raster: (u32, u32),
    lines: &[Line],
) -> Result<(), Box<dyn std::error::Error>> {
    let geometry = page_geometry(doc, page_id)?;
    let content = text_layer_content(&geometry, raster, lines);
    let mut form = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "BBox" => geometry.bbox().iter().map(|&v| v.into()).collect::<Vec<Object>>(),
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        },
        content.into_bytes(),
    );
    form.compress()?;
    let form_id = doc.add_object(form);
    // Unique per object id, like signatures, so re-running OCR on an
    // output never repoints an earlier layer.
    let name = format!("RvOcr{}", form_id.0);
    doc.add_xobject(page_id, name.as_bytes(), form_id)?;
    draw_xobject(doc, page_id, &name, "1 0 0 1 0 0")
}

/// `BT … ET` drawing each line in render mode 3 (invisible), stretched so
/// its glyph advances span the line's box on the page.
fn text_layer_content(g: &PageGeometry, (rw, rh): (u32, u32), lines: &[Line]) -> String {
    let (dw, dh) = g.displayed();
    let [ra, rb, rc, rd, re, rf] = g.displayed_to_user();
    // Raster pixel (origin top-left, y down) → user space.
    let to_user = |[px, py]: [f32; 2]| {
        let (x, y) = (px * dw / rw as f32, dh - py * dh / rh as f32);
        [x * ra + y * rc + re, x * rb + y * rd + rf]
    };
    let mut out = String::from("BT\n3 Tr\n/F1 1 Tf\n");
    for line in lines {
        // shortcut: characters outside the BMP (emoji, rare CJK) are left out
        // of the layer; upgrade to surrogate-pair CIDs if users need them.
        let hex: String = line
            .text
            .chars()
            .filter_map(|c| u16::try_from(c as u32).ok())
            .map(|u| format!("{u:04X}"))
            .collect();
        let chars = hex.len() / 4;
        if chars == 0 {
            continue;
        }
        let [tl, tr, _, bl] = line.quad.map(to_user);
        let (ux, uy) = (tr[0] - tl[0], tr[1] - tl[1]);
        let (vx, vy) = (tl[0] - bl[0], tl[1] - bl[1]);
        // Text space x spans `chars * ADVANCE` units: stretch it to the box width.
        let sx = 1.0 / (chars as f32 * ADVANCE);
        out.push_str(&format!(
            "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} Tm <{hex}> Tj\n",
            ux * sx,
            uy * sx,
            vx,
            vy,
            bl[0],
            bl[1]
        ));
    }
    out.push_str("ET\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(doc: &Document) -> PageGeometry {
        page_geometry(doc, *doc.get_pages().get(&1).unwrap()).unwrap()
    }

    fn one_page(rotate: i64) -> Document {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 100.into()],
            "Rotate" => rotate,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
            }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        doc
    }

    fn line(text: &str, quad: [[f32; 2]; 4]) -> Line {
        Line {
            text: text.into(),
            quad,
        }
    }

    #[test]
    fn layer_maps_raster_boxes_to_user_space() {
        // 200x100 pt page rendered at 400x200 px: 2 px per point, y flipped.
        let g = geometry(&one_page(0));
        let quad = [[20.0, 40.0], [120.0, 40.0], [120.0, 60.0], [20.0, 60.0]];
        let content = text_layer_content(&g, (400, 200), &[line("Año €", quad)]);
        // 5 chars span 2.5 text units; box is 50 pt wide, 10 pt tall, with its
        // bottom-left corner at (10, 70).
        assert!(content.contains("3 Tr"));
        assert!(
            content
                .contains("20.000 0.000 0.000 10.000 10.000 70.000 Tm <004100F1006F002020AC> Tj"),
            "{content}"
        );
    }

    #[test]
    fn layer_follows_page_rotation() {
        // /Rotate 90: displayed 100x200, displayed (x, y) → user (200 - y, x).
        let g = geometry(&one_page(90));
        let quad = [[0.0, 0.0], [100.0, 0.0], [100.0, 10.0], [0.0, 10.0]];
        let content = text_layer_content(&g, (100, 200), &[line("ab", quad)]);
        // Text runs along user +y (down the unrotated page), up is user -x.
        assert!(
            content.contains("0.000 100.000 -10.000 0.000 10.000 0.000 Tm"),
            "{content}"
        );
    }

    #[test]
    fn non_bmp_characters_are_dropped_and_empty_lines_skipped() {
        let g = geometry(&one_page(0));
        let quad = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let content = text_layer_content(&g, (200, 100), &[line("😀", quad), line("a😀", quad)]);
        assert_eq!(content.matches(" Tj").count(), 1);
        assert!(content.contains("<0061> Tj"));
    }

    #[test]
    fn cmap_blocks_stay_within_the_spec_limit() {
        let cmap = to_unicode_cmap();
        assert_eq!(cmap.matches("beginbfrange").count(), 3);
        assert!(cmap.contains("100 beginbfrange") && cmap.contains("56 beginbfrange"));
        assert!(cmap.contains("<FF00> <FFFF> <FF00>"));
    }

    #[test]
    fn text_layer_is_added_without_touching_the_original_content() {
        let mut doc = one_page(0);
        let page_id = *doc.get_pages().get(&1).unwrap();
        let original = doc.add_object(Stream::new(dictionary! {}, b"0 0 m 10 10 l S".to_vec()));
        doc.get_dictionary_mut(page_id)
            .unwrap()
            .set("Contents", original);
        let font = add_glyphless_font(&mut doc).unwrap();
        let quad = [[0.0, 0.0], [50.0, 0.0], [50.0, 10.0], [0.0, 10.0]];
        add_text_layer(&mut doc, page_id, font, (200, 100), &[line("hi", quad)]).unwrap();
        let contents = doc.get_page_contents(page_id);
        assert_eq!(contents.len(), 3);
        assert_eq!(contents[1], original);
        let mut buf = Vec::new();
        doc.save_to(&mut buf).unwrap();
        assert!(Document::load_mem(&buf).is_ok());
    }

    /// Real scan → searchable PDF through pdfium and the models; the text
    /// layer must come back out of pdfium's own text extraction. Run with
    ///   REVAULT_PDFIUM_PATH=resources/pdfium/libpdfium.dylib \
    ///   REVAULT_OCR_MODELS=<pp-ocrv6-small dir> cargo test -- --ignored
    #[test]
    #[ignore = "needs the pdfium library and the OCR models"]
    fn scanned_pdf_becomes_searchable() {
        let lib = std::env::var("REVAULT_PDFIUM_PATH").expect("set REVAULT_PDFIUM_PATH");
        let lib_dir = Path::new(&lib).parent().unwrap().to_path_buf();
        let models = std::env::var("REVAULT_OCR_MODELS").expect("set REVAULT_OCR_MODELS");
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let dir = tempfile::tempdir().unwrap();
        let scan = dir.path().join("scan.jpg");
        std::fs::copy(fixtures.join("ocr_page.jpg"), &scan).unwrap();
        let pdf = crate::pdf::from_images::images_to_pdf(
            &[scan.to_string_lossy().into_owned()],
            None,
            crate::pdf::from_images::ImagesToPdfOptions {
                page_size: crate::pdf::from_images::PageSize::A4,
                margin: crate::pdf::from_images::PageMargin::Small,
            },
        )
        .unwrap()
        .output_path;
        assert_eq!(
            crate::pdf::render::page_texts(&lib_dir, &pdf).unwrap()[0].trim(),
            ""
        );

        let t = std::time::Instant::now();
        let result = make_searchable(
            &lib_dir,
            Path::new(&models),
            &pdf,
            None,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        eprintln!("searchable PDF in {:?}", t.elapsed());
        assert_eq!((result.page_count, result.ocr_pages), (1, 1));
        assert!(result.output_path.ends_with("_searchable.pdf"));

        let text = crate::pdf::render::page_texts(&lib_dir, &result.output_path).unwrap();
        let expected = std::fs::read_to_string(fixtures.join("ocr_page.txt")).unwrap();
        let rate = crate::ocr::tests::cer(&expected, &text[0]);
        assert!(rate <= 0.01, "CER {rate}:\n{}", text[0]);
        assert!(text[0].contains("Pañuelo"), "{}", text[0]);

        if let Ok(out) = std::process::Command::new("qpdf")
            .args(["--check", &result.output_path])
            .output()
        {
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
        }

        // Its pages now have text, so a second pass has nothing to do.
        let again = make_searchable(
            &lib_dir,
            Path::new(&models),
            &result.output_path,
            None,
            &AtomicBool::new(false),
            |_| {},
        );
        assert!(matches!(again, Err(crate::Error::Failed(m)) if m.contains("already has")));
    }
}
