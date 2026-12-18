//! Word (.docx) → PDF with the pure-Rust `jubarte-render` layout engine.
//!
//! A .docx is an untrusted ZIP, laid out in-process: every package is checked
//! against the limits below before the engine sees it, so a zip bomb or an
//! element flood is refused instead of exhausting memory.

use crate::image::io::checked_size;
use crate::paths::{first_available_path, resolve_output_dir, validate_input_path};
use serde::Serialize;
use std::collections::HashSet;
use std::error::Error;
use std::io::{self, BufRead, Cursor, Read, Write};
use std::path::Path;

/// Real .docx files hold tens of parts; 25,000 tiny entries is a known attack.
const MAX_ENTRIES: usize = 10_000;
/// Inflated bytes across all entries, counted while inflating (headers can lie).
/// Pictures barely compress, and the input itself is capped at 100 MB.
const MAX_UNPACKED: u64 = 256 << 20;
/// An entry inflating more than 100x its packed size is refused once it passes
/// 1 MiB: Apache POI's zip-bomb default. Real documents stay near 50x at most,
/// while every flood that blew the engine's memory in our hostile-input run
/// (66 MiB text node, element and section floods) inflates 200x to 1000x.
const MAX_RATIO: u64 = 100;
const RATIO_GRACE: u64 = 1 << 20;
/// The engine's peak memory grows with the XML it lays out: ~70x for real
/// documents, ~210x for dense prose (4 MiB of it, ~1,300 pages, peaked at
/// 870 MB). 8 MiB keeps any book-length document and caps the worst case
/// near 1.7 GB.
const MAX_XML: u64 = 8 << 20;

#[derive(Debug, Clone, Serialize)]
pub struct DocxToPdfResult {
    pub output_path: String,
    pub output_size: u64,
    pub page_count: usize,
}

/// XML text (UTF-8, optionally after a BOM, or UTF-16), not a picture or font.
fn looks_like_xml(head: &[u8]) -> bool {
    let utf8 = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    // All-whitespace counts too: XML may open with padding longer than one buffer.
    matches!(
        utf8.iter().find(|b| !b.is_ascii_whitespace()),
        None | Some(b'<')
    ) || head.starts_with(b"\xFF\xFE")
        || head.starts_with(b"\xFE\xFF")
}

/// Inflates every entry into a sink, refusing the package past the limits.
fn check_package_limits(docx: &[u8]) -> Result<(), String> {
    const TOO_BIG: &str = "this Word file expands to an unsafe size and was not opened";
    let mut zip = zip::ZipArchive::new(Cursor::new(docx))
        .map_err(|_| "not a Word document (.docx)".to_string())?;
    if zip.len() > MAX_ENTRIES {
        return Err(TOO_BIG.into());
    }
    let (mut total, mut xml) = (0u64, 0u64);
    for i in 0..zip.len() {
        let entry = zip
            .by_index(i)
            .map_err(|e| format!("damaged Word file: {e}"))?;
        let packed = entry.compressed_size();
        let damaged = |e: io::Error| format!("damaged Word file: {e}");
        let mut reader = io::BufReader::new(entry.take(MAX_UNPACKED - total + 1));
        // By content, not name: the main document part can have any name.
        let is_xml = looks_like_xml(reader.fill_buf().map_err(damaged)?);
        let unpacked = io::copy(&mut reader, &mut io::sink()).map_err(damaged)?;
        total += unpacked;
        if total > MAX_UNPACKED
            || (unpacked > RATIO_GRACE && unpacked > packed.saturating_mul(MAX_RATIO))
        {
            return Err(TOO_BIG.into());
        }
        if is_xml {
            xml += unpacked;
            if xml > MAX_XML {
                return Err("this Word document is too long to convert".into());
            }
        }
    }
    Ok(())
}

/// Writes `{stem}.pdf` next to the input (or in `output_dir`), never
/// overwriting: an existing name gets a `_2`, `_3`… suffix.
pub fn docx_to_pdf(
    input: &str,
    output_dir: Option<&str>,
) -> Result<DocxToPdfResult, Box<dyn Error>> {
    let input_path = validate_input_path(input, false)?;
    checked_size(input)?;
    let docx = std::fs::read(&input_path)?;
    check_package_limits(&docx)?;
    let pdf = jubarte_render::convert::docx_to_pdf(&docx)
        .map_err(|e| format!("could not convert this Word file: {e}"))?;
    let page_count = lopdf::Document::load_mem(&pdf)?.get_pages().len();

    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let dir = resolve_output_dir(output_dir, input_path.parent().unwrap_or(Path::new(".")))?;
    let output = first_available_path(&dir.join(format!("{stem}.pdf")), &mut HashSet::new());
    // create_new: a file that appeared after the name was picked is never clobbered.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)?;
    if let Err(e) = file.write_all(&pdf) {
        let _ = std::fs::remove_file(&output);
        return Err(e.into());
    }
    Ok(DocxToPdfResult {
        output_path: output.to_string_lossy().into_owned(),
        output_size: pdf.len() as u64,
        page_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use zip::write::SimpleFileOptions;

    const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

    fn docx_with(extra: &[(&str, &[u8])], body: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = SimpleFileOptions::default();
        let document = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#
        );
        for (name, data) in [
            ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
            ("_rels/.rels", RELS.as_bytes()),
            ("word/document.xml", document.as_bytes()),
        ]
        .into_iter()
        .chain(extra.iter().copied())
        {
            zip.start_file(name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn para(text: &str) -> String {
        format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
    }

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> String {
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_string()
    }

    #[test]
    fn converts_a_docx_with_its_text_and_page_break() {
        let dir = tempfile::tempdir().unwrap();
        let body = format!(
            "{}<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>{}",
            para("Copper lantern"),
            para("Second page")
        );
        let input = write(dir.path(), "report.docx", &docx_with(&[], &body));
        let result = docx_to_pdf(&input, None).unwrap();

        assert!(result.output_path.ends_with("report.pdf"));
        assert_eq!(result.page_count, 2);
        let doc = lopdf::Document::load(&result.output_path).unwrap();
        assert_eq!(doc.get_pages().len(), 2);
        assert!(doc.extract_text(&[1]).unwrap().contains("Copper lantern"));
        assert_eq!(
            fs::metadata(&result.output_path).unwrap().len(),
            result.output_size
        );
    }

    #[test]
    fn never_overwrites_an_existing_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let input = write(dir.path(), "report.docx", &docx_with(&[], &para("Hi")));
        fs::write(dir.path().join("report.pdf"), b"existing").unwrap();
        let result = docx_to_pdf(&input, None).unwrap();
        assert!(result.output_path.ends_with("report_2.pdf"));
        assert_eq!(
            fs::read(dir.path().join("report.pdf")).unwrap(),
            b"existing"
        );
    }

    #[test]
    fn refuses_a_file_that_is_not_a_docx() {
        let dir = tempfile::tempdir().unwrap();
        let input = write(dir.path(), "fake.docx", b"just some text, not a zip");
        let err = docx_to_pdf(&input, None).unwrap_err().to_string();
        assert!(err.contains("not a Word document"), "{err}");
        assert!(!dir.path().join("fake.pdf").exists());
    }

    #[test]
    fn refuses_a_zip_without_a_document() {
        let dir = tempfile::tempdir().unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("hello.txt", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"hi").unwrap();
        let input = write(dir.path(), "x.docx", &zip.finish().unwrap().into_inner());
        assert!(docx_to_pdf(&input, None).is_err());
        assert!(!dir.path().join("x.pdf").exists());
    }

    #[test]
    fn refuses_a_zip_bomb_before_the_engine_runs() {
        // 64 MiB of zeros deflates to ~64 KiB: a 1000x ratio.
        let bomb = vec![0u8; 64 << 20];
        let docx = docx_with(&[("word/bomb.xml", &bomb)], &para("Hi"));
        assert!(docx.len() < 1 << 20);
        let err = check_package_limits(&docx).unwrap_err();
        assert!(err.contains("unsafe size"), "{err}");

        let dir = tempfile::tempdir().unwrap();
        let input = write(dir.path(), "bomb.docx", &docx);
        assert!(docx_to_pdf(&input, None).is_err());
        assert!(!dir.path().join("bomb.pdf").exists());
    }

    #[test]
    fn refuses_a_document_past_the_xml_cap() {
        // Pseudo-random text barely compresses, so only the XML cap stops it.
        let mut x = 1u32;
        let mut xml = b"<w:p>".to_vec();
        xml.extend((0..MAX_XML).map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            b'a' + (x % 26) as u8
        }));
        // Not named .xml: the main part can be renamed through its relationship.
        let docx = docx_with(&[("word/media/big.png", &xml)], &para("Hi"));
        let err = check_package_limits(&docx).unwrap_err();
        assert!(err.contains("too long"), "{err}");
    }

    #[test]
    fn sniffs_xml_by_content() {
        assert!(looks_like_xml(b"<?xml version=\"1.0\"?>"));
        assert!(looks_like_xml(b"\xEF\xBB\xBF\r\n<w:document>"));
        assert!(looks_like_xml(b"\xFF\xFE<\0?\0"));
        assert!(looks_like_xml(&[b'\n'; 9000]));
        assert!(!looks_like_xml(b"\x89PNG\r\n"));
        assert!(!looks_like_xml(b"\xFF\xD8\xFF\xE0"));
    }

    #[test]
    fn refuses_too_many_entries() {
        let names: Vec<String> = (0..=MAX_ENTRIES)
            .map(|i| format!("word/p{i}.xml"))
            .collect();
        let extra: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
        assert!(check_package_limits(&docx_with(&extra, &para("Hi"))).is_err());
    }

    #[test]
    fn accepts_an_ordinary_package() {
        assert!(check_package_limits(&docx_with(&[], &para("Hi"))).is_ok());
    }
}
