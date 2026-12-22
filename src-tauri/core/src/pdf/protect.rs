//! Protect adds an AES-256 (PDF 2.0, R6) open password; Unlock writes a
//! decrypted copy of a PDF the user can open. Passwords are never logged,
//! stored or put in an error message.
use super::merge_split::MergeResult;
use crate::image::io::checked_size;
use crate::paths::{output_path, validate_input_path};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::encryption::DecryptionError;
use lopdf::xref::{XrefEntry, XrefRecovery};
use lopdf::{
    Document, EncryptionState, EncryptionVersion, LoadOptions, Object, ObjectId, Permissions,
    Stream, StringFormat,
};
use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

pub fn protect_pdf(
    input: &str,
    password: &str,
    output_dir: Option<&str>,
) -> Result<MergeResult, Box<dyn Error>> {
    if password.is_empty() {
        return Err("Enter a password".into());
    }
    validate_input_path(input, false)?;
    checked_size(input)?;
    let mut doc = super::load(input)?;
    // was_encrypted: lopdf decrypts an empty-user-password file on load.
    if doc.was_encrypted() {
        return Err(super::PASSWORD_PROTECTED.into());
    }
    if is_incomplete(&mut doc) {
        return Err("This file is not a valid PDF or is corrupted".into());
    }

    // 32 bytes of file key, 16 for the owner password, 16 for a missing /ID.
    // Every permission is granted, so the owner password would unlock nothing
    // the user password doesn't; it only has to be unguessable (an empty one
    // would open the file).
    let mut random = [0u8; 64];
    getrandom::fill(&mut random)?;
    let owner: String = random[32..48].iter().map(|b| format!("{b:02x}")).collect();
    if !doc.trailer.has(b"ID") {
        let id = Object::String(random[48..].to_vec(), StringFormat::Hexadecimal);
        doc.trailer.set("ID", vec![id.clone(), id]);
    }
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &random[..32],
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: &owner,
        user_password: password,
        permissions: Permissions::all(),
    })
    // With these fixed inputs only the password can be rejected (SASLprep
    // forbids control characters and the like).
    .map_err(|_| "This password contains characters a PDF password can't use")?;

    let plain = doc.objects.clone();
    doc.encrypt(&state)?;
    let mut buffer = Vec::new();
    doc.save_to(&mut buffer)?;
    let reopened = reopen_checked(&buffer, password, &plain)?;
    write_new(
        input,
        output_dir,
        "protected",
        &buffer,
        reopened.get_pages().len(),
    )
}

// lopdf only logs what it can't read, and the copy would silently lack it: a page, a member the
// cross-reference data places in an object stream, or, when that data had to be rebuilt (a file
// cut short), anything still referenced. In an intact file a reference to nothing is legal.
fn is_incomplete(doc: &mut Document) -> bool {
    let rebuilt = doc.xref_recovery == Some(XrefRecovery::Reconstructed);
    let used = if rebuilt {
        doc.traverse_objects(|_| {})
    } else {
        doc.page_iter().collect()
    };
    let packed = doc
        .reference_table
        .entries
        .iter()
        .filter(|(_, entry)| matches!(entry, XrefEntry::Compressed { .. }))
        .map(|(&id, _)| (id, 0));
    doc.get_pages().is_empty() || used.into_iter().chain(packed).any(|id| !doc.has_object(id))
}

// lopdf has shipped encryption bugs that corrupt output silently (#603, #623): reopen the exact
// bytes about to be written and require every object back unchanged.
fn reopen_checked(
    buffer: &[u8],
    password: &str,
    plain: &BTreeMap<ObjectId, Object>,
) -> Result<Document, Box<dyn Error>> {
    let reopened = Document::load_mem_with_options(buffer, LoadOptions::with_password(password))?;
    if saved_objects(&reopened.objects) != saved_objects(plain) {
        return Err("Protecting this PDF failed a safety check — nothing was written".into());
    }
    Ok(reopened)
}

pub fn unlock_pdf(
    input: &str,
    password: &str,
    output_dir: Option<&str>,
) -> Result<MergeResult, Box<dyn Error>> {
    validate_input_path(input, false)?;
    checked_size(input)?;
    let mut doc = Document::load_with_password(input, password).map_err(|e| -> Box<dyn Error> {
        match e {
            lopdf::Error::InvalidPassword
            | lopdf::Error::Decryption(DecryptionError::IncorrectPassword) => {
                "Wrong password".into()
            }
            lopdf::Error::Decryption(_) | lopdf::Error::UnsupportedSecurityHandler(_) => {
                "This PDF uses an encryption method ReVault can't remove".into()
            }
            e => super::load_error(e).into(),
        }
    })?;
    super::require_whole(&mut doc)?;
    if !doc.was_encrypted() {
        return Err("This PDF is not password-protected".into());
    }
    let mut buffer = Vec::new();
    // A full save never re-encrypts: lopdf only reuses the loaded encryption
    // for incremental saves.
    doc.save_to(&mut buffer)?;
    write_new(
        input,
        output_dir,
        "unlocked",
        &buffer,
        doc.get_pages().len(),
    )
}

// What a save writes. lopdf never copies these three containers forward: the cross-reference
// stream is rebuilt, a linearization dictionary would be stale, and the members of an object
// stream (most PDF 1.5+ files) are loaded, encrypted and written as objects of their own.
fn saved_objects(objects: &BTreeMap<ObjectId, Object>) -> Vec<(&ObjectId, &Object)> {
    objects
        .iter()
        .filter(|(_, o)| !matches!(o.type_name(), Ok(b"XRef" | b"ObjStm" | b"Linearized")))
        .collect()
}

pub(super) fn streams_inflate(doc: &Document) -> bool {
    let mut streams = doc.objects.values().filter_map(|o| o.as_stream().ok());
    streams.all(inflates)
}

fn inflates(stream: &Stream) -> bool {
    let flate = matches!(
        stream.filters().ok().and_then(|f| f.first().copied()),
        Some(b"FlateDecode" | b"Fl")
    );
    !flate
        || stream.content.is_empty()
        || flate2::read::ZlibDecoder::new(&stream.content[..])
            .read(&mut [0u8; 1])
            .is_ok()
}

fn write_new(
    input: &str,
    output_dir: Option<&str>,
    suffix: &str,
    bytes: &[u8],
    page_count: usize,
) -> Result<MergeResult, Box<dyn Error>> {
    let suffix = format!("_{suffix}");
    let output = output_path(
        Path::new(input),
        output_dir,
        &suffix,
        "pdf",
        &mut HashSet::new(),
    )?;
    crate::paths::write_new(&output, bytes)?;
    Ok(MergeResult {
        output_path: output.to_string_lossy().into_owned(),
        output_size: bytes.len() as u64,
        page_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    const PW: &str = "correct horse";

    // Two pages with Flate content markers, an Info string and an image whose
    // stream dictionary holds a string (the shape lopdf #603 corrupted).
    fn write_doc(dir: &Path) -> String {
        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        let image_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 2, "Height" => 1,
                "BitsPerComponent" => 1,
                "ColorSpace" => vec!["Indexed".into(), "DeviceRGB".into(), 1.into(),
                    Object::string_literal(vec![0x28, 0xaf, 0xb9, 0xff, 0xff, 0xff])],
            },
            vec![0x40],
        ));
        let kids: Vec<Object> = (1..=2)
            .map(|n| {
                let mut content =
                    Stream::new(dictionary! {}, format!("BT (MARK-{n}) Tj ET").into_bytes());
                content.compress().unwrap();
                let content_id = doc.add_object(content);
                doc.add_object(dictionary! {
                    "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
                    "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
                    "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => image_id } },
                })
                .into()
            })
            .collect();
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 2 }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let info_id =
            doc.add_object(dictionary! { "Author" => Object::string_literal("Test Author") });
        doc.trailer.set("Info", info_id);
        let path = dir.join("doc.pdf");
        doc.save(&path).unwrap();
        path.to_str().unwrap().to_string()
    }

    fn has(path: &str, needle: &[u8]) -> bool {
        std::fs::read(path)
            .unwrap()
            .windows(needle.len())
            .any(|w| w == needle)
    }

    #[test]
    fn protect_then_unlock_round_trips_every_object() {
        let dir = tempfile::tempdir().unwrap();
        let input = write_doc(dir.path());
        let original = Document::load(&input).unwrap().objects;

        let protected = protect_pdf(&input, PW, None).unwrap();
        assert!(protected.output_path.ends_with("doc_protected.pdf"));
        assert_eq!(protected.page_count, 2);
        assert!(!has(&protected.output_path, b"Test Author"));
        assert!(has(&protected.output_path, b"/V 5"));
        assert!(Document::load(&protected.output_path)
            .unwrap()
            .is_encrypted());

        let unlocked = unlock_pdf(&protected.output_path, PW, None).unwrap();
        assert!(unlocked.output_path.ends_with("doc_protected_unlocked.pdf"));
        let doc = Document::load(&unlocked.output_path).unwrap();
        assert!(!doc.is_encrypted() && !doc.was_encrypted());
        assert_eq!(saved_objects(&doc.objects), saved_objects(&original));
    }

    // The layout Word, Acrobat and most PDF 1.5+ writers use (the IRS W-4): objects packed in
    // object streams, plus the dictionary of a linearized ("fast web view") file.
    fn write_modern_doc(dir: &Path) -> String {
        let mut doc = Document::load(write_doc(dir)).unwrap();
        doc.add_object(dictionary! { "Linearized" => 1 });
        let path = dir.join("modern.pdf");
        doc.save_modern(&mut std::fs::File::create(&path).unwrap())
            .unwrap();
        path.to_str().unwrap().to_string()
    }

    #[test]
    fn protect_keeps_every_object_of_a_pdf_with_object_streams() {
        let dir = tempfile::tempdir().unwrap();
        let input = write_modern_doc(dir.path());
        let original = Document::load(&input).unwrap().objects;
        for kind in [b"ObjStm".as_slice(), b"Linearized"] {
            assert!(original.values().any(|o| o.type_name().ok() == Some(kind)));
        }

        let protected = protect_pdf(&input, PW, None).unwrap();
        assert_eq!(protected.page_count, 2);
        assert!(!has(&protected.output_path, b"Test Author"));

        let unlocked = unlock_pdf(&protected.output_path, PW, None).unwrap();
        let doc = Document::load(&unlocked.output_path).unwrap();
        assert_eq!(saved_objects(&doc.objects), saved_objects(&original));
    }

    #[test]
    fn protect_refuses_an_object_stream_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let input = write_modern_doc(dir.path());
        let mut raw = std::fs::read(&input).unwrap();
        let find = |from: usize, needle: &[u8]| {
            let mut windows = raw[from..].windows(needle.len());
            from + windows.position(|w| w == needle).unwrap()
        };
        let members = find(find(0, b"/ObjStm"), b"stream\n") + b"stream\n".len();
        raw[members..members + 20].fill(0xff);
        std::fs::write(&input, raw).unwrap();

        let err = protect_pdf(&input, PW, None).unwrap_err();
        assert!(err.to_string().contains("corrupted"), "{err}");
        assert!(!dir.path().join("modern_protected.pdf").exists());
    }

    #[test]
    fn protect_refuses_missing_pages_and_truncated_files() {
        let dir = tempfile::tempdir().unwrap();
        let input = write_doc(dir.path());
        let doc = Document::load(&input).unwrap();
        let page = doc.get_pages()[&2];
        let tree = doc.catalog().unwrap().get(b"Pages").unwrap();
        let content = doc.get_page_contents(page)[0];
        for (lost, cut_short, refused) in [
            (tree.as_reference().ok(), false, true),
            (Some(page), false, true),
            (Some(content), false, false), // legal: reads as null
            (Some(content), true, true),
            (None, true, false), // only the end marker is gone
        ] {
            let mut damaged = doc.clone();
            lost.map(|id| damaged.objects.remove(&id));
            let mut raw = Vec::new();
            damaged.save_to(&mut raw).unwrap();
            if cut_short {
                raw.truncate(raw.windows(9).rposition(|w| w == b"startxref").unwrap());
            }
            std::fs::write(&input, raw).unwrap();
            let out = dir.path().join("doc_protected.pdf");
            let result = protect_pdf(&input, PW, None).map_err(|e| e.to_string());
            let damaged = result.is_err_and(|e| e.contains("corrupted"));
            assert_eq!(
                (damaged, out.exists()),
                (refused, !refused),
                "{lost:?} {cut_short}"
            );
            let _ = std::fs::remove_file(out);
        }
    }

    #[test]
    fn reopen_check_refuses_a_lost_or_changed_object() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::load(write_modern_doc(dir.path())).unwrap();
        let plain = doc.objects.clone();
        let check = |doc: &mut Document| {
            let mut buffer = Vec::new();
            doc.save_to(&mut buffer).unwrap();
            reopen_checked(&buffer, "", &plain).map(|_| ())
        };
        check(&mut doc).unwrap();

        let info = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
        let author = Object::string_literal("Test Buthor");
        doc.get_dictionary_mut(info).unwrap().set("Author", author);
        assert!(check(&mut doc).is_err());
        doc.objects.remove(&info);
        assert!(check(&mut doc).is_err());
    }

    #[test]
    fn protect_rejects_empty_password_and_protected_input() {
        let dir = tempfile::tempdir().unwrap();
        let input = write_doc(dir.path());
        assert_eq!(
            protect_pdf(&input, "", None).unwrap_err().to_string(),
            "Enter a password"
        );
        let err = protect_pdf(&input, "bell\u{7}", None).unwrap_err();
        assert!(err.to_string().contains("characters"), "{err}");
        let protected = protect_pdf(&input, PW, None).unwrap();
        let err = protect_pdf(&protected.output_path, PW, None).unwrap_err();
        assert!(err.to_string().contains("password-protected"));
    }

    #[test]
    fn unlock_errors_are_clear_and_never_echo_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let input = write_doc(dir.path());
        let protected = protect_pdf(&input, PW, None).unwrap();
        let wrong = "wrong-secret-123";
        let err = unlock_pdf(&protected.output_path, wrong, None)
            .unwrap_err()
            .to_string();
        assert_eq!(err, "Wrong password");
        let err = unlock_pdf(&input, wrong, None).unwrap_err().to_string();
        assert_eq!(err, "This PDF is not password-protected");
        assert!(!dir.path().join("doc_protected_unlocked.pdf").exists());
    }

    #[test]
    fn outputs_never_clobber_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let input = write_doc(dir.path());
        std::fs::write(dir.path().join("doc_protected.pdf"), b"existing").unwrap();
        let out = protect_pdf(&input, PW, None).unwrap();
        assert!(out.output_path.ends_with("doc_protected_2.pdf"));
        assert_eq!(
            std::fs::read(dir.path().join("doc_protected.pdf")).unwrap(),
            b"existing"
        );
    }

    // lopdf #623: Identity (or absent) StmF/StrF used to fall back to RC4 and
    // turn plaintext into garbage on decrypt.
    #[test]
    fn unlock_keeps_identity_filtered_strings() {
        let dir = tempfile::tempdir().unwrap();
        let input = write_doc(dir.path());
        let mut doc = Document::load(&input).unwrap();
        let original = doc.objects.clone();
        let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
        let state = EncryptionState::try_from(EncryptionVersion::V5 {
            encrypt_metadata: true,
            crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
            file_encryption_key: &[7; 32],
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"Identity".to_vec(),
            owner_password: "owner",
            user_password: PW,
            permissions: Permissions::all(),
        })
        .unwrap();
        doc.encrypt(&state).unwrap();
        let path = dir.path().join("identity.pdf");
        doc.save(&path).unwrap();
        assert!(has(path.to_str().unwrap(), b"Test Author"));

        let out = unlock_pdf(path.to_str().unwrap(), PW, None).unwrap();
        let doc = Document::load(&out.output_path).unwrap();
        assert_eq!(saved_objects(&doc.objects), saved_objects(&original));
    }

    // lopdf opens a restriction-only PDF by itself, and keeps the ciphertext
    // of what it fails to decrypt; saved without /Encrypt, that is lost.
    #[test]
    fn no_tool_saves_leftover_ciphertext_as_plain_content() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::load(write_doc(dir.path())).unwrap();
        let mut content = Stream::new(dictionary! {}, b"0 0 50 50 re f\n".repeat(20));
        content.compress().unwrap();
        let content_id = doc.get_page_contents(doc.get_pages()[&1])[0];
        doc.objects.insert(content_id, content.into());
        let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
        let state = EncryptionState::try_from(EncryptionVersion::V5 {
            encrypt_metadata: true,
            crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
            file_encryption_key: &[7; 32],
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"StdCF".to_vec(),
            owner_password: "owner",
            user_password: "",
            permissions: Permissions::all(),
        })
        .unwrap();
        doc.encrypt(&state).unwrap();
        let path = dir.path().join("restricted.pdf");
        doc.save(&path).unwrap();
        let input = path.to_str().unwrap();
        crate::pdf::load(input).unwrap();

        let stream = doc.get_object_mut(content_id).unwrap();
        let stream = stream.as_stream_mut().unwrap();
        let mut cut = stream.content.clone();
        cut.pop();
        stream.set_content(cut);
        doc.save(&path).unwrap();
        assert_eq!(crate::pdf::load(input).unwrap_err(), crate::pdf::DAMAGED);
        assert!(unlock_pdf(input, "", None).is_err());
    }

    #[test]
    fn inflates_rejects_leftover_ciphertext() {
        let mut ok = Stream::new(dictionary! {}, b"BT (x) Tj ET".to_vec());
        ok.compress().unwrap();
        assert!(inflates(&ok));
        let garbage = Stream::new(dictionary! { "Filter" => "FlateDecode" }, vec![0x13; 32]);
        assert!(!inflates(&garbage));
        assert!(inflates(&Stream::new(dictionary! {}, vec![0x13; 32])));
    }
}
