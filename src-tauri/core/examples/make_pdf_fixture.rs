// Writes tests/fixtures/three_pages.pdf: 3 pages, each with its own text
// marker, plus Info (Author/Creator) and an XMP metadata stream.
// Run: cargo run -p revault-core --example make_pdf_fixture -- <out.pdf>
use lopdf::{dictionary, Document, Object, Stream};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args()
        .nth(1)
        .ok_or("usage: make_pdf_fixture <out.pdf>")?;
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let kids: Vec<Object> = (1..=3)
        .map(|n| {
            let text = format!("BT /F1 18 Tf 20 100 Td (RV-PAGE-{n}-MARKER) Tj ET");
            let content_id = doc.add_object(Stream::new(dictionary! {}, text.into_bytes()));
            doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), 300.into(), 200.into()],
                "Contents" => content_id,
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
            })
            .into()
        })
        .collect();
    doc.objects.insert(
        pages_id,
        dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 3 }.into(),
    );
    let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xmp="http://ns.adobe.com/xap/1.0/"><dc:creator><rdf:Seq><rdf:li>Test Author</rdf:li></rdf:Seq></dc:creator><xmp:CreatorTool>TestWriter 1.0</xmp:CreatorTool></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let metadata_id = doc.add_object(Stream::new(
        dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
        xmp.as_bytes().to_vec(),
    ));
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog", "Pages" => pages_id, "Metadata" => metadata_id,
    });
    let info_id = doc.add_object(dictionary! {
        "Title" => Object::string_literal("ReVault test fixture"),
        "Author" => Object::string_literal("Test Author"),
        "Creator" => Object::string_literal("TestWriter 1.0"),
        "Producer" => Object::string_literal("lopdf"),
    });
    doc.trailer.set("Root", catalog_id);
    doc.trailer.set("Info", info_id);
    // Real exports Flate-compress page content, so a leak check must decode streams.
    doc.compress();
    doc.save(out)?;
    Ok(())
}
