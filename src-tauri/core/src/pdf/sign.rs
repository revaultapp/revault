//! Visual signature: stamps an image of a handwritten signature onto one page.
//! It is a picture on the page, not a certified (PKI) digital signature.
//! The signature image is only held in memory: never written, cached or logged.

use crate::image::io::{
    check_decode_budget, checked_size, decode_limits, open_image, MAX_FILE_SIZE,
};
use base64::Engine;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::Deserialize;
use std::collections::HashSet;
use std::error::Error;
use std::path::Path;

#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum SignatureImage {
    /// Base64 PNG from the in-app drawing pad.
    Drawn { png: String },
    /// An image file the user picked; `remove_white` keys out paper white.
    Imported { path: String, remove_white: bool },
}

/// Where the signature goes, in fractions of the page as displayed (/Rotate
/// and CropBox applied, origin top-left), which is what the preview shows.
/// `x`/`y` are the signature's top-left corner, `width` its share of the page
/// width; the height follows the image's aspect ratio.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Placement {
    pub page: u32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
}

/// Larger signatures are scaled down: plenty for print, bounded PDF growth.
const MAX_SIGNATURE_SIDE: u32 = 2000;
/// Channel floor above which an imported pixel counts as paper white.
const WHITE_THRESHOLD: u8 = 235;

fn decode_signature(sig: &SignatureImage) -> Result<image::RgbaImage, Box<dyn Error>> {
    let img = match sig {
        SignatureImage::Drawn { png } => {
            let bytes = base64::engine::general_purpose::STANDARD.decode(png)?;
            if bytes.len() as u64 > MAX_FILE_SIZE {
                return Err("signature image exceeds 100 MB limit".into());
            }
            let mut reader =
                ImageReader::with_format(std::io::Cursor::new(bytes), ImageFormat::Png);
            reader.limits(decode_limits());
            let decoder = reader.into_decoder()?;
            let (w, h) = decoder.dimensions();
            check_decode_budget(w, h)?;
            DynamicImage::from_decoder(decoder)?
        }
        SignatureImage::Imported { path, .. } => {
            crate::paths::validate_input_path(path, false)?;
            checked_size(path)?;
            open_image(path)?
        }
    };
    let img = if img.width().max(img.height()) > MAX_SIGNATURE_SIDE {
        img.resize(
            MAX_SIGNATURE_SIDE,
            MAX_SIGNATURE_SIDE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };
    let mut rgba = img.into_rgba8();
    if matches!(
        sig,
        SignatureImage::Imported {
            remove_white: true,
            ..
        }
    ) {
        for p in rgba.pixels_mut() {
            if p[0].min(p[1]).min(p[2]) >= WHITE_THRESHOLD {
                p[3] = 0;
            }
        }
    }
    Ok(rgba)
}

/// RGB image XObject with the alpha channel as its /SMask.
fn add_image(doc: &mut Document, rgba: &image::RgbaImage) -> Result<ObjectId, Box<dyn Error>> {
    let (w, h) = rgba.dimensions();
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    let mut alpha = Vec::with_capacity(rgba.len() / 4);
    for p in rgba.pixels() {
        rgb.extend_from_slice(&p.0[..3]);
        alpha.push(p[3]);
    }
    let image_dict = |color_space: &str| {
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => w as i64,
            "Height" => h as i64,
            "ColorSpace" => color_space,
            "BitsPerComponent" => 8,
        }
    };
    let mut smask = Stream::new(image_dict("DeviceGray"), alpha);
    smask.compress()?;
    let smask_id = doc.add_object(smask);
    let mut image = Stream::new(image_dict("DeviceRGB"), rgb);
    image.dict.set("SMask", smask_id);
    image.compress()?;
    Ok(doc.add_object(image))
}

/// The page's visible box in user space and its normalized /Rotate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PageGeometry {
    llx: f32,
    lly: f32,
    w: f32,
    h: f32,
    rotate: i64,
}

impl PageGeometry {
    /// Width and height of the page as displayed (/Rotate applied).
    pub(crate) fn displayed(&self) -> (f32, f32) {
        if self.rotate % 180 == 0 {
            (self.w, self.h)
        } else {
            (self.h, self.w)
        }
    }

    /// Matrix from displayed space (origin lower-left, y up) to user space,
    /// undoing the clockwise /Rotate.
    pub(crate) fn displayed_to_user(&self) -> [f32; 6] {
        let g = self;
        match g.rotate {
            90 => [0.0, 1.0, -1.0, 0.0, g.llx + g.w, g.lly],
            180 => [-1.0, 0.0, 0.0, -1.0, g.llx + g.w, g.lly + g.h],
            270 => [0.0, -1.0, 1.0, 0.0, g.llx, g.lly + g.h],
            _ => [1.0, 0.0, 0.0, 1.0, g.llx, g.lly],
        }
    }

    /// The visible box in user space, as a PDF rectangle.
    pub(crate) fn bbox(&self) -> [f32; 4] {
        [self.llx, self.lly, self.llx + self.w, self.lly + self.h]
    }
}

/// MediaBox, CropBox and Rotate are inheritable from the page tree.
fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut node = page;
    // Depth cap: a crafted /Parent cycle must not loop forever.
    for _ in 0..64 {
        if let Ok(value) = node.get(key) {
            return doc.dereference(value).ok().map(|(_, o)| o);
        }
        node = doc
            .get_dictionary(node.get(b"Parent").ok()?.as_reference().ok()?)
            .ok()?;
    }
    None
}

fn rect(doc: &Document, obj: Option<&Object>) -> Option<[f32; 4]> {
    let arr = obj?.as_array().ok()?;
    if arr.len() != 4 {
        return None;
    }
    let mut v = [0f32; 4];
    for (slot, o) in v.iter_mut().zip(arr) {
        *slot = doc.dereference(o).ok()?.1.as_float().ok()?;
    }
    Some([
        v[0].min(v[2]),
        v[1].min(v[3]),
        v[0].max(v[2]),
        v[1].max(v[3]),
    ])
}

pub(crate) fn page_geometry(
    doc: &Document,
    page_id: ObjectId,
) -> Result<PageGeometry, Box<dyn Error>> {
    let page = doc.get_dictionary(page_id)?;
    // Default to US Letter, as readers do for a page with no MediaBox.
    let media = rect(doc, inherited(doc, page, b"MediaBox")).unwrap_or([0.0, 0.0, 612.0, 792.0]);
    // The visible area is CropBox clipped to MediaBox (ISO 32000-1, 14.11.2).
    let visible = rect(doc, inherited(doc, page, b"CropBox"))
        .map(|c| {
            [
                c[0].max(media[0]),
                c[1].max(media[1]),
                c[2].min(media[2]),
                c[3].min(media[3]),
            ]
        })
        .filter(|c| c[2] > c[0] && c[3] > c[1])
        .unwrap_or(media);
    let rotate = inherited(doc, page, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .map(|r| r.rem_euclid(360))
        .filter(|r| r % 90 == 0)
        .unwrap_or(0);
    Ok(PageGeometry {
        llx: visible[0],
        lly: visible[1],
        w: visible[2] - visible[0],
        h: visible[3] - visible[1],
        rotate,
    })
}

/// Matrix taking the image's unit square to user space, so the signature
/// lands upright at `p` on the page as displayed. `aspect` is height/width.
fn image_matrix(g: &PageGeometry, p: &Placement, aspect: f32) -> [f32; 6] {
    let (dw, dh) = g.displayed();
    let w = p.width * dw;
    let h = w * aspect;
    // Lower-left corner in displayed space with y up.
    let (x, y) = (p.x * dw, dh - p.y * dh - h);
    let [ra, rb, rc, rd, re, rf] = g.displayed_to_user();
    [
        w * ra,
        w * rb,
        h * rc,
        h * rd,
        x * ra + y * rc + re,
        x * rb + y * rd + rf,
    ]
}

/// Draws XObject `name` (already in the page's resources) over the page with
/// matrix `cm`. The untouched original streams are wrapped in q/Q first, so a
/// CTM they leave behind cannot move or skew it.
pub(crate) fn draw_xobject(
    doc: &mut Document,
    page_id: ObjectId,
    name: &str,
    cm: &str,
) -> Result<(), Box<dyn Error>> {
    let stamp = format!("\nQ\nq\n{cm} cm\n/{name} Do\nQ\n");
    let open_id = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let stamp_id = doc.add_object(Stream::new(Dictionary::new(), stamp.into_bytes()));
    let mut contents: Vec<Object> = doc
        .get_page_contents(page_id)
        .into_iter()
        .map(Object::Reference)
        .collect();
    contents.insert(0, open_id.into());
    contents.push(stamp_id.into());
    doc.get_dictionary_mut(page_id)?.set("Contents", contents);
    Ok(())
}

fn validate_placement(p: &Placement) -> Result<(), String> {
    let in_unit = |v: f32| (0.0..=1.0).contains(&v);
    if !(in_unit(p.x) && in_unit(p.y) && in_unit(p.width) && p.width > 0.0) {
        return Err("signature position is outside the page".to_string());
    }
    Ok(())
}

/// PNG data URL of an imported signature exactly as it will be stamped
/// (alpha and white removal applied), scaled down for the on-page preview.
pub fn imported_preview(path: &str, remove_white: bool) -> Result<String, Box<dyn Error>> {
    let sig = SignatureImage::Imported {
        path: path.to_string(),
        remove_white,
    };
    let small = DynamicImage::ImageRgba8(decode_signature(&sig)?).thumbnail(512, 512);
    let mut png = Vec::new();
    small.write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(png);
    Ok(format!("data:image/png;base64,{b64}"))
}

/// Writes `{stem}_signed.pdf` (never overwriting) and returns its path.
pub fn sign_pdf(
    input: &str,
    signature: &SignatureImage,
    placement: Placement,
    output_dir: Option<&str>,
) -> Result<String, Box<dyn Error>> {
    crate::paths::validate_input_path(input, false)?;
    checked_size(input)?;
    validate_placement(&placement)?;
    let mut doc = Document::load(input)?;
    if doc.is_encrypted() || doc.was_encrypted() {
        return Err("This PDF is password-protected — unlock it before signing".into());
    }
    let pages = doc.get_pages();
    let page_id = *pages.get(&placement.page).ok_or_else(|| {
        format!(
            "page {} out of bounds (document has {} pages)",
            placement.page,
            pages.len()
        )
    })?;
    let geometry = page_geometry(&doc, page_id)?;

    let rgba = decode_signature(signature)?;
    let aspect = rgba.height() as f32 / rgba.width() as f32;
    let image_id = add_image(&mut doc, &rgba)?;
    drop(rgba);
    // Unique per object id: re-signing a signed file, or pages sharing one
    // Resources dictionary, must not repoint an earlier signature.
    let name = format!("RvSig{}", image_id.0);
    doc.add_xobject(page_id, name.as_bytes(), image_id)?;

    let m = image_matrix(&geometry, &placement, aspect).map(|v| format!("{v:.4}"));
    draw_xobject(&mut doc, page_id, &name, &m.join(" "))?;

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
        &dir.join(format!("{stem}_signed.pdf")),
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

    fn fixture() -> String {
        format!(
            "{}/tests/fixtures/three_pages.pdf",
            env!("CARGO_MANIFEST_DIR")
        )
    }

    fn drawn(img: &image::RgbaImage) -> SignatureImage {
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        SignatureImage::Drawn {
            png: base64::engine::general_purpose::STANDARD.encode(png),
        }
    }

    /// Quadrants: top-left red, top-right blue, bottom-left transparent,
    /// bottom-right green, so a misplaced, rotated or mirrored stamp shows.
    fn quadrants() -> image::RgbaImage {
        image::RgbaImage::from_fn(100, 50, |x, y| match (x < 50, y < 25) {
            (true, true) => image::Rgba([255, 0, 0, 255]),
            (false, true) => image::Rgba([0, 0, 255, 255]),
            (true, false) => image::Rgba([0, 0, 0, 0]),
            (false, false) => image::Rgba([0, 255, 0, 255]),
        })
    }

    /// The fixture with page 2 rotated and cropped off-origin.
    fn rotated_cropped_fixture(dir: &Path, rotate: i64) -> String {
        let mut doc = Document::load(fixture()).unwrap();
        let page2 = doc.get_pages()[&2];
        let page = doc.get_dictionary_mut(page2).unwrap();
        page.set("Rotate", rotate);
        page.set(
            "CropBox",
            vec![40.into(), 30.into(), 260.into(), 190.into()],
        );
        let out = dir.join(format!("rot{rotate}.pdf"));
        doc.save(&out).unwrap();
        out.to_str().unwrap().to_string()
    }

    fn apply(m: &[f32; 6], x: f32, y: f32) -> (f32, f32) {
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }

    #[test]
    fn image_matrix_lands_upright_for_every_rotation() {
        // Box 300x200 at (10, 20); signature at display (0.25, 0.5), 0.2 wide, 2:1.
        let p = Placement {
            page: 1,
            x: 0.25,
            y: 0.5,
            width: 0.2,
        };
        for rotate in [0, 90, 180, 270] {
            let g = PageGeometry {
                llx: 10.0,
                lly: 20.0,
                w: 300.0,
                h: 200.0,
                rotate,
            };
            let (dw, dh) = if rotate % 180 == 0 {
                (300.0, 200.0)
            } else {
                (200.0, 300.0)
            };
            // Displayed point (y down) to user space, inverted by hand per rotation.
            let to_user = |dx: f32, dy: f32| {
                let (u, v) = match rotate {
                    0 => (dx, 200.0 - dy),
                    90 => (dy, dx),
                    180 => (300.0 - dx, dy),
                    _ => (300.0 - dy, 200.0 - dx),
                };
                (u + 10.0, v + 20.0)
            };
            let m = image_matrix(&g, &p, 0.5);
            let (x, y, w) = (0.25 * dw, 0.5 * dh, 0.2 * dw);
            let h = w * 0.5;
            for ((ux, uy), (dx, dy)) in [
                ((0.0, 1.0), (x, y)),         // image top-left
                ((1.0, 1.0), (x + w, y)),     // image top-right
                ((0.0, 0.0), (x, y + h)),     // image bottom-left
                ((1.0, 0.0), (x + w, y + h)), // image bottom-right
            ] {
                let got = apply(&m, ux, uy);
                let want = to_user(dx, dy);
                assert!(
                    (got.0 - want.0).abs() < 1e-3 && (got.1 - want.1).abs() < 1e-3,
                    "rotate {rotate}, corner {ux},{uy}: {got:?} != {want:?}"
                );
            }
        }
    }

    #[test]
    fn geometry_reads_inherited_rotate_and_clips_cropbox() {
        let mut doc = Document::load(fixture()).unwrap();
        let page1 = doc.get_pages()[&1];
        let parent = doc
            .get_dictionary(page1)
            .unwrap()
            .get(b"Parent")
            .unwrap()
            .as_reference()
            .unwrap();
        doc.get_dictionary_mut(parent).unwrap().set("Rotate", -90);
        doc.get_dictionary_mut(page1).unwrap().set(
            "CropBox",
            vec![(-50).into(), 30.into(), 260.into(), 900.into()],
        );
        let g = page_geometry(&doc, page1).unwrap();
        assert_eq!(
            g,
            PageGeometry {
                llx: 0.0,
                lly: 30.0,
                w: 260.0,
                h: 170.0,
                rotate: 270
            }
        );
    }

    #[test]
    fn signs_only_the_chosen_page_and_keeps_its_content() {
        let dir = tempfile::tempdir().unwrap();
        let p = Placement {
            page: 2,
            x: 0.5,
            y: 0.1,
            width: 0.3,
        };
        let out = sign_pdf(&fixture(), &drawn(&quadrants()), p, dir.path().to_str()).unwrap();
        assert!(out.ends_with("three_pages_signed.pdf"), "{out}");

        let before = Document::load(fixture()).unwrap();
        let after = Document::load(&out).unwrap();
        assert_eq!(after.get_pages().len(), 3);
        for n in [1, 3] {
            assert_eq!(
                after.get_page_content(after.get_pages()[&n]),
                before.get_page_content(before.get_pages()[&n]),
                "page {n} changed"
            );
        }
        let page2 = after.get_pages()[&2];
        let content = String::from_utf8_lossy(&after.get_page_content(page2)).into_owned();
        assert!(content.starts_with("q\n") && content.contains("RV-PAGE-2-MARKER"));
        let name = content
            .split('/')
            .next_back()
            .unwrap()
            .split(' ')
            .next()
            .unwrap();
        assert!(name.starts_with("RvSig"), "{content}");

        let (res, _) = after.get_page_resources(page2).unwrap();
        let xobjects = after.get_dict_in_dict(res.unwrap(), b"XObject").unwrap();
        let image_id = xobjects
            .get(name.as_bytes())
            .unwrap()
            .as_reference()
            .unwrap();
        let image = after.get_object(image_id).unwrap().as_stream().unwrap();
        assert_eq!(image.dict.get(b"Width").unwrap().as_i64().unwrap(), 100);
        let smask_id = image.dict.get(b"SMask").unwrap().as_reference().unwrap();
        let smask = after.get_object(smask_id).unwrap().as_stream().unwrap();
        let alpha = smask.decompressed_content().unwrap();
        assert_eq!((alpha[0], alpha[100 * 49]), (255, 0), "alpha lost");
    }

    #[test]
    fn never_overwrites_an_existing_output() {
        let dir = tempfile::tempdir().unwrap();
        let p = Placement {
            page: 1,
            x: 0.0,
            y: 0.0,
            width: 0.5,
        };
        let sig = drawn(&quadrants());
        let first = sign_pdf(&fixture(), &sig, p, dir.path().to_str()).unwrap();
        let second = sign_pdf(&fixture(), &sig, p, dir.path().to_str()).unwrap();
        assert_ne!(first, second);
        assert!(second.ends_with("three_pages_signed_2.pdf"));
    }

    #[test]
    fn imported_white_background_becomes_transparent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scan.jpg");
        image::RgbImage::from_fn(40, 20, |x, _| {
            if x < 20 {
                image::Rgb([250, 250, 250])
            } else {
                image::Rgb([20, 20, 60])
            }
        })
        .save(&path)
        .unwrap();
        let path = path.to_str().unwrap().to_string();
        for remove_white in [true, false] {
            let rgba = decode_signature(&SignatureImage::Imported {
                path: path.clone(),
                remove_white,
            })
            .unwrap();
            assert_eq!(rgba.get_pixel(5, 10)[3] == 0, remove_white);
            assert_eq!(rgba.get_pixel(35, 10)[3], 255);
        }
        let url = imported_preview(&path, true).unwrap();
        let png = base64::engine::general_purpose::STANDARD
            .decode(url.trim_start_matches("data:image/png;base64,"))
            .unwrap();
        let preview = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(
            preview.get_pixel(2, 2)[3],
            0,
            "preview must keep transparency"
        );
    }

    #[test]
    fn rejects_bad_input() {
        let sig = drawn(&quadrants());
        let ok = Placement {
            page: 1,
            x: 0.1,
            y: 0.1,
            width: 0.2,
        };
        let err = |p: Placement, s: &SignatureImage| {
            sign_pdf(&fixture(), s, p, None).unwrap_err().to_string()
        };
        assert!(err(Placement { page: 4, ..ok }, &sig).contains("out of bounds"));
        assert!(err(Placement { width: 0.0, ..ok }, &sig).contains("outside"));
        assert!(err(Placement { x: f32::NAN, ..ok }, &sig).contains("outside"));
        let not_png = SignatureImage::Drawn {
            png: "aGVsbG8=".into(),
        };
        assert!(sign_pdf(&fixture(), &not_png, ok, None).is_err());
    }

    /// Renders the signed output through pdfium and checks the stamped pixels.
    /// Run with REVAULT_PDFIUM_PATH=<libpdfium> cargo test -- --ignored
    #[test]
    #[ignore]
    fn stamped_pixels_land_where_placed() {
        let lib = std::env::var("REVAULT_PDFIUM_PATH").expect("set REVAULT_PDFIUM_PATH");
        let lib_dir = Path::new(&lib).parent().unwrap().to_path_buf();
        let dir = tempfile::tempdir().unwrap();
        // The same in-memory render the user places the signature on.
        let render = |path: String, page: u32| {
            let preview = crate::pdf::render::page_preview(&lib_dir, &path, page).unwrap();
            let b64 = preview.image.trim_start_matches("data:image/jpeg;base64,");
            let jpeg = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .unwrap();
            image::load_from_memory(&jpeg).unwrap().to_rgb8()
        };
        let sig = drawn(&quadrants());
        let p = Placement {
            page: 2,
            x: 0.3,
            y: 0.55,
            width: 0.4,
        };
        for (input, rotate) in [
            (fixture(), 0),
            (rotated_cropped_fixture(dir.path(), 90), 90),
            (rotated_cropped_fixture(dir.path(), 180), 180),
            (rotated_cropped_fixture(dir.path(), 270), 270),
        ] {
            let out = sign_pdf(&input, &sig, p, dir.path().to_str()).unwrap();
            for n in [1, 3] {
                assert_eq!(
                    render(input.clone(), n),
                    render(out.clone(), n),
                    "page {n} changed"
                );
            }
            let before = render(input.clone(), 2);
            let after = render(out, 2);
            let (w, h) = (after.width() as f32, after.height() as f32);
            let (sw, sh) = (0.4 * w, 0.4 * w * 0.5);
            let (x, y) = (0.3 * w, 0.55 * h);
            let at = |fx: f32, fy: f32| (x + fx * sw, y + fy * sh);
            let near = |px: &image::Rgb<u8>, want: [u8; 3]| {
                px.0.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 40)
            };
            for (fx, fy, want) in [
                (0.25, 0.25, [255, 0, 0]),
                (0.75, 0.25, [0, 0, 255]),
                (0.75, 0.75, [0, 255, 0]),
            ] {
                let (px, py) = at(fx, fy);
                let got = after.get_pixel(px as u32, py as u32);
                assert!(near(got, want), "rotate {rotate} at {fx},{fy}: {got:?}");
            }
            // Transparent quadrant shows the page underneath (JPEG noise aside).
            let (px, py) = at(0.25, 0.75);
            let under = before.get_pixel(px as u32, py as u32).0;
            assert!(
                near(after.get_pixel(px as u32, py as u32), under),
                "rotate {rotate}: transparency lost"
            );
        }
        // The preview the user clicks on shows the same displayed page:
        // the 220x160 CropBox turned upright, longest side at 1200 px.
        let rotated = rotated_cropped_fixture(dir.path(), 90);
        let preview = crate::pdf::render::page_preview(&lib_dir, &rotated, 2).unwrap();
        assert_eq!(preview.page_count, 3);
        let b64 = preview.image.trim_start_matches("data:image/jpeg;base64,");
        let jpeg = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .unwrap();
        let img = image::load_from_memory(&jpeg).unwrap();
        assert_eq!(img.height(), 1200);
        assert!(img.width().abs_diff(873) <= 1, "width {}", img.width());
    }
}
