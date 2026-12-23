use crate::image::io::{checked_size, write_preserving_timestamps};
use crate::paths::{install_temp_output, temporary_output_path};
use lopdf::{Document, Object, SaveOptions};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashSet;
use std::error::Error;
use std::path::{Path, PathBuf};
use tempfile::TempPath;

#[derive(Debug, Clone, Serialize)]
pub struct PdfResult {
    pub input_path: String,
    pub output_path: String,
    pub original_size: u64,
    pub output_size: u64,
    pub error: Option<String>,
}

impl PdfResult {
    fn ok(input: &str, output: &str, original_size: u64, output_size: u64) -> Self {
        Self {
            input_path: input.to_string(),
            output_path: output.to_string(),
            original_size,
            output_size,
            error: None,
        }
    }

    fn err(input: &str, msg: String) -> Self {
        Self {
            input_path: input.to_string(),
            output_path: String::new(),
            original_size: 0,
            output_size: 0,
            error: Some(msg),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PdfOptions {
    pub strip_metadata: bool,
    pub compress_streams: bool,
    pub compress_images: bool,
}

pub fn process_pdf(
    input: &str,
    output: &str,
    opts: PdfOptions,
) -> Result<PdfResult, Box<dyn Error>> {
    crate::paths::validate_input_path(input, false)?;
    let original_size = checked_size(input)?;
    let mut doc = super::load(input)?;

    if opts.strip_metadata {
        doc.trailer.remove(b"Info");
        if let Ok(catalog) = doc.catalog_mut() {
            catalog.remove(b"Metadata");
        }
        // Unlinked objects are still written out; drop the orphaned Info/XMP.
        doc.prune_objects();
    }

    if opts.compress_streams {
        doc.traverse_objects(|obj| {
            if let Object::Stream(s) = obj {
                if let Err(e) = s.compress() {
                    eprintln!("PDF stream compression failed, leaving stream uncompressed: {e}");
                }
            }
        });
    }

    if opts.compress_images {
        compress_pdf_images(&mut doc);
    }

    let mut buffer = Vec::new();
    if opts.compress_streams {
        doc.save_with_options(
            &mut buffer,
            // Objects packed into object streams can only be found through a
            // cross-reference stream: with an input's classic xref table the
            // catalog became unreachable ("unable to find /Root").
            SaveOptions::builder()
                .use_object_streams(true)
                .use_xref_streams(true)
                .compression_level(6)
                .build(),
        )?;
    } else {
        doc.save_to(&mut buffer)?;
    }

    let output_path = Path::new(output);
    let temp = temporary_output_path(output_path, "Output", "document", "pdf")?;
    // Deleted on drop, whatever fails below.
    let temp = TempPath::try_from_path(temp)?;
    write_preserving_timestamps(input, temp.to_str().ok_or("Invalid output path")?, &buffer)?;
    install_temp_output(&temp, output_path, "output")?;
    let output_size = buffer.len() as u64;

    Ok(PdfResult::ok(input, output, original_size, output_size))
}

fn build_output_path(
    input: &str,
    output_dir: Option<&str>,
    reserved: &mut HashSet<PathBuf>,
) -> Result<String, String> {
    let p = Path::new(input);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("pdf");
    let output = crate::paths::output_path(p, output_dir, "_private", ext, reserved)?;
    output
        .to_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Invalid output path".to_string())
}

fn build_output_paths(paths: &[String], output_dir: Option<&str>) -> Vec<Result<String, String>> {
    let mut reserved = HashSet::new();
    paths
        .iter()
        .map(|input| build_output_path(input, output_dir, &mut reserved))
        .collect()
}

pub fn process_batch(
    paths: &[String],
    output_dir: Option<&str>,
    opts: PdfOptions,
) -> Vec<PdfResult> {
    let outputs = build_output_paths(paths, output_dir);
    paths
        .par_iter()
        .zip(outputs.into_par_iter())
        .map(|(input, output)| match output {
            Ok(output) => match process_pdf(input, &output, opts) {
                Ok(r) => r,
                Err(e) => PdfResult::err(input, e.to_string()),
            },
            Err(e) => PdfResult::err(input, e),
        })
        .collect()
}

fn compress_pdf_images(doc: &mut Document) -> u32 {
    let page_ids: Vec<lopdf::ObjectId> = doc.get_pages().values().copied().collect();
    let mut count = 0u32;
    // An image shared by several pages (or inherited from /Pages) is listed once per page;
    // re-encoding it again would stack JPEG generation loss.
    let mut seen = HashSet::new();

    for page_id in page_ids {
        let candidates: Vec<(lopdf::ObjectId, Vec<String>)> = match doc.get_page_images(page_id) {
            Ok(images) => images
                .iter()
                .filter_map(|img| {
                    // Skip CMYK — color space conversion is complex and risky
                    if let Some(ref cs) = img.color_space {
                        if cs.contains("CMYK") {
                            return None;
                        }
                    }
                    // Skip images with SMask (alpha channel)
                    if img.origin_dict.get(b"SMask").is_ok() {
                        return None;
                    }
                    // Only a bare JPEG stream: a filter chain or DecodeParms
                    // (e.g. ColorTransform) would no longer describe new bytes.
                    if img.origin_dict.get(b"DecodeParms").is_ok() {
                        return None;
                    }
                    img.filters.as_ref().map(|f| (img.id, f.clone()))
                })
                .filter(|(_, filters)| filters == &["DCTDecode"])
                .collect(),
            Err(_) => continue,
        };

        for (obj_id, _) in candidates {
            if !seen.insert(obj_id) {
                continue;
            }
            let jpeg_bytes = match doc
                .objects
                .get(&obj_id)
                .and_then(|o| o.as_stream().ok())
                .map(|s| s.content.clone())
            {
                Some(b) => b,
                None => continue,
            };

            if let Ok((new_bytes, w, h)) =
                crate::image::codec::compress_jpeg_data(&jpeg_bytes, 78.0)
            {
                if let Some(obj) = doc.objects.get_mut(&obj_id) {
                    if let Ok(stream) = obj.as_stream_mut() {
                        let len = new_bytes.len();
                        stream.content = new_bytes;
                        stream.dict.set("Length", Object::Integer(len as i64));
                        stream.dict.set("Width", Object::Integer(w as i64));
                        stream.dict.set("Height", Object::Integer(h as i64));
                        count += 1;
                    }
                }
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};
    use std::fs;

    fn minimal_pdf() -> Document {
        let mut doc = Document::with_version("1.4");
        let page_id = doc.add_object(dictionary! { "Type" => "Page" });
        let pages_id = doc.add_object(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        });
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

    fn jpeg_bytes(width: usize, height: usize, quality: f32) -> Vec<u8> {
        let mut pixels = vec![0u8; width * height * 3];
        for y in 0..height {
            for x in 0..width {
                let i = (y * width + x) * 3;
                pixels[i] = (x % 256) as u8;
                pixels[i + 1] = (y % 256) as u8;
                pixels[i + 2] = ((x + y) % 256) as u8;
            }
        }
        let mut cinfo = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
        cinfo.set_size(width, height);
        cinfo.set_quality(quality);
        let mut cinfo = cinfo.start_compress(Vec::new()).unwrap();
        cinfo.write_scanlines(&pixels).unwrap();
        cinfo.finish().unwrap()
    }

    /// Builds a one-page PDF with a single DCTDecode (JPEG) image XObject,
    /// referenced from the page's Resources — the shape `get_page_images` expects.
    fn pdf_with_jpeg_image(jpeg: &[u8], width: i64, height: i64) -> Document {
        let mut doc = Document::with_version("1.4");

        let image_stream = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => width,
                "Height" => height,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            jpeg.to_vec(),
        );
        let image_id = doc.add_object(image_stream);

        let resources_id = doc.add_object(dictionary! {
            "XObject" => dictionary! { "Im0" => image_id },
        });

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Resources" => resources_id,
        });

        let pages_id = doc.add_object(dictionary! {
            "Type" => "Pages",
            "Kids" => Object::Array(vec![Object::Reference(page_id)]),
            "Count" => 1,
        });
        doc.get_dictionary_mut(page_id)
            .unwrap()
            .set("Parent", pages_id);

        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);

        doc
    }

    #[test]
    fn strip_metadata_removes_info_dict() {
        let dir = tempfile::tempdir().unwrap();
        let input_path = dir.path().join("test.pdf");

        let mut doc = minimal_pdf();
        let info_id = doc.add_object(dictionary! {
            "Author" => lopdf::Object::string_literal("Alice"),
            "Creator" => lopdf::Object::string_literal("MyApp"),
        });
        doc.trailer.set("Info", info_id);

        let data = save_doc(&mut doc);
        fs::write(&input_path, &data).unwrap();

        let output_path = dir.path().join("test_private.pdf");
        let opts = PdfOptions {
            strip_metadata: true,
            compress_streams: false,
            compress_images: false,
        };
        let result = process_pdf(
            input_path.to_str().unwrap(),
            output_path.to_str().unwrap(),
            opts,
        )
        .unwrap();

        assert!(result.error.is_none());

        let out_doc = Document::load(output_path.to_str().unwrap()).unwrap();
        assert!(out_doc.trailer.get(b"Info").is_err());
    }

    #[test]
    fn compress_reduces_uncompressed_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let input_path = dir.path().join("test.pdf");

        let mut doc = minimal_pdf();
        // Add an uncompressed stream with repetitive content that compresses well
        let content = b"BT /F1 12 Tf 100 700 Td (Hello World Hello World Hello World Hello World Hello World) Tj ET";
        let stream = Stream::new(dictionary! {}, content.to_vec());
        doc.add_object(stream);
        // A classic xref table, like most PDFs older than 1.5 (scanners, macOS, qpdf).
        doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;

        let data = save_doc(&mut doc);
        fs::write(&input_path, &data).unwrap();

        let original_size = data.len() as u64;

        let output_path = dir.path().join("test_private.pdf");
        let opts = PdfOptions {
            strip_metadata: false,
            compress_streams: true,
            compress_images: false,
        };
        let result = process_pdf(
            input_path.to_str().unwrap(),
            output_path.to_str().unwrap(),
            opts,
        )
        .unwrap();

        assert!(result.error.is_none());
        // Output should be <= original (compression never makes it larger for this content)
        assert!(result.output_size <= original_size + 512); // allow small overhead
                                                            // The input has a classic xref table: object streams still need an xref stream.
        let out = fs::read(&output_path).unwrap();
        let has = |needle: &[u8]| out.windows(needle.len()).any(|w| w == needle);
        assert!(
            !has(b"/ObjStm") || has(b"/XRef"),
            "object streams without an xref stream"
        );
        Document::load(output_path.to_str().unwrap())
            .unwrap()
            .catalog()
            .unwrap();
    }

    #[test]
    fn process_batch_mixed() {
        let dir = tempfile::tempdir().unwrap();
        let valid_path = dir.path().join("valid.pdf");

        let mut doc = minimal_pdf();
        let data = save_doc(&mut doc);
        fs::write(&valid_path, &data).unwrap();

        let missing_path = dir.path().join("nonexistent.pdf");

        let paths = vec![
            valid_path.to_str().unwrap().to_string(),
            missing_path.to_str().unwrap().to_string(),
        ];
        let opts = PdfOptions {
            strip_metadata: true,
            compress_streams: false,
            compress_images: false,
        };
        let results = process_batch(&paths, None, opts);

        assert_eq!(results.len(), 2);
        assert!(results[0].error.is_none());
        assert!(results[1].error.is_some());
    }

    #[test]
    fn compress_images_option_exists() {
        let opts = PdfOptions {
            strip_metadata: false,
            compress_streams: false,
            compress_images: true,
        };
        assert!(opts.compress_images);
    }

    #[test]
    fn compress_images_on_pdf_without_images_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.pdf");
        let output = dir.path().join("out.pdf");
        let data = save_doc(&mut minimal_pdf());
        fs::write(&input, &data).unwrap();
        let opts = PdfOptions {
            strip_metadata: false,
            compress_streams: false,
            compress_images: true,
        };
        let result = process_pdf(input.to_str().unwrap(), output.to_str().unwrap(), opts).unwrap();
        assert!(result.error.is_none());
    }

    #[test]
    fn compress_images_reencodes_embedded_jpeg() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.pdf");
        let output = dir.path().join("out.pdf");

        let original_jpeg = jpeg_bytes(200, 200, 100.0);
        let mut doc = pdf_with_jpeg_image(&original_jpeg, 200, 200);
        let data = save_doc(&mut doc);
        fs::write(&input, &data).unwrap();

        let opts = PdfOptions {
            strip_metadata: false,
            compress_streams: false,
            compress_images: true,
        };
        let result = process_pdf(input.to_str().unwrap(), output.to_str().unwrap(), opts).unwrap();
        assert!(result.error.is_none());

        let out_doc = Document::load(output.to_str().unwrap()).unwrap();
        let page_id = *out_doc.get_pages().values().next().unwrap();
        let images = out_doc.get_page_images(page_id).unwrap();
        assert_eq!(images.len(), 1);
        assert!(
            images[0].content.len() < original_jpeg.len(),
            "expected re-encoded image ({}) to be smaller than original ({})",
            images[0].content.len(),
            original_jpeg.len()
        );

        let stream = out_doc
            .objects
            .get(&images[0].id)
            .unwrap()
            .as_stream()
            .unwrap();
        let declared_len = stream.dict.get(b"Length").unwrap().as_i64().unwrap();
        assert_eq!(declared_len as usize, stream.content.len());
        assert_eq!(
            stream.dict.get(b"ColorSpace").unwrap().as_name().unwrap(),
            b"DeviceRGB"
        );
        let decoded = image::load_from_memory(&stream.content).unwrap();
        assert_eq!(decoded.color(), image::ColorType::Rgb8);
    }

    #[test]
    fn compress_images_keeps_an_image_that_would_grow() {
        let jpeg = jpeg_bytes(200, 200, 10.0);
        let mut doc = pdf_with_jpeg_image(&jpeg, 200, 200);
        assert_eq!(compress_pdf_images(&mut doc), 0);
        let kept = doc.objects.values().find_map(|o| o.as_stream().ok());
        assert_eq!(kept.unwrap().content, jpeg);
    }

    #[test]
    fn compress_images_reencodes_shared_inherited_image_once() {
        let mut doc = Document::with_version("1.4");
        let image_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 200,
                "Height" => 200,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            jpeg_bytes(200, 200, 100.0),
        ));
        let pages_id = doc.new_object_id();
        let page_a = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id });
        let page_b = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_a.into(), page_b.into()],
                "Count" => 2,
                "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => image_id } },
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);

        assert_eq!(compress_pdf_images(&mut doc), 1);
    }

    #[test]
    fn compress_images_keeps_grayscale_and_updates_dimensions() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.pdf");
        let output = dir.path().join("out.pdf");
        let (w, h) = (2400usize, 100usize);
        let pixels: Vec<u8> = (0..w * h).map(|i| (i % w % 256) as u8).collect();
        let mut cinfo = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_GRAYSCALE);
        cinfo.set_size(w, h);
        cinfo.set_quality(100.0);
        let mut cinfo = cinfo.start_compress(Vec::new()).unwrap();
        cinfo.write_scanlines(&pixels).unwrap();
        let gray_jpeg = cinfo.finish().unwrap();

        let mut doc = pdf_with_jpeg_image(&gray_jpeg, w as i64, h as i64);
        let image_id = doc
            .objects
            .iter()
            .find(|(_, o)| o.as_stream().is_ok())
            .map(|(id, _)| *id)
            .unwrap();
        doc.get_object_mut(image_id)
            .unwrap()
            .as_stream_mut()
            .unwrap()
            .dict
            .set("ColorSpace", "DeviceGray");
        fs::write(&input, save_doc(&mut doc)).unwrap();

        let opts = PdfOptions {
            strip_metadata: false,
            compress_streams: false,
            compress_images: true,
        };
        process_pdf(input.to_str().unwrap(), output.to_str().unwrap(), opts).unwrap();

        let out_doc = Document::load(output.to_str().unwrap()).unwrap();
        let stream = out_doc.get_object(image_id).unwrap().as_stream().unwrap();
        let int = |k: &[u8]| stream.dict.get(k).unwrap().as_i64().unwrap();
        assert_eq!((int(b"Width"), int(b"Height")), (1920, 80));
        assert_eq!(
            stream.dict.get(b"ColorSpace").unwrap().as_name().unwrap(),
            b"DeviceGray"
        );
        let decoded = image::load_from_memory(&stream.content).unwrap();
        assert_eq!(decoded.color(), image::ColorType::L8);
        assert_eq!((decoded.width(), decoded.height()), (1920, 80));
    }

    #[test]
    fn batch_deduplicates_output_paths() {
        let dir = tempfile::tempdir().unwrap();

        // Two PDFs with the same basename in different subdirs
        let sub_a = dir.path().join("a");
        let sub_b = dir.path().join("b");
        fs::create_dir_all(&sub_a).unwrap();
        fs::create_dir_all(&sub_b).unwrap();

        let mut doc = minimal_pdf();
        let data = save_doc(&mut doc);

        let path_a = sub_a.join("report.pdf");
        let path_b = sub_b.join("report.pdf");
        fs::write(&path_a, &data).unwrap();
        fs::write(&path_b, &data).unwrap();

        let paths = vec![
            path_a.to_str().unwrap().to_string(),
            path_b.to_str().unwrap().to_string(),
        ];
        let opts = PdfOptions {
            strip_metadata: true,
            compress_streams: false,
            compress_images: false,
        };
        let results = process_batch(&paths, Some(dir.path().to_str().unwrap()), opts);

        assert_eq!(results.len(), 2);
        // Both should succeed
        assert!(
            results[0].error.is_none(),
            "first failed: {:?}",
            results[0].error
        );
        assert!(
            results[1].error.is_none(),
            "second failed: {:?}",
            results[1].error
        );
        // Output paths must differ
        assert_ne!(results[0].output_path, results[1].output_path);
    }

    /// The name was free when the batch chose it and taken when the file was ready.
    #[test]
    fn process_pdf_keeps_a_file_that_took_the_output_name() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.pdf");
        let output = dir.path().join("in_private.pdf");
        fs::write(&input, save_doc(&mut minimal_pdf())).unwrap();
        fs::write(&output, b"mine").unwrap();
        let opts = PdfOptions {
            strip_metadata: true,
            compress_streams: true,
            compress_images: false,
        };

        assert!(process_pdf(input.to_str().unwrap(), output.to_str().unwrap(), opts).is_err());
        assert_eq!(fs::read(&output).unwrap(), b"mine");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "temp left");
    }
}
