//! Regression tests on real-world-shaped image exports (see fixtures/README.md).
use revault_core::image::compress::{compress_batch, OutputFormat, QualityPreset};
use revault_core::image::io::{generate_thumbnail, open_image};
use revault_core::image::resize::{resize_batch, ResizeMode};
use revault_core::privacy::{
    read_metadata, strip_gps_in_place, strip_metadata, strip_metadata_selective, StripOptions,
};
use revault_core::scanner::scan_folder;
use std::fs;
use std::io::Cursor;
use std::path::Path;

const PORTRAIT: &str = "portrait_orientation6.jpg";
/// The same Orientation 6 photo in every format full strip handles.
const ROTATED: [&str; 4] = [
    PORTRAIT,
    "portrait_orientation6.png",
    "portrait_orientation6.webp",
    "portrait_orientation6.heic",
];
/// Fixtures that carry a location, in Exif, XMP or both.
const GPS_FIXTURES: [&str; 5] = [
    "photo_gps_iptc.jpg",
    "drone_xmp_gps.jpg",
    "exif_xmp_text.png",
    "alpha_exif_xmp.webp",
    "photo_gps.heic",
];
/// Every fake identifying string the generator writes (Exif, IPTC, COM, tEXt, XMP).
const PERSONAL_TEXT: [&str; 4] = ["TestCam", "Test Author", "Fakeville", "Fake comment"];

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// HEIC and AVIF decoding is native (ImageIO/WIC); only macOS runners are sure to have it.
fn decodable(name: &str) -> bool {
    !(name.ends_with(".heic") || name.ends_with(".avif")) || cfg!(target_os = "macos")
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    let needle = needle.to_ascii_lowercase();
    haystack
        .to_ascii_lowercase()
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

/// Exif GPS IFD tags plus any XMP / vendor GPS text or the fake coordinates.
fn gps_leaks(path: &str) -> Vec<String> {
    let bytes = fs::read(path).unwrap();
    let gps_tags = |e: exif::Exif| -> Vec<String> {
        e.fields()
            .filter(|f| f.tag.context() == exif::Context::Gps)
            .map(|f| format!("exif {}", f.tag))
            .collect()
    };
    let mut leaks = match exif::Reader::new()
        .continue_on_error(true)
        .read_from_container(&mut Cursor::new(&bytes))
    {
        Ok(e) => gps_tags(e),
        Err(exif::Error::NotFound(_)) => Vec::new(),
        // A broken pointer (e.g. IFD-typed in a PNG eXIf) can hide the GPS IFD.
        Err(exif::Error::PartialResult(p)) => {
            let (e, errors) = p.into_inner();
            let tags = gps_tags(e);
            if tags.is_empty() {
                vec![format!("unreadable exif {errors:?}")]
            } else {
                tags
            }
        }
        Err(e) => vec![format!("unreadable exif {e}")],
    };
    for text in ["GPSLatitude", "GPSLongitude", "26.772", "40.4462", "42.498"] {
        if contains(&bytes, text) {
            leaks.push(format!("text {text}"));
        }
    }
    leaks
}

fn magic_ext(bytes: &[u8]) -> &'static str {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f', ..] => "avif",
        _ => "unknown",
    }
}

fn is_red(img: &image::RgbaImage, fx: f32, fy: f32) -> bool {
    let x = (img.width() as f32 * fx) as u32;
    let y = (img.height() as f32 * fy) as u32;
    let p = img.get_pixel(x, y);
    p[0] > 180 && p[1] < 90 && p[2] < 90
}

#[test]
fn fixtures_carry_the_metadata_the_tests_rely_on() {
    let lightroom = gps_leaks(&fixture("photo_gps_iptc.jpg"));
    assert!(
        lightroom.iter().any(|l| l.starts_with("exif")),
        "{lightroom:?}"
    );
    assert!(
        lightroom.iter().any(|l| l.starts_with("text")),
        "{lightroom:?}"
    );
    let drone = gps_leaks(&fixture("drone_xmp_gps.jpg"));
    assert!(drone.iter().all(|l| l.starts_with("text")) && !drone.is_empty());
    for name in GPS_FIXTURES {
        assert!(!gps_leaks(&fixture(name)).is_empty(), "{name} has no GPS");
        let bytes = fs::read(fixture(name)).unwrap();
        assert!(contains(&bytes, "x:xmpmeta"), "{name} has no XMP");
    }
    // XMP copies of the device, date and author fields the selective strip must drop.
    let lightroom = fs::read(fixture("photo_gps_iptc.jpg")).unwrap();
    for field in [
        "tiff:Make",
        "exif:LensModel",
        "xmp:CreatorTool",
        "xmp:CreateDate",
        "exif:DateTimeOriginal",
        "photoshop:DateCreated",
        "dc:creator",
    ] {
        assert!(contains(&lightroom, field), "{field}");
    }
    let exif = read_exif(&lightroom).unwrap();
    for tag in [
        exif::Tag::Make,
        exif::Tag::DateTimeOriginal,
        exif::Tag::Artist,
    ] {
        assert!(exif.get_field(tag, exif::In::PRIMARY).is_some(), "{tag}");
    }
    // Without all four, the selective strip test compares nothing with nothing.
    for name in ["photo_gps.heic", "exif_xmp_text.png", "alpha_exif_xmp.webp"] {
        let m = read_metadata(&fixture(name)).unwrap();
        assert!(
            m.gps.is_some() && m.device.is_some() && m.datetime.is_some() && m.author.is_some(),
            "{name}: {m:?}"
        );
    }
}

#[test]
fn full_strip_removes_all_metadata_and_keeps_pixels() {
    let dir = tempfile::tempdir().unwrap();
    for name in GPS_FIXTURES {
        let out = dir.path().join(name).to_string_lossy().into_owned();
        strip_metadata(&fixture(name), &out).unwrap_or_else(|e| panic!("{name}: {e}"));

        assert_eq!(gps_leaks(&out), Vec::<String>::new(), "{name}");
        let bytes = fs::read(&out).unwrap();
        for text in PERSONAL_TEXT {
            assert!(!contains(&bytes, text), "{name} still contains {text:?}");
        }
        if name.ends_with(".jpg") {
            let jpeg = img_parts::jpeg::Jpeg::from_bytes(bytes.clone().into()).unwrap();
            use img_parts::jpeg::markers::{APP1, APP13, COM};
            assert!(jpeg
                .segments()
                .iter()
                .all(|s| ![APP1, APP13, COM].contains(&s.marker())));
        }
        if decodable(name) {
            let (before, after) = (
                open_image(&fixture(name)).unwrap(),
                open_image(&out).unwrap(),
            );
            assert_eq!(
                (before.width(), before.height()),
                (after.width(), after.height()),
                "{name}"
            );
            assert_eq!(before.color().has_alpha(), after.color().has_alpha());
        }
    }

    let webp = img_parts::webp::WebP::from_bytes(
        fs::read(dir.path().join("alpha_exif_xmp.webp"))
            .unwrap()
            .into(),
    )
    .unwrap();
    assert!(webp.chunks().iter().any(|c| &c.id() == b"ALPH"));
    let png = img_parts::png::Png::from_bytes(
        fs::read(dir.path().join("exif_xmp_text.png"))
            .unwrap()
            .into(),
    )
    .unwrap();
    assert!(png
        .chunks()
        .iter()
        .all(|c| !matches!(&c.kind(), b"tEXt" | b"iTXt" | b"zTXt" | b"eXIf")));
}

fn read_exif(bytes: &[u8]) -> Result<exif::Exif, exif::Error> {
    exif::Reader::new().read_from_container(&mut Cursor::new(bytes))
}

#[test]
fn full_strip_keeps_rotated_photo_upright() {
    use exif::Tag;
    let dir = tempfile::tempdir().unwrap();
    for name in ROTATED {
        let out = dir.path().join(name).to_string_lossy().into_owned();
        strip_metadata(&fixture(name), &out).unwrap_or_else(|e| panic!("{name}: {e}"));

        let bytes = fs::read(&out).unwrap();
        for text in PERSONAL_TEXT {
            assert!(!contains(&bytes, text), "{name} still contains {text:?}");
        }
        assert_eq!(gps_leaks(&out), Vec::<String>::new(), "{name}");
        assert!(!read_metadata(&out).unwrap().has_metadata, "{name}");
        // Orientation is all that is written back (little_exif's HEIF clear
        // also keeps the non-identifying resolution tags).
        let exif = read_exif(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let orientation = exif.get_field(Tag::Orientation, exif::In::PRIMARY);
        assert_eq!(
            orientation.and_then(|f| f.value.get_uint(0)),
            Some(6),
            "{name}"
        );
        let allowed = [
            Tag::Orientation,
            Tag::XResolution,
            Tag::YResolution,
            Tag::ResolutionUnit,
        ];
        assert!(
            exif.fields().all(|f| allowed.contains(&f.tag)),
            "{name}: {:?}",
            exif.fields().map(|f| f.tag).collect::<Vec<_>>()
        );
        if name.ends_with(".jpg") {
            let jpeg = img_parts::jpeg::Jpeg::from_bytes(bytes.clone().into()).unwrap();
            use img_parts::jpeg::markers::{APP1, APP13, COM};
            let markers: Vec<u8> = jpeg.segments().iter().map(|s| s.marker()).collect();
            assert!(!markers.contains(&APP13) && !markers.contains(&COM));
            assert_eq!(markers.iter().filter(|&&m| m == APP1).count(), 1);
        }
        if name.ends_with(".heic") {
            // HEIF viewers rotate by the irot box (angle 3 = 270 ccw), not the Exif.
            let irot = bytes.windows(4).position(|w| w == b"irot").unwrap();
            assert_eq!(bytes[irot + 4], 3);
        }
        if decodable(name) {
            let img = open_image(&out).unwrap().to_rgba8();
            assert_eq!(img.dimensions(), (48, 64), "{name}");
            assert!(is_red(&img, 0.9, 0.05), "{name}: red corner not top-right");
        }
    }
}

#[test]
fn full_strip_writes_no_exif_back_for_unrotated_photos() {
    let dir = tempfile::tempdir().unwrap();
    for name in GPS_FIXTURES.into_iter().filter(|n| !n.ends_with(".heic")) {
        assert!(
            read_exif(&fs::read(fixture(name)).unwrap()).is_ok(),
            "{name}"
        );
        let out = dir.path().join(name).to_string_lossy().into_owned();
        strip_metadata(&fixture(name), &out).unwrap();
        let exif = read_exif(&fs::read(&out).unwrap()).err();
        assert!(
            matches!(exif, Some(exif::Error::NotFound(_))),
            "{name}: {exif:?}"
        );
    }
}

#[test]
fn selective_gps_strip_removes_exif_and_xmp_gps_but_keeps_make() {
    let dir = tempfile::tempdir().unwrap();
    let opts = StripOptions {
        gps: true,
        device: false,
        datetime: false,
        author: false,
    };
    for name in GPS_FIXTURES {
        let out = dir.path().join(name).to_string_lossy().into_owned();
        strip_metadata_selective(&fixture(name), &out, opts)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(gps_leaks(&out), Vec::<String>::new(), "{name}");
        let device = read_metadata(&out).unwrap().device.unwrap_or_default();
        assert!(
            device.contains("TestCam"),
            "{name} lost its Make: {device:?}"
        );

        // Same-format compress falls back to copying the original, then strips in place.
        let copy = dir.path().join(format!("copy_{name}"));
        fs::copy(fixture(name), &copy).unwrap();
        let copy = copy.to_string_lossy();
        strip_gps_in_place(&copy).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(gps_leaks(&copy), Vec::<String>::new(), "in place {name}");
    }
}

/// ImageIO cannot write the Windows Explorer XP tags, so they are added to the
/// Exif of a fixture copy with little_exif, as Explorer stores them: BYTE
/// arrays of UTF-16LE text in IFD0. The caller writes the returned metadata.
fn with_xp_tags(input: &Path) -> little_exif::metadata::Metadata {
    use little_exif::exif_tag::ExifTag;
    use little_exif::ifd::ExifTagGroup;
    let mut meta = little_exif::metadata::Metadata::new_from_path(input).unwrap();
    let xp: Vec<u8> = "Test Author\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    for tag in 0x9c9b..=0x9c9f {
        meta.set_tag(ExifTag::UnknownINT8U(
            xp.clone(),
            tag,
            ExifTagGroup::GENERIC,
        ));
    }
    meta
}

#[test]
fn selective_author_strip_removes_windows_xp_tags_and_free_text() {
    use little_exif::exif_tag::ExifTag;
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("xp.jpg");
    fs::copy(fixture("photo_gps_iptc.jpg"), &input).unwrap();
    let mut meta = with_xp_tags(&input);
    meta.set_tag(ExifTag::ImageDescription("Test Author".into()));
    meta.set_tag(ExifTag::UserComment(b"ASCII\0\0\0Test Author".to_vec()));
    meta.write_to_file(&input).unwrap();

    let free_text = [0x9c9b, 0x9c9c, 0x9c9d, 0x9c9e, 0x9c9f, 0x010e, 0x9286];
    let tags = |path: &Path| -> Vec<u16> {
        read_exif(&fs::read(path).unwrap())
            .unwrap()
            .fields()
            .map(|f| f.tag.number())
            .collect()
    };
    let before = tags(&input);
    assert!(free_text.iter().all(|t| before.contains(t)), "{before:x?}");

    let out = dir.path().join("out.jpg");
    let opts = StripOptions {
        gps: false,
        device: false,
        datetime: false,
        author: true,
    };
    strip_metadata_selective(input.to_str().unwrap(), out.to_str().unwrap(), opts).unwrap();
    let after = tags(&out);
    assert!(!free_text.iter().any(|t| after.contains(t)), "{after:x?}");
    assert!(
        after.contains(&0x010f),
        "Make must survive an author-only strip"
    );
}

#[test]
fn selective_non_gps_strip_works_on_webp_exif_plus_xmp() {
    use exif::{In, Tag};
    let dir = tempfile::tempdir().unwrap();
    let opts = StripOptions {
        gps: false,
        device: true,
        datetime: true,
        author: true,
    };
    let out = dir.path().join("w.webp").to_string_lossy().into_owned();
    strip_metadata_selective(&fixture("alpha_exif_xmp.webp"), &out, opts).unwrap();

    let bytes = fs::read(&out).unwrap();
    let exif = read_exif(&bytes).unwrap();
    assert!(exif.get_field(Tag::Make, In::PRIMARY).is_none());
    assert!(exif.get_field(Tag::Model, In::PRIMARY).is_none());
    assert!(exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_some());
    let webp = img_parts::webp::WebP::from_bytes(bytes.into()).unwrap();
    let ids: Vec<[u8; 4]> = webp.chunks().iter().map(|c| c.id()).collect();
    assert!(ids.contains(b"ALPH") && ids.contains(b"EXIF"), "{ids:?}");
    assert!(!ids.contains(b"XMP "), "{ids:?}");
    let flags = webp
        .chunk_by_id(*b"VP8X")
        .unwrap()
        .content()
        .data()
        .unwrap()[0];
    assert_eq!(flags & 0x0C, 0x08, "VP8X must flag EXIF and no longer XMP");
    assert_eq!(open_image(&out).unwrap().to_rgba8().dimensions(), (64, 48));
}

#[test]
fn selective_device_date_author_strip_drops_xmp_iptc_text_and_keeps_other_categories() {
    let none = StripOptions {
        gps: false,
        device: false,
        datetime: false,
        author: false,
    };
    for opts in [
        StripOptions {
            device: true,
            ..none
        },
        StripOptions {
            datetime: true,
            ..none
        },
        StripOptions {
            author: true,
            ..none
        },
    ] {
        let dir = tempfile::tempdir().unwrap();
        for name in GPS_FIXTURES {
            let out = dir.path().join(name).to_string_lossy().into_owned();
            strip_metadata_selective(&fixture(name), &out, opts)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let bytes = fs::read(&out).unwrap();
            // XMP, IPTC (City, By-line), JPEG COM and PNG tEXt.
            for text in ["x:xmpmeta", "Fakeville", "Fake comment"] {
                assert!(!contains(&bytes, text), "{name} {opts:?} kept {text:?}");
            }
            if name.ends_with(".jpg") {
                let jpeg = img_parts::jpeg::Jpeg::from_bytes(bytes.into()).unwrap();
                use img_parts::jpeg::markers::{APP13, COM};
                assert!(jpeg
                    .segments()
                    .iter()
                    .all(|s| ![APP13, COM].contains(&s.marker())));
            }

            // read_metadata, not the exif crate: little_exif rewrites PNG Exif
            // as a "Raw profile type exif" zTXt chunk only read_metadata parses.
            let (before, after) = (
                read_metadata(&fixture(name)).unwrap(),
                read_metadata(&out).unwrap(),
            );

            // Stripping an already stripped file keeps its Exif: on PNG it
            // now lives in little_exif's zTXt, which must not count as text.
            let again = dir.path().join(format!("again_{name}"));
            let again = again.to_string_lossy();
            strip_metadata_selective(&out, &again, opts).unwrap();
            let again = read_metadata(&again).unwrap();
            assert_eq!(
                (
                    &again.device,
                    &again.datetime,
                    &again.author,
                    again.gps.is_some()
                ),
                (
                    &after.device,
                    &after.datetime,
                    &after.author,
                    after.gps.is_some()
                ),
                "{name} {opts:?} second pass"
            );

            let selected = [opts.device, opts.datetime, opts.author];
            let fields = [
                (before.device, after.device),
                (before.datetime, after.datetime),
                (before.author, after.author),
            ];
            for (strip, (before, after)) in selected.into_iter().zip(fields) {
                let expected = if strip { None } else { before };
                assert_eq!(after, expected, "{name} {opts:?}");
            }
            // The drone's location is only in XMP, so it goes with the packet.
            let exif_gps = before.gps.is_some() && name != "drone_xmp_gps.jpg";
            assert_eq!(after.gps.is_some(), exif_gps, "{name} {opts:?}");
        }
    }
}

#[test]
fn selective_and_compress_gps_strip_cut_trailing_secondary_image() {
    use img_parts::jpeg::{markers::APP2, JpegSegment};
    // Rotated phone photo with an MPF index and, after its EOI, a second JPEG
    // carrying its own Exif Make/Model/GPS and IPTC, like MPF or motion photos.
    let mut primary =
        img_parts::jpeg::Jpeg::from_bytes(fs::read(fixture(PORTRAIT)).unwrap().into()).unwrap();
    let mpf = img_parts::Bytes::from_static(b"MPF\0MM\0\x2a\0\0\0\x08");
    primary
        .segments_mut()
        .insert(1, JpegSegment::new_with_contents(APP2, mpf));
    let mut data = primary.encoder().bytes().to_vec();
    data.extend(fs::read(fixture("photo_gps_iptc.jpg")).unwrap());

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("mpf.jpg");
    fs::write(&input, &data).unwrap();
    let selective = dir.path().join("selective.jpg");
    let opts = StripOptions {
        gps: false,
        device: true,
        datetime: false,
        author: false,
    };
    strip_metadata_selective(input.to_str().unwrap(), selective.to_str().unwrap(), opts).unwrap();
    let in_place = dir.path().join("in_place.jpg");
    fs::write(&in_place, &data).unwrap();
    strip_gps_in_place(in_place.to_str().unwrap()).unwrap();

    for out in [selective, in_place] {
        let bytes = fs::read(&out).unwrap();
        for text in ["TestCam One", "Fakeville", "GPSLatitude", "MPF\0"] {
            assert!(!contains(&bytes, text), "{out:?} kept {text:?}");
        }
        let img = open_image(out.to_str().unwrap()).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (48, 64), "{out:?}");
    }
}

/// drone_xmp_gps.jpg has no Artist or Copyright, so only XPAuthor can name the author.
#[test]
fn read_metadata_reports_windows_xp_author_without_artist() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("xp.jpg");
    fs::copy(fixture("drone_xmp_gps.jpg"), &input).unwrap();
    let path = input.to_str().unwrap();
    assert_eq!(read_metadata(path).unwrap().author, None);

    with_xp_tags(&input).write_to_file(&input).unwrap();
    assert_eq!(
        read_metadata(path).unwrap().author.as_deref(),
        Some("Test Author")
    );
}

#[test]
fn read_metadata_reports_xmp_only_gps() {
    let gps = read_metadata(&fixture("drone_xmp_gps.jpg"))
        .unwrap()
        .gps
        .expect("XMP GPS not reported");
    assert!((gps.latitude - 40.4462).abs() < 1e-4, "{}", gps.latitude);
    assert!((gps.longitude + 3.7083).abs() < 1e-4, "{}", gps.longitude);
}

#[test]
fn compress_with_strip_gps_leaves_no_location() {
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().to_str().unwrap();
    let paths: Vec<String> = GPS_FIXTURES
        .into_iter()
        .filter(|n| decodable(n))
        .map(fixture)
        .collect();
    let results = compress_batch(
        &paths,
        QualityPreset::Balanced,
        None,
        Some(out_dir),
        "_c",
        true,
    );
    for r in results {
        assert_eq!(r.error, None, "{}", r.input_path);
        assert_eq!(
            gps_leaks(&r.output_path),
            Vec::<String>::new(),
            "{}",
            r.input_path
        );
        let ext = Path::new(&r.output_path).extension().unwrap();
        assert_eq!(ext, magic_ext(&fs::read(&r.output_path).unwrap()));
    }
}

#[test]
fn rotated_phone_photo_comes_out_upright() {
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().to_str().unwrap();
    let input = vec![fixture(PORTRAIT)];
    let mut outputs: Vec<(String, (u32, u32))> = [None, Some(OutputFormat::Png)]
        .into_iter()
        .map(|fmt| {
            let r = compress_batch(
                &input,
                QualityPreset::Balanced,
                fmt,
                Some(out_dir),
                "_c",
                false,
            )
            .remove(0);
            assert_eq!(r.error, None);
            (r.output_path, (48, 64))
        })
        .collect();
    let r = resize_batch(
        &input,
        32,
        32,
        ResizeMode::Fit,
        None,
        Some(out_dir),
        false,
        None,
    )
    .remove(0);
    assert_eq!(r.error, None);
    outputs.push((r.output_path, (24, 32)));

    for (path, size) in outputs {
        let img = open_image(&path).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), size, "{path}");
        // The red block is stored top-left; Orientation 6 shows it top-right.
        assert!(is_red(&img, 0.9, 0.05), "{path}: red corner not top-right");
        assert!(!is_red(&img, 0.1, 0.05), "{path}: red at top-left");
    }
}

#[test]
fn resize_output_extension_matches_encoded_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let paths: Vec<String> = GPS_FIXTURES
        .into_iter()
        .chain([PORTRAIT])
        .filter(|n| decodable(n))
        .map(fixture)
        .collect();
    let results = resize_batch(
        &paths,
        32,
        32,
        ResizeMode::Fit,
        Some(QualityPreset::Balanced),
        Some(dir.path().to_str().unwrap()),
        true,
        None,
    );
    for r in results {
        assert_eq!(r.error, None, "{}", r.input_path);
        let ext = Path::new(&r.output_path).extension().unwrap();
        assert_eq!(
            ext,
            magic_ext(&fs::read(&r.output_path).unwrap()),
            "{}",
            r.input_path
        );
        assert_eq!(
            gps_leaks(&r.output_path),
            Vec::<String>::new(),
            "{}",
            r.input_path
        );
    }
}

#[test]
fn avif_from_another_encoder_decodes_and_converts() {
    const AVIF: &str = "photo_svtav1.avif";
    if !decodable(AVIF) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut outputs = vec![fixture(AVIF)];
    // None keeps AVIF (Optimize). ravif writes 10-bit AVIF, which ImageIO hands
    // back packed in 32 bits: reading that buffer as RGBA8 scrambled colours.
    for fmt in [Some(OutputFormat::Jpeg), Some(OutputFormat::Png), None] {
        let r = compress_batch(
            &[fixture(AVIF)],
            QualityPreset::HighQuality,
            fmt,
            Some(dir.path().to_str().unwrap()),
            "_c",
            false,
        )
        .remove(0);
        assert_eq!(r.error, None, "{}", r.output_path);
        outputs.push(r.output_path);
    }
    for path in outputs {
        let img = open_image(&path).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (64, 48), "{path}");
        assert!(is_red(&img, 0.1, 0.1), "{path}: red block lost");
        // Blue 0x3060a0 elsewhere: a channel-order slip would turn it orange.
        let p = img.get_pixel(48, 36);
        assert!(p[2] > p[0] + 80, "{path}: {p:?} is not the blue background");
    }
}

/// JPEG has no alpha: convert, resize and thumbnails blend it over white instead of
/// dropping it, which left clear areas black and hard edges.
#[test]
fn transparent_images_become_jpeg_over_white() {
    use base64::Engine;
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
    // Left to right: clear, half-transparent orange, opaque orange.
    let bands = image::RgbaImage::from_fn(96, 32, |x, _| {
        image::Rgba([200, 100, 50, [0, 128, 255][x as usize / 32]])
    });
    let (png, bmp) = (at("bands.png"), at("bands.bmp"));
    bands.save(&png).unwrap();
    bands.save(&bmp).unwrap();
    let to = |input: &str, fmt| {
        let r = compress_batch(
            &[input.to_string()],
            QualityPreset::HighQuality,
            Some(fmt),
            None,
            "_c",
            false,
        )
        .remove(0);
        assert_eq!(r.error, None, "{input}");
        r.output_path
    };
    let mut inputs = vec![png.clone()];
    if decodable("bands.avif") {
        inputs.push(to(&png, OutputFormat::Avif));
    }
    let mut jpegs = Vec::new();
    for input in &inputs {
        jpegs.push(std::fs::read(to(input, OutputFormat::Jpeg)).unwrap());
        let url = generate_thumbnail(input, 96).unwrap();
        let b64 = url.strip_prefix("data:image/jpeg;base64,").unwrap();
        jpegs.push(
            base64::engine::general_purpose::STANDARD
                .decode(b64)
                .unwrap(),
        );
    }
    // Resize writes JPEG for a BMP, transparent or not.
    let r = resize_batch(&[bmp], 48, 16, ResizeMode::Fit, None, None, false, None).remove(0);
    assert_eq!(r.error, None);
    jpegs.push(std::fs::read(&r.output_path).unwrap());

    for (n, jpeg) in jpegs.iter().enumerate() {
        let img = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
            .unwrap()
            .to_rgb8();
        for (band, want) in [[255, 255, 255], [227, 177, 152], [200, 100, 50]]
            .into_iter()
            .enumerate()
        {
            let got = img.get_pixel(img.width() * (band as u32 * 2 + 1) / 6, img.height() / 2);
            let off = got.0.iter().zip(want).map(|(g, w)| g.abs_diff(w)).max();
            assert!(off <= Some(10), "jpeg {n} band {band}: {got:?}");
        }
    }
}

/// Some programs declare an alpha channel in a 32-bit BMP and leave every alpha byte at 0:
/// the picture is opaque, not blank.
#[test]
fn bmp_with_an_all_zero_alpha_channel_is_opaque() {
    use revault_core::pdf::from_images::{images_to_pdf, ImagesToPdfOptions, PageMargin, PageSize};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("zero_alpha.bmp");
    let (w, h) = (32u32, 32u32);
    // BITMAPFILEHEADER, then a BITMAPV4HEADER with BI_BITFIELDS and an alpha mask.
    let mut bmp = b"BM".to_vec();
    for v in [
        122 + w * h * 4,
        0,
        122,
        108,
        w,
        h,
        32 << 16 | 1,
        3,
        w * h * 4,
    ] {
        bmp.extend(v.to_le_bytes());
    }
    bmp.extend([0; 16]); // resolution and palette counts
    for mask in [0x00ff_0000u32, 0xff00, 0xff, 0xff00_0000] {
        bmp.extend(mask.to_le_bytes());
    }
    bmp.resize(122, 0); // colour space, endpoints and gamma
    bmp.extend([50, 100, 200, 0].repeat((w * h) as usize)); // B, G, R, A
    fs::write(&path, &bmp).unwrap();
    let input = path.to_str().unwrap().to_string();

    let inputs = [input];
    let fmt = Some(OutputFormat::Jpeg);
    let r = compress_batch(&inputs, QualityPreset::HighQuality, fmt, None, "_c", false).remove(0);
    assert_eq!(r.error, None);
    let jpeg = image::open(&r.output_path).unwrap().to_rgb8();
    let got = jpeg.get_pixel(16, 16).0;
    let off = got.iter().zip([200u8, 100, 50]).map(|(g, w)| g.abs_diff(w));
    assert!(off.max() <= Some(5), "JPEG: {got:?}");

    let opts = ImagesToPdfOptions {
        page_size: PageSize::Fit,
        margin: PageMargin::None,
    };
    let pdf = images_to_pdf(&inputs, None, opts).unwrap();
    let doc = lopdf::Document::load(&pdf.output_path).unwrap();
    let pixels = doc
        .objects
        .values()
        .filter_map(|o| o.as_stream().ok())
        .find(|s| s.dict.get(b"Subtype").and_then(|v| v.as_name()).ok() == Some(b"Image"))
        .unwrap()
        .decompressed_content()
        .unwrap();
    assert_eq!(pixels[..3], [200, 100, 50], "PDF");

    // One filled-in alpha byte makes the channel real.
    *bmp.last_mut().unwrap() = 255;
    fs::write(&path, &bmp).unwrap();
    assert!(open_image(&inputs[0]).unwrap().color().has_alpha());
}

/// A white cut-out over white stays white: shrinking before blending mixed the black
/// stored under clear pixels into the edge.
#[test]
fn thumbnail_of_a_cut_out_has_no_dark_outline() {
    use base64::Engine;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut_out.png");
    // 4:1, with the edge in the middle of thumbnail pixel 50.
    let img = image::RgbaImage::from_fn(400, 400, |x, _| {
        image::Rgba([[0; 4], [255; 4]][(x >= 202) as usize])
    });
    img.save(&path).unwrap();
    let url = generate_thumbnail(path.to_str().unwrap(), 100).unwrap();
    let jpeg = base64::engine::general_purpose::STANDARD
        .decode(url.strip_prefix("data:image/jpeg;base64,").unwrap())
        .unwrap();
    let thumb = image::load_from_memory(&jpeg).unwrap().to_luma8();
    assert_eq!(thumb.dimensions(), (100, 100));
    let darkest = thumb.pixels().map(|p| p.0[0]).min();
    assert!(darkest >= Some(250), "{darkest:?}");
}

#[test]
fn cmyk_jpeg_decodes_and_converts_through_its_profile() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture("cmyk_generic.jpg");
    let converted = compress_batch(
        std::slice::from_ref(&input),
        QualityPreset::HighQuality,
        Some(OutputFormat::Png),
        Some(dir.path().to_str().unwrap()),
        "_c",
        false,
    )
    .remove(0);
    assert_eq!(converted.error, None);
    // The CMYK profile cannot describe RGB output: it must not be copied.
    let png = fs::read(&converted.output_path).unwrap();
    assert!(!contains(&png, "iCCP"), "CMYK profile copied into the PNG");

    // Reference: ColorSync's own sRGB conversion of the fixture (`sips -m`
    // sRGB Profile), background and red block. The image crate's profile-blind
    // CMYK conversion gave (35, 101, 242) for the background.
    for path in [input, converted.output_path] {
        let img = open_image(&path).unwrap().to_rgb8();
        for ((x, y), want) in [((48, 36), [48, 94, 151]), ((4, 4), [220, 74, 48])] {
            let got = img.get_pixel(x, y).0;
            let off = got.iter().zip(want).map(|(g, w)| g.abs_diff(w)).max();
            assert!(
                off <= Some(3),
                "{path} ({x}, {y}) is {got:?}, ColorSync gives {want:?}"
            );
        }
    }
}

/// Both GPS strips on every corpus photo with a location (Exif or XMP). Only
/// `photos/`, as `sources/` keeps raw downloads (one a WebP named `.jpg`), and
/// not `photos/edge/`, broken files with no GPS whose contract is a clean error.
///   REVAULT_TEST_MEDIA=<corpus dir> cargo test -p revault-core --test image_fixtures -- --ignored corpus
#[test]
#[ignore = "needs the real-media corpus (REVAULT_TEST_MEDIA)"]
fn corpus_gps_strip_leaves_no_location() {
    let root = std::env::var("REVAULT_TEST_MEDIA").expect("set REVAULT_TEST_MEDIA") + "/photos";
    let dir = tempfile::tempdir().unwrap();
    let opts = StripOptions {
        gps: true,
        device: false,
        datetime: false,
        author: false,
    };
    let (mut stripped, mut failures) = (0, Vec::new());
    for (i, img) in scan_folder(&root, true).unwrap().images.iter().enumerate() {
        let supported = ["jpg", "jpeg", "heic", "heif", "png", "webp"];
        if !supported.contains(&img.extension.as_str())
            || img.relative_path.starts_with("edge")
            || gps_leaks(&img.path).is_empty()
        {
            continue;
        }
        let in_place = dir.path().join(format!("{i}.{}", img.extension));
        fs::copy(&img.path, &in_place).unwrap();
        let in_place = in_place.to_string_lossy().into_owned();
        let selective = dir.path().join(format!("{i}_selective.{}", img.extension));
        let selective = selective.to_string_lossy().into_owned();
        let results = [
            strip_gps_in_place(&in_place).map(|_| in_place),
            strip_metadata_selective(&img.path, &selective, opts).map(|_| selective),
        ];
        for result in results {
            match result.map(|out| gps_leaks(&out)) {
                Ok(leaks) if leaks.is_empty() => {}
                Ok(leaks) => failures.push(format!("{}: {leaks:?}", img.relative_path)),
                Err(e) => failures.push(format!("{}: {e}", img.relative_path)),
            }
        }
        stripped += 1;
    }
    eprintln!("{stripped} corpus photos with GPS stripped by both paths");
    assert!(stripped > 0, "no photo with GPS under {root}");
    assert_eq!(failures, Vec::<String>::new());
}
