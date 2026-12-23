//! On-device OCR: PP-OCRv6 small (text detection + recognition) run with the
//! pure-Rust `tract` engine. The models download on first use
//! (`tools::ocr_models`) and are hash-checked again on every load.
//!
//! Pre/post-processing follows PaddleOCR's pipeline as ported by RapidOCR and
//! oar-ocr (Apache-2.0) and the sonos/tract `ppocr` example (MIT OR
//! Apache-2.0): DB box extraction in `db.rs`, then a crop per box, a
//! height-48 recognition pass and greedy CTC decoding with the dictionary
//! from the recognition model's `inference.yml`.

mod db;

use crate::image::io::flatten_alpha_over;
use crate::tools::ocr_models;
use db::Quad;
use image::{DynamicImage, RgbImage};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tract_linalg::multithread::{multithread_tract_scope, Executor};
use tract_onnx::prelude::*;

/// One recognized text line and where it sits in the image (pixels).
#[derive(Debug, Clone)]
pub struct Line {
    pub text: String,
    pub quad: [[f32; 2]; 4],
}

type Plan = Arc<TypedRunnableModel>;

pub struct Engine {
    det: Model,
    rec: Model,
    /// Index 0 is the CTC blank; the dictionary follows, then a space.
    alphabet: Vec<String>,
}

/// Detector input: ImageNet mean/std over BGR channels (det `inference.yml`).
const DET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const DET_STD: [f32; 3] = [0.229, 0.224, 0.225];
/// Longest detector side. PaddleX allows 4000; past this, text on a page
/// raster is already large enough to find and the detector cost grows with
/// the area. Recognition always crops from the full-resolution image.
const DET_MAX_SIDE: u32 = 2048;
const REC_HEIGHT: usize = 48;
/// The narrowest recognition input PaddleOCR feeds (image_shape 3x48x320).
const REC_MIN_WIDTH: usize = 320;
/// Recognition widths are padded up to a multiple of this, so a page needs
/// a handful of optimized plans, not one per line length.
const REC_WIDTH_STEP: usize = 160;
/// The widest input the model's own TensorRT profile declares; a longer line
/// is squeezed to fit.
const REC_MAX_WIDTH: usize = 3200;
/// Optimized plans kept per model (recognition needs at most 19 widths).
const MAX_PLANS: usize = 24;
/// Lines decoded with a lower mean confidence are noise (texture, stamps).
const MIN_LINE_SCORE: f32 = 0.5;

impl Engine {
    /// Loads the installed models. Every file is checked against its pinned
    /// SHA-256 before tract parses a byte of it.
    pub fn load(models_dir: &Path) -> Result<Engine, String> {
        let [det, rec, dict] = ocr_models::read_verified(models_dir)?;
        let alphabet = parse_alphabet(&String::from_utf8_lossy(&dict))?;
        Ok(Engine {
            det: Model::parse(&det, "detection")?,
            rec: Model::parse(&rec, "recognition")?,
            alphabet,
        })
    }

    /// Text lines of `img`, in reading order (top to bottom, left to right).
    pub fn recognize(
        &self,
        img: &RgbImage,
        cancelled: &AtomicBool,
    ) -> Result<Vec<Line>, crate::Error> {
        let check = || {
            if cancelled.load(Ordering::SeqCst) {
                Err(crate::Error::Cancelled)
            } else {
                Ok(())
            }
        };
        // Before detection too: image_to_text may read a second time.
        check()?;
        let quads = self.detect(img)?;
        check()?;
        let decoded =
            crate::image::budget::par_map(quads, |quad| -> Result<Option<Line>, crate::Error> {
                check()?;
                let (data, width) = rec_input(img, &quad);
                let out = self.rec.run(&data, REC_HEIGHT, width)?;
                let (text, score) = ctc_decode(&out, &self.alphabet).map_err(fail)?;
                let text = text.trim().to_string();
                Ok((score >= MIN_LINE_SCORE && !text.is_empty()).then_some(Line { text, quad }))
            });
        let mut lines = Vec::new();
        for line in decoded {
            lines.extend(line?);
        }
        Ok(reading_order(lines))
    }

    fn detect(&self, img: &RgbImage) -> Result<Vec<Quad>, crate::Error> {
        let (w, h) = img.dimensions();
        let (dw, dh) = det_size(w, h);
        let plane = (dw * dh) as usize;
        let mut data = vec![0f32; 3 * plane];
        let (sx, sy) = (w as f32 / dw as f32, h as f32 / dh as f32);
        for y in 0..dh as usize {
            for x in 0..dw as usize {
                // cv2.resize INTER_LINEAR sampling (no antialiasing), as PaddleOCR.
                let px = bilinear(
                    img,
                    (x as f32 + 0.5) * sx - 0.5,
                    (y as f32 + 0.5) * sy - 0.5,
                );
                for c in 0..3 {
                    // Channel c of the BGR input is RGB channel 2 - c.
                    data[c * plane + y * dw as usize + x] =
                        (px[2 - c] / 255.0 - DET_MEAN[c]) / DET_STD[c];
                }
            }
        }
        // One detection pass per page: worth all cores (recognition is already parallel per line).
        let out = multithread_tract_scope(Executor::RayonGlobal, || {
            self.det.run(&data, dh as usize, dw as usize)
        })?;
        let shape = out.shape().to_vec();
        let pred = out
            .try_as_plain_ram()
            .and_then(|v| v.as_slice::<f32>().map(<[f32]>::to_vec))
            .map_err(fail)?;
        let (mh, mw) = (shape[shape.len() - 2], shape[shape.len() - 1]);
        Ok(db::boxes_from_map(
            &pred,
            mw,
            mh,
            (w as f32 / mw as f32, h as f32 / mh as f32),
            (w as f32, h as f32),
        ))
    }
}

fn fail(e: impl std::fmt::Display) -> crate::Error {
    crate::Error::Failed(format!("OCR failed: {e}"))
}

/// A parsed model plus one optimized plan per concrete input size: tract
/// cannot unify the detector's FPN shapes symbolically, so each size is
/// optimized once (as in the sonos/tract ppocr example) and reused. Page
/// rasters of one document share a size, and line widths are bucketed.
struct Model {
    graph: InferenceModel,
    plans: Mutex<HashMap<(usize, usize), Plan>>,
}

impl Model {
    fn parse(bytes: &[u8], what: &str) -> Result<Model, String> {
        let graph = tract_onnx::onnx()
            .with_ignore_value_info(true)
            .with_ignore_output_shapes(true)
            .model_for_read(&mut &bytes[..])
            .map_err(|e| format!("Could not load the OCR {what} model: {e}"))?;
        Ok(Model {
            graph,
            plans: Mutex::default(),
        })
    }

    fn run(&self, data: &[f32], h: usize, w: usize) -> Result<Tensor, crate::Error> {
        let plan = {
            let mut plans = self.plans.lock().map_err(fail)?;
            match plans.get(&(h, w)) {
                Some(plan) => plan.clone(),
                None => {
                    let plan = self
                        .graph
                        .clone()
                        .with_input_fact(0, f32::fact([1, 3, h, w]).into())
                        .and_then(|m| m.into_optimized())
                        .and_then(|m| m.into_runnable())
                        .map_err(fail)?;
                    // A PDF built from photos can have a new page size on
                    // every page; each plan holds its own packed weights.
                    if plans.len() >= MAX_PLANS {
                        plans.clear();
                    }
                    plans.insert((h, w), plan.clone());
                    plan
                }
            }
        };
        let input = Tensor::from_shape(&[1, 3, h, w], data).map_err(fail)?;
        let mut out = plan.run(tvec!(input.into())).map_err(fail)?;
        Ok(out.remove(0).into_tensor())
    }
}

/// PaddleOCR's `DetResizeForTest` (limit_type min 64), capped at
/// `DET_MAX_SIDE`, each side rounded to a multiple of 32.
fn det_size(w: u32, h: u32) -> (u32, u32) {
    let mut ratio = 1.0f32;
    if w.min(h) < 64 {
        ratio = 64.0 / w.min(h) as f32;
    }
    if (w.max(h) as f32 * ratio) > DET_MAX_SIDE as f32 {
        ratio = DET_MAX_SIDE as f32 / w.max(h) as f32;
    }
    let round = |v: u32| (((v as f32 * ratio / 32.0).round() as u32) * 32).max(32);
    (round(w), round(h))
}

/// Crop of `quad` resampled to height 48 (width keeps the aspect ratio, at
/// least 320 and padded with zeros like PaddleOCR), BGR, scaled to [-1, 1].
/// A box at least 1.5x taller than wide is read rotated, as PaddleOCR does.
fn rec_input(img: &RgbImage, quad: &Quad) -> (Vec<f32>, usize) {
    let dist = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let [mut p0, mut p1, mut p2, mut p3] = *quad;
    if dist(p0, p3) >= 1.5 * dist(p0, p1) {
        [p0, p1, p2, p3] = [p1, p2, p3, p0];
    }
    let crop_w = dist(p0, p1).max(dist(p3, p2)).max(1.0);
    let crop_h = dist(p0, p3).max(dist(p1, p2)).max(1.0);
    let target_w = ((REC_HEIGHT as f32 * crop_w / crop_h).ceil() as usize).clamp(1, REC_MAX_WIDTH);
    let width = target_w.max(REC_MIN_WIDTH).next_multiple_of(REC_WIDTH_STEP);
    let plane = REC_HEIGHT * width;
    let mut data = vec![0f32; 3 * plane];
    for y in 0..REC_HEIGHT {
        let fy = (y as f32 + 0.5) / REC_HEIGHT as f32;
        for x in 0..target_w {
            let fx = (x as f32 + 0.5) / target_w as f32;
            // The box is a rectangle, so the map is affine: p0 + fx*(p1-p0) + fy*(p3-p0).
            let sx = p0[0] + fx * (p1[0] - p0[0]) + fy * (p3[0] - p0[0]);
            let sy = p0[1] + fx * (p1[1] - p0[1]) + fy * (p3[1] - p0[1]);
            let px = bilinear(img, sx - 0.5, sy - 0.5);
            for c in 0..3 {
                data[c * plane + y * width + x] = px[2 - c] / 127.5 - 1.0;
            }
        }
    }
    (data, width)
}

fn bilinear(img: &RgbImage, x: f32, y: f32) -> [f32; 3] {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let (x0, y0) = (x.floor(), y.floor());
    let (dx, dy) = (x - x0, y - y0);
    let at = |xi: i64, yi: i64| {
        img.get_pixel(xi.clamp(0, w - 1) as u32, yi.clamp(0, h - 1) as u32)
            .0
    };
    let (x0, y0) = (x0 as i64, y0 as i64);
    let (a, b, c, d) = (
        at(x0, y0),
        at(x0 + 1, y0),
        at(x0, y0 + 1),
        at(x0 + 1, y0 + 1),
    );
    std::array::from_fn(|k| {
        let top = a[k] as f32 * (1.0 - dx) + b[k] as f32 * dx;
        let bottom = c[k] as f32 * (1.0 - dx) + d[k] as f32 * dx;
        top * (1.0 - dy) + bottom * dy
    })
}

/// Greedy CTC over a `[1, T, classes]` probability tensor: best class per
/// step, repeats collapsed, blanks dropped. The score is the mean probability
/// of the kept characters.
fn ctc_decode(probs: &Tensor, alphabet: &[String]) -> TractResult<(String, f32)> {
    let classes = *probs.shape().last().unwrap_or(&0);
    let view = probs.try_as_plain_ram()?;
    Ok(ctc_greedy(view.as_slice::<f32>()?, classes, alphabet))
}

fn ctc_greedy(probs: &[f32], classes: usize, alphabet: &[String]) -> (String, f32) {
    let (mut text, mut total, mut kept, mut prev) = (String::new(), 0.0f32, 0u32, usize::MAX);
    if classes == 0 {
        return (text, 0.0);
    }
    for step in probs.chunks_exact(classes) {
        let (best, p) =
            step.iter().enumerate().fold(
                (0, f32::MIN),
                |acc, (i, &p)| if p > acc.1 { (i, p) } else { acc },
            );
        if best != 0 && best != prev {
            if let Some(ch) = alphabet.get(best) {
                text.push_str(ch);
                total += p;
                kept += 1;
            }
        }
        prev = best;
    }
    let score = if kept == 0 { 0.0 } else { total / kept as f32 };
    (text, score)
}

/// The `character_dict` list of the recognition model's `inference.yml`, as
/// the CTC alphabet: blank first, a trailing space last (`use_space_char`).
/// Items are plain or single-quoted YAML scalars, one per line.
fn parse_alphabet(yml: &str) -> Result<Vec<String>, String> {
    let mut lines = yml
        .lines()
        .skip_while(|l| l.trim() != "character_dict:")
        .skip(1);
    let mut alphabet = vec![String::new()];
    for line in lines.by_ref() {
        let Some(item) = line.strip_prefix("  - ") else {
            break;
        };
        let item = match item.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
            Some(quoted) => quoted.replace("''", "'"),
            None => item.to_string(),
        };
        alphabet.push(item);
    }
    if alphabet.len() < 100 {
        return Err("The OCR dictionary is missing or damaged".to_string());
    }
    alphabet.push(" ".to_string());
    Ok(alphabet)
}

/// Sorts lines top to bottom; boxes whose vertical centers are within half a
/// line height count as one row and read left to right.
fn reading_order(mut lines: Vec<Line>) -> Vec<Line> {
    let top = |l: &Line| l.quad.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    let bottom = |l: &Line| l.quad.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
    let left = |l: &Line| l.quad.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
    lines.sort_by(|a, b| top(a).total_cmp(&top(b)));
    let mut rows: Vec<Vec<Line>> = Vec::new();
    for line in lines {
        let center = (top(&line) + bottom(&line)) / 2.0;
        match rows.last_mut() {
            Some(row)
                if {
                    let r = &row[0];
                    (center - (top(r) + bottom(r)) / 2.0).abs() < 0.5 * (bottom(r) - top(r))
                } =>
            {
                row.push(line)
            }
            _ => rows.push(vec![line]),
        }
    }
    rows.into_iter()
        .flat_map(|mut row| {
            row.sort_by(|a, b| left(a).total_cmp(&left(b)));
            row
        })
        .collect()
}

/// Reads a picture with clear pixels on white and on black and keeps the reading with more
/// characters: ink of the background's own shade vanishes, and no average of the picture
/// tells which shade the text has when a symbol or a photo sits beside it.
fn read_lines(
    img: DynamicImage,
    recognize: impl Fn(&RgbImage) -> Result<Vec<Line>, crate::Error>,
) -> Result<Vec<Line>, crate::Error> {
    if !img.color().has_alpha() {
        return recognize(&img.into_rgb8());
    }
    let rgba = img.into_rgba8();
    let on_white = recognize(&flatten_alpha_over(&rgba, 255))?;
    if rgba.pixels().all(|p| p[3] == 255) {
        return Ok(on_white);
    }
    let on_black = recognize(&flatten_alpha_over(&rgba, 0))?;
    let chars = |lines: &[Line]| lines.iter().map(|l| l.text.chars().count()).sum::<usize>();
    Ok(if chars(&on_black) > chars(&on_white) {
        on_black
    } else {
        on_white
    })
}

/// The text of an image file, one line per text row.
pub fn image_to_text(
    models_dir: &Path,
    input: &str,
    cancelled: &AtomicBool,
) -> Result<String, crate::Error> {
    crate::paths::validate_input_path(input, false)?;
    crate::image::io::checked_size(input).map_err(|e| e.to_string())?;
    let engine = Engine::load(models_dir)?;
    let lines = crate::image::budget::with_decode_budget(|| {
        let img = crate::image::io::open_image(input).map_err(|e| e.to_string())?;
        read_lines(img, |rgb| engine.recognize(rgb, cancelled))
    })?;
    if lines.is_empty() {
        return Err("No text was found in this image".into());
    }
    Ok(lines_to_text(&lines))
}

/// Saves `text` as `{stem}.txt` next to `input` or in `output_dir`, never
/// overwriting, and returns the path written.
pub fn save_text(input: &str, output_dir: Option<&str>, text: &str) -> Result<String, String> {
    let input_path = crate::paths::validate_input_path(input, false)?;
    let out =
        crate::paths::output_path(&input_path, output_dir, "", "txt", &mut Default::default())?;
    crate::paths::write_new(&out, text.as_bytes())
        .map_err(|e| format!("Could not save the text: {e}"))?;
    Ok(out.to_string_lossy().into_owned())
}

/// Lines joined as plain text: one row per line, boxes on a row separated
/// by a space.
pub fn lines_to_text(lines: &[Line]) -> String {
    let mut out = String::new();
    let mut prev: Option<&Line> = None;
    for line in lines {
        if let Some(p) = prev {
            let same_row = {
                let mid = |l: &Line| (l.quad[0][1] + l.quad[3][1]) / 2.0;
                let h = (p.quad[3][1] - p.quad[0][1]).abs();
                (mid(line) - mid(p)).abs() < 0.5 * h
            };
            out.push(if same_row { ' ' } else { '\n' });
        }
        out.push_str(&line.text);
        prev = Some(line);
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn alpha(chars: &str) -> Vec<String> {
        std::iter::once(String::new())
            .chain(chars.chars().map(String::from))
            .collect()
    }

    #[test]
    fn ctc_collapses_repeats_and_drops_blanks() {
        // Classes: blank, a, b. Steps: a a blank a b b blank.
        let a = alpha("ab");
        let steps = [1, 1, 0, 1, 2, 2, 0];
        let probs: Vec<f32> = steps
            .iter()
            .flat_map(|&k| (0..3).map(move |c| if c == k { 0.9 } else { 0.05 }))
            .collect();
        let (text, score) = ctc_greedy(&probs, 3, &a);
        assert_eq!(text, "aab");
        assert!((score - 0.9).abs() < 1e-6);
    }

    #[test]
    fn ctc_of_all_blanks_is_empty_with_zero_score() {
        let probs = [0.99, 0.01, 0.99, 0.01];
        assert_eq!(ctc_greedy(&probs, 2, &alpha("a")), (String::new(), 0.0));
    }

    #[test]
    fn alphabet_parses_plain_and_quoted_items() {
        let mut yml = String::from("PostProcess:\n  name: CTCLabelDecode\n  character_dict:\n");
        yml.push_str("  - '!'\n  - ''''\n  - \\\n  - $\n  - é\n");
        for i in 0..200 {
            yml.push_str(&format!("  - {}\n", char::from_u32(0x4e00 + i).unwrap()));
        }
        let a = parse_alphabet(&yml).unwrap();
        assert_eq!(&a[..6], ["", "!", "'", "\\", "$", "é"]);
        assert_eq!(a.last().unwrap(), " ");
        assert_eq!(a.len(), 1 + 5 + 200 + 1);
        assert!(parse_alphabet("Global:\n  x: 1\n").is_err());
    }

    #[test]
    fn det_size_keeps_pages_under_the_cap_in_multiples_of_32() {
        assert_eq!(det_size(1700, 900), (1696, 896));
        let (w, h) = det_size(2480, 3508);
        assert!(
            h <= DET_MAX_SIDE + 16 && w % 32 == 0 && h % 32 == 0,
            "{w}x{h}"
        );
        // Tiny images are scaled up so the short side reaches 64.
        assert_eq!(det_size(40, 20), (128, 64));
    }

    #[test]
    fn reading_order_rows_then_columns() {
        let quad = |x: f32, y: f32| [[x, y], [x + 50.0, y], [x + 50.0, y + 20.0], [x, y + 20.0]];
        let line = |t: &str, x, y| Line {
            text: t.into(),
            quad: quad(x, y),
        };
        let lines = vec![
            line("world", 100.0, 12.0),
            line("next", 0.0, 60.0),
            line("hello", 0.0, 10.0),
        ];
        let ordered = reading_order(lines);
        assert_eq!(lines_to_text(&ordered), "hello world\nnext");
    }

    #[test]
    fn rec_input_pads_short_crops_and_rotates_tall_ones() {
        let img = RgbImage::from_pixel(200, 200, image::Rgb([255, 255, 255]));
        let (data, w) = rec_input(
            &img,
            &[[10.0, 10.0], [58.0, 10.0], [58.0, 34.0], [10.0, 34.0]],
        );
        assert_eq!(w, REC_MIN_WIDTH);
        assert_eq!(data.len(), 3 * REC_HEIGHT * w);
        // White inside the 96-wide crop, zero padding after it.
        assert!((data[0] - 1.0).abs() < 1e-6);
        assert_eq!(data[REC_HEIGHT * w - 1], 0.0);
        // A 20x100 box reads rotated: 48 high means 240 wide, so still padded.
        let (_, w) = rec_input(
            &img,
            &[[10.0, 10.0], [30.0, 10.0], [30.0, 110.0], [10.0, 110.0]],
        );
        assert_eq!(w, REC_MIN_WIDTH);
        // A 400x20 line keeps its aspect ratio.
        let (_, w) = rec_input(
            &img,
            &[[0.0, 0.0], [400.0, 0.0], [400.0, 20.0], [0.0, 20.0]],
        );
        assert_eq!(w, 960);
    }

    #[test]
    fn save_text_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("scan.png");
        std::fs::write(&input, b"x").unwrap();
        std::fs::write(dir.path().join("scan.txt"), b"keep").unwrap();
        let out = save_text(input.to_str().unwrap(), None, "hola").unwrap();
        assert!(out.ends_with("scan_2.txt"), "{out}");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "hola");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("scan.txt")).unwrap(),
            "keep"
        );
    }

    /// Models dir for the ignored tests: `REVAULT_OCR_MODELS=<dir with
    /// det.onnx, rec.onnx, rec.yml> cargo test -- --ignored`; fill the dir
    /// with `cargo run -p revault-core --example fetch_ocr_models -- <dir>`.
    pub(crate) fn test_engine() -> Engine {
        let dir = std::env::var("REVAULT_OCR_MODELS")
            .expect("set REVAULT_OCR_MODELS to the installed pp-ocrv6-small folder");
        Engine::load(Path::new(&dir)).unwrap()
    }

    /// Character error rate of `got` against `want`, whitespace-normalized.
    pub(crate) fn cer(want: &str, got: &str) -> f32 {
        let norm = |s: &str| -> Vec<char> {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .collect()
        };
        let (a, b) = (norm(want), norm(got));
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.iter().enumerate() {
            let mut cur = vec![i + 1];
            for (j, cb) in b.iter().enumerate() {
                cur.push(
                    (prev[j + 1] + 1)
                        .min(cur[j] + 1)
                        .min(prev[j] + usize::from(ca != cb)),
                );
            }
            prev = cur;
        }
        prev[b.len()] as f32 / a.len().max(1) as f32
    }

    #[test]
    fn cer_counts_edits_per_reference_char() {
        assert_eq!(cer("abcd", "abcd"), 0.0);
        assert_eq!(cer("ab  cd", "ab cd"), 0.0);
        assert_eq!(cer("abcd", "abxd"), 0.25);
    }

    /// `ocr_page.txt` is oar-ocr 0.12's output (ONNX Runtime + OpenCV-style
    /// resampling) for `ocr_page.jpg` with the same pinned models. Resampling
    /// differs in the last bits, so a few characters may differ; 1% is ~5 of
    /// its 477 characters. Ground truth CER is 1.9% for us, 1.5% for oar-ocr.
    #[test]
    #[ignore = "needs the downloaded OCR models (REVAULT_OCR_MODELS)"]
    fn matches_the_reference_text_on_the_fixture_page() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let img = image::open(fixtures.join("ocr_page.jpg"))
            .unwrap()
            .to_rgb8();
        let expected = std::fs::read_to_string(fixtures.join("ocr_page.txt")).unwrap();
        let lines = test_engine()
            .recognize(&img, &AtomicBool::new(false))
            .unwrap();
        let text = lines_to_text(&lines);
        assert_eq!(lines.len(), 7, "{text}");
        let rate = cer(&expected, &text);
        assert!(rate <= 0.01, "CER {rate} against the reference:\n{text}");
        for must in ["«El Pañuelo»", "1.284,50 €", "Größe der Bäume", "coração"] {
            assert!(text.contains(must), "missing {must}:\n{text}");
        }
    }

    /// A stand-in for the engine: one line of `on_white` or `on_black` characters, by the
    /// shade of the first pixel. Returns the reading and the pictures it was given.
    fn read_with(img: DynamicImage, on_white: usize, on_black: usize) -> (String, Vec<RgbImage>) {
        let seen = std::cell::RefCell::new(Vec::new());
        let lines = read_lines(img, |rgb| {
            seen.borrow_mut().push(rgb.clone());
            let text = match rgb.get_pixel(0, 0).0[0] {
                255 => "w".repeat(on_white),
                _ => "b".repeat(on_black),
            };
            Ok(vec![Line {
                text,
                quad: Default::default(),
            }])
        });
        (lines_to_text(&lines.unwrap()), seen.into_inner())
    }

    #[test]
    fn a_transparent_picture_keeps_the_reading_with_more_characters() {
        for hidden in [0, 255] {
            let clear =
                image::RgbaImage::from_pixel(4, 4, image::Rgba([hidden, hidden, hidden, 0]));
            for (on_white, on_black, want) in [(3, 1, "www"), (1, 3, "bbb"), (2, 2, "ww")] {
                let (text, seen) = read_with(clear.clone().into(), on_white, on_black);
                assert_eq!(text, want, "clear pixels stored as {hidden}");
                assert_eq!(seen.len(), 2);
            }
        }
    }

    #[test]
    fn an_opaque_picture_is_read_once_with_its_own_pixels() {
        let rgb = RgbImage::from_fn(16, 16, |x, y| image::Rgb([x as u8 * 16, y as u8 * 16, 40]));
        let img = DynamicImage::from(rgb.clone());
        let opaque_alpha = img.to_rgba8().into();
        for img in [img, opaque_alpha] {
            assert_eq!(read_with(img, 1, 1).1, std::slice::from_ref(&rgb));
        }
    }

    #[test]
    fn a_cancel_in_the_first_reading_skips_the_second() {
        let calls = std::cell::Cell::new(0);
        let result = read_lines(image::RgbaImage::new(4, 4).into(), |_| {
            calls.set(calls.get() + 1);
            Err(crate::Error::Cancelled)
        });
        assert!(matches!(result, Err(crate::Error::Cancelled)));
        assert_eq!(calls.get(), 1);
    }

    /// Text of the fixture page with its ink as the alpha of a picture in one shade of gray,
    /// beside a solid block as big as the page if `block` gives its shade.
    fn text_of_transparent_page(ink: u8, block: Option<u8>) -> String {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let page = image::open(fixtures.join("ocr_page.jpg"))
            .unwrap()
            .to_luma8();
        let (w, h) = page.dimensions();
        let width = if block.is_some() { 2 * w } else { w };
        let overlay = image::RgbaImage::from_fn(width, h, |x, y| match (block, x < w) {
            (Some(shade), false) => image::Rgba([shade, shade, shade, 255]),
            _ => match 255 - page.get_pixel(x, y).0[0] {
                a @ 32.. => image::Rgba([ink, ink, ink, a]),
                _ => image::Rgba([0, 0, 0, 0]),
            },
        });
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("overlay.png");
        overlay.save(&input).unwrap();
        let models = std::env::var("REVAULT_OCR_MODELS").unwrap();
        image_to_text(
            Path::new(&models),
            input.to_str().unwrap(),
            &AtomicBool::new(false),
        )
        .unwrap()
    }

    #[test]
    #[ignore = "needs the downloaded OCR models (REVAULT_OCR_MODELS)"]
    fn reads_white_text_on_a_transparent_image() {
        let text = text_of_transparent_page(255, None);
        assert!(text.contains("Factura"), "{text}");
    }

    #[test]
    #[ignore = "needs the downloaded OCR models (REVAULT_OCR_MODELS)"]
    fn reads_black_text_on_a_transparent_image() {
        let text = text_of_transparent_page(0, None);
        assert!(text.contains("Factura"), "{text}");
    }

    #[test]
    #[ignore = "needs the downloaded OCR models (REVAULT_OCR_MODELS)"]
    fn reads_black_text_beside_a_light_block_on_a_transparent_image() {
        let text = text_of_transparent_page(0, Some(255));
        assert!(text.contains("Factura"), "{text}");
    }

    #[test]
    #[ignore = "needs the downloaded OCR models (REVAULT_OCR_MODELS)"]
    fn reads_white_text_beside_a_dark_block_on_a_transparent_image() {
        let text = text_of_transparent_page(255, Some(0));
        assert!(text.contains("Factura"), "{text}");
    }
}
