//! Lenient parser for the save's `description.json` member.
//!
//! Fixture payload (Factorio 2.1.25):
//! ```json
//! {
//!   "order": "a",
//!   "multiplayer-compatible": true,
//!   "is-main-game": true
//! }
//! ```
//! We deliberately avoid a real JSON crate; a tiny recursive scalar-object
//! scanner is enough for this flat document and keeps the dependency tree
//! lean. Unknown keys are preserved in `extra`.

use std::collections::BTreeMap;

#[derive(Debug, thiserror::Error)]
pub enum DescriptionError {
    #[error("not a JSON object")]
    NotAnObject,
    #[error("parse error at byte {0}")]
    Syntax(usize),
}

/// A scalar JSON value relevant to save descriptions.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Str(String),
    Bool(bool),
    Num(f64),
}

impl std::fmt::Display for JsonValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JsonValue::Str(s) => write!(f, "{s}"),
            JsonValue::Bool(b) => write!(f, "{b}"),
            JsonValue::Num(n) => write!(f, "{n}"),
        }
    }
}

/// Parsed `description.json`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Description {
    /// `"order"` — sort key used by the save-game list.
    pub order: Option<String>,
    /// `"multiplayer-compatible"`.
    pub multiplayer_compatible: Option<bool>,
    /// `"is-main-game"`.
    pub is_main_game: Option<bool>,
    /// Any other scalar members, in document order.
    pub extra: BTreeMap<String, JsonValue>,
}

impl Description {
    /// Parses a description document from raw bytes.
    pub fn parse(raw: &[u8]) -> Result<Self, DescriptionError> {
        let text = std::str::from_utf8(raw)
            .map_err(|_| DescriptionError::Syntax(0))?;
        let b = text.as_bytes();
        let mut i = 0usize;

        skip_ws(b, &mut i);
        if b.get(i) != Some(&b'{') {
            return Err(DescriptionError::NotAnObject);
        }
        i += 1;

        let mut out = Description::default();
        loop {
            skip_ws(b, &mut i);
            if b.get(i) == Some(&b'}') {
                break;
            }
            let key = parse_string(b, &mut i)?;
            skip_ws(b, &mut i);
            if b.get(i) != Some(&b':') {
                return Err(DescriptionError::Syntax(i));
            }
            i += 1;
            skip_ws(b, &mut i);
            let value = parse_scalar(b, &mut i)?;
            match key.as_str() {
                "order" => out.order = Some(match value {
                    JsonValue::Str(s) => s,
                    other => other.to_string(),
                }),
                "multiplayer-compatible" => {
                    out.multiplayer_compatible = bool_of(&value)
                }
                "is-main-game" => out.is_main_game = bool_of(&value),
                _ => {
                    out.extra.insert(key, value);
                }
            }
            skip_ws(b, &mut i);
            match b.get(i) {
                Some(&b',') => {
                    i += 1;
                }
                Some(&b'}') => break,
                _ => return Err(DescriptionError::Syntax(i)),
            }
        }
        Ok(out)
    }
}

fn bool_of(v: &JsonValue) -> Option<bool> {
    match v {
        JsonValue::Bool(b) => Some(*b),
        _ => None,
    }
}

fn skip_ws(b: &[u8], i: &mut usize) {
    while matches!(b.get(*i), Some(&b' ') | Some(&b'\t') | Some(&b'\n') | Some(&b'\r')) {
        *i += 1;
    }
}

fn parse_string(b: &[u8], i: &mut usize) -> Result<String, DescriptionError> {
    if b.get(*i) != Some(&b'"') {
        return Err(DescriptionError::Syntax(*i));
    }
    *i += 1;
    let mut s = String::new();
    while let Some(&c) = b.get(*i) {
        match c {
            b'"' => {
                *i += 1;
                return Ok(s);
            }
            b'\\' => {
                // minimal escape handling: \" \\ \/ \b \f \n \r \t \uXXXX
                *i += 1;
                match b.get(*i) {
                    Some(&e) => {
                        *i += 1;
                        match e {
                            b'"' => s.push('"'),
                            b'\\' => s.push('\\'),
                            b'/' => s.push('/'),
                            b'b' => s.push('\u{8}'),
                            b'f' => s.push('\u{c}'),
                            b'n' => s.push('\n'),
                            b'r' => s.push('\r'),
                            b't' => s.push('\t'),
                            b'u' => {
                                if *i + 4 > b.len() {
                                    return Err(DescriptionError::Syntax(*i));
                                }
                                let hex = std::str::from_utf8(&b[*i..*i + 4])
                                    .map_err(|_| DescriptionError::Syntax(*i))?;
                                let cp = u32::from_str_radix(hex, 16)
                                    .map_err(|_| DescriptionError::Syntax(*i))?;
                                s.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                                *i += 4;
                            }
                            _ => return Err(DescriptionError::Syntax(*i)),
                        }
                    }
                    None => return Err(DescriptionError::Syntax(*i)),
                }
            }
            _ => {
                // copy one UTF-8 scalar
                let start = *i;
                let len = utf8_len(c);
                *i += len;
                match std::str::from_utf8(&b[start..(*i).min(b.len())]) {
                    Ok(chunk) => s.push_str(chunk),
                    Err(_) => s.push('\u{fffd}'),
                }
            }
        }
    }
    Err(DescriptionError::Syntax(*i))
}

fn utf8_len(c: u8) -> usize {
    if c < 0x80 {
        1
    } else if c >> 5 == 0b110 {
        2
    } else if c >> 4 == 0b1110 {
        3
    } else if c >> 3 == 0b11110 {
        4
    } else {
        1 // invalid lead byte; advance by one
    }
}

fn parse_scalar(b: &[u8], i: &mut usize) -> Result<JsonValue, DescriptionError> {
    match b.get(*i) {
        Some(&b'"') => Ok(JsonValue::Str(parse_string(b, i)?)),
        Some(&b't') => {
            if b[*i..].starts_with(b"true") {
                *i += 4;
                Ok(JsonValue::Bool(true))
            } else {
                Err(DescriptionError::Syntax(*i))
            }
        }
        Some(&b'f') => {
            if b[*i..].starts_with(b"false") {
                *i += 5;
                Ok(JsonValue::Bool(false))
            } else {
                Err(DescriptionError::Syntax(*i))
            }
        }
        Some(&b'n') => {
            if b[*i..].starts_with(b"null") {
                *i += 4;
                Ok(JsonValue::Str("null".into()))
            } else {
                Err(DescriptionError::Syntax(*i))
            }
        }
        Some(&c) if c == b'-' || c.is_ascii_digit() => {
            let start = *i;
            if b.get(*i) == Some(&b'-') {
                *i += 1;
            }
            while matches!(b.get(*i), Some(&c) if c.is_ascii_digit() || c == b'.' || c == b'e' || c == b'E' || c == b'+' || c == b'-')
            {
                *i += 1;
            }
            let s = std::str::from_utf8(&b[start..*i])
                .map_err(|_| DescriptionError::Syntax(start))?;
            Ok(JsonValue::Num(
                s.parse().map_err(|_| DescriptionError::Syntax(start))?,
            ))
        }
        _ => Err(DescriptionError::Syntax(*i)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_fixture_description() {
        let raw = br#"{
  "order": "a",
  "multiplayer-compatible": true,
  "is-main-game": true
}"#;
        let d = Description::parse(raw).unwrap();
        assert_eq!(d.order.as_deref(), Some("a"));
        assert_eq!(d.multiplayer_compatible, Some(true));
        assert_eq!(d.is_main_game, Some(true));
        assert!(d.extra.is_empty());
    }

    #[test]
    fn test_parse_extra_keys_and_escapes() {
        let raw = br#"{"order":"b","custom-name":"sa\"ve","number":1.5}"#;
        let d = Description::parse(raw).unwrap();
        assert_eq!(d.extra.get("custom-name"), Some(&JsonValue::Str("sa\"ve".into())));
        assert_eq!(d.extra.get("number"), Some(&JsonValue::Num(1.5)));
    }

    #[test]
    fn test_not_an_object() {
        let raw = b"[1,2]";
        assert!(matches!(
            Description::parse(raw),
            Err(DescriptionError::NotAnObject)
        ));
    }
}
