//! `info.json` handling for Factorio saves.
//!
//! On Factorio 2.x the archive member `info.json` is a stub payload holding
//! the literal bytes `null\n` (5 bytes); richer metadata lives in
//! `description.json` and the binary members. `InfoJson::parse` accepts both
//! the stub payload and (best-effort) small JSON objects, so older saves with
//! real `info.json` payloads still work.

#[derive(Debug, thiserror::Error)]
pub enum InfoJsonError {
    #[error("invalid utf-8")]
    InvalidUtf8,
    #[error("unrecognized info.json payload")]
    Unrecognized,
}

/// A parsed view of the `info.json` member.
#[derive(Debug, Clone, PartialEq)]
pub struct InfoJson {
    /// True when the payload is the Factorio ≥ 2.0 stub payload (`null`).
    pub is_null: bool,
    /// The raw payload, trimmed of surrounding whitespace.
    pub raw: String,
}

impl InfoJson {
    /// Parses the raw bytes of `info.json`.
    pub fn parse(raw: &[u8]) -> Result<Self, InfoJsonError> {
        let text = std::str::from_utf8(raw).map_err(|_| InfoJsonError::InvalidUtf8)?;
        let trimmed = text.trim();
        if trimmed == "null" {
            return Ok(InfoJson {
                is_null: true,
                raw: trimmed.to_string(),
            });
        }
        // Best-effort: any small JSON object is accepted as "rich" info.
        let t = trimmed.as_bytes();
        if t.first() == Some(&b'{') && t.last() == Some(&b'}') {
            return Ok(InfoJson {
                is_null: false,
                raw: trimmed.to_string(),
            });
        }
        Err(InfoJsonError::Unrecognized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_null_stub_payload() {
        let info = InfoJson::parse(b"null\n").unwrap();
        assert!(info.is_null);
        assert_eq!(info.raw, "null");
    }

    #[test]
    fn test_rich_json_accepted() {
        let info = InfoJson::parse(br#"{"campaign": "my-save"}"#).unwrap();
        assert!(!info.is_null);
    }

    #[test]
    fn test_garbage_rejected() {
        assert!(InfoJson::parse(b"\xff\xfe").is_err());
        assert!(InfoJson::parse(b"junk").is_err());
    }
}
