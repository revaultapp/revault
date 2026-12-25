//! Read-only resources: what this server can do right now, and the usage guide. Plus the
//! `resource_link` blocks that point a client at the files a tool wrote.

use crate::{engines, sanitize, server::ReVault};
use rmcp::model::{ReadResourceResult, Resource, ResourceContents};
use serde_json::json;
use std::path::Path;

pub(crate) const CAPABILITIES: &str = "revault://capabilities";
pub(crate) const GUIDE: &str = "revault://guide";

/// SKILL.md: when to use which tool, and the safe flows. Also an Agent Skill on disk.
const GUIDE_TEXT: &str = include_str!("../SKILL.md");

/// Links per result: enough to open the new files, without flooding the model's context.
const MAX_LINKS: usize = 20;

pub(crate) fn list() -> Vec<Resource> {
    vec![
        Resource::new(CAPABILITIES, "capabilities")
            .with_title("What ReVault can do here")
            .with_description(
                "Allowed folders, read-only mode, limits, which engines are installed and the \
                 formats read and written. Read it before planning a job.",
            )
            .with_mime_type("application/json"),
        Resource::new(GUIDE, "guide")
            .with_title("How to use ReVault's tools")
            .with_description("Which tool fits which request, and the safe order of steps.")
            .with_mime_type("text/markdown"),
    ]
}

// The operating system decodes HEIC and AVIF, and Linux has nothing for it (core's `image::heic`).
#[cfg(any(target_os = "macos", target_os = "windows"))]
const IMAGE_READ: &[&str] = &[
    "jpeg", "png", "webp", "avif", "heic", "tiff", "bmp", "gif", "jxl",
];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const IMAGE_READ: &[&str] = &["jpeg", "png", "webp", "tiff", "bmp", "gif", "jxl"];

pub(crate) fn read(server: &ReVault, uri: &str) -> Option<ReadResourceResult> {
    let contents = match uri {
        CAPABILITIES => {
            let mut value = json!({
                "version": server.version,
                "allowed_folders": server.jail.0.iter().map(|r| r.display().to_string()).collect::<Vec<_>>(),
                "read_only": server.is_read_only(),
                "limits": {
                    "files_per_call": revault_core::open::MAX_OPEN_PATHS,
                    "input_gb_per_call": crate::jail::MAX_CALL_BYTES >> 30,
                    "jobs_at_once": 1,
                    "calls_waiting": crate::server::MAX_WAITING,
                },
                "engines": {
                    "ffmpeg": engines::require_ffmpeg().is_ok(),
                    "gifski": engines::require_gifski().is_ok(),
                    "ocr_models": engines::require_ocr_models().is_ok(),
                    "pdfium": engines::pdfium_dir().is_ok(),
                },
                "image_formats": {
                    "read": IMAGE_READ,
                    "write": ["jpeg", "png", "webp", "avif"],
                },
                "never": ["delete", "overwrite", "network", "download", "ask for a password"],
            });
            sanitize::clean_value(&mut value);
            let mut text = ResourceContents::text(value.to_string(), uri);
            if let ResourceContents::TextResourceContents { mime_type, .. } = &mut text {
                *mime_type = Some("application/json".into());
            }
            text
        }
        GUIDE => {
            let mut text = ResourceContents::text(GUIDE_TEXT, uri);
            if let ResourceContents::TextResourceContents { mime_type, .. } = &mut text {
                *mime_type = Some("text/markdown".into());
            }
            text
        }
        _ => return None,
    };
    Some(ReadResourceResult::new(vec![contents]))
}

/// `file://` URI of an absolute path, percent-encoded (RFC 8089).
pub(crate) fn file_uri(path: &str) -> String {
    // `\\?\UNC\host\share` (a network share) is `file://host/share`.
    let path = match path.strip_prefix(r"\\?\UNC\") {
        Some(unc) => format!("//{unc}"),
        None => path.trim_start_matches(r"\\?\").to_owned(),
    }
    .replace('\\', "/");
    let mut uri = String::from(match () {
        _ if path.starts_with("//") => "file:",
        _ if path.starts_with('/') => "file://",
        _ => "file:///",
    });
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~:".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

/// One `resource_link` per written file, at most [`MAX_LINKS`].
pub(crate) fn links(written: &[String]) -> Vec<Resource> {
    written
        .iter()
        .take(MAX_LINKS)
        .map(|path| {
            let name = Path::new(path)
                .file_name()
                .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
            // Results were cleaned before this point: undo the escapes so the URI names the real file.
            Resource::new(
                file_uri(&sanitize::unescape(path)),
                sanitize::clean(&name).into_owned(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_are_encoded_and_portable() {
        assert_eq!(file_uri("/a b/ñ#1.png"), "file:///a%20b/%C3%B1%231.png");
        assert_eq!(file_uri(r"\\?\C:\Fotos\x.jpg"), "file:///C:/Fotos/x.jpg");
        assert_eq!(
            file_uri(r"\\?\UNC\nas\fotos\x.jpg"),
            "file://nas/fotos/x.jpg"
        );
        assert_eq!(file_uri("/x\u{202E}y"), "file:///x%E2%80%AEy");
        let many: Vec<String> = (0..30).map(|i| format!("/o/{i}.png")).collect();
        assert_eq!(links(&many).len(), MAX_LINKS);
        assert_eq!(links(&many[..1])[0].name, "0.png");
        let escaped = [crate::sanitize::clean("/o/x\u{202E}y.png").into_owned()];
        assert_eq!(links(&escaped)[0].uri, "file:///o/x%E2%80%AEy.png");
    }

    #[test]
    fn capabilities_and_guide_are_readable_and_nothing_else() {
        let f = crate::server::testing::fixture();
        assert_eq!(list().len(), 2);
        let caps = read(&f.server, CAPABILITIES).unwrap();
        let ResourceContents::TextResourceContents {
            text, mime_type, ..
        } = &caps.contents[0]
        else {
            panic!("text expected");
        };
        assert_eq!(mime_type.as_deref(), Some("application/json"));
        let value: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(value["read_only"], false);
        assert_eq!(value["allowed_folders"].as_array().unwrap().len(), 1);
        assert!(read(&f.server, GUIDE).is_some());
        assert!(read(&f.server, "file:///etc/passwd").is_none());
    }
}
