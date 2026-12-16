//! The one error every Tauri command returns (ARCHITECTURE.md, Key decisions).
//! Core keeps its two internal families (`Box<dyn Error>`, `String`); they
//! convert here, at the boundary. Only the cancellable jobs build
//! `Error::Cancelled` themselves.

use serde::Serialize;

/// Wire shape: `{"kind":"cancelled"}` or `{"kind":"failed","message":"..."}`.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "snake_case")]
pub enum Error {
    Cancelled,
    Failed(String),
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Error::Failed(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Error::Failed(message.to_string())
    }
}

impl From<Box<dyn std::error::Error>> for Error {
    fn from(e: Box<dyn std::error::Error>) -> Self {
        Error::Failed(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_to_the_ipc_wire_shape() {
        assert_eq!(
            serde_json::to_string(&Error::Cancelled).unwrap(),
            r#"{"kind":"cancelled"}"#
        );
        assert_eq!(
            serde_json::to_string(&Error::Failed("disk full".into())).unwrap(),
            r#"{"kind":"failed","message":"disk full"}"#
        );
    }

    #[test]
    fn conversions_are_failures() {
        let boxed: Box<dyn std::error::Error> = "bad pdf".into();
        assert_eq!(Error::from(boxed), Error::Failed("bad pdf".into()));
        assert_eq!(Error::from("x"), Error::Failed("x".into()));
        assert_eq!(Error::from("y".to_string()), Error::Failed("y".into()));
    }
}
