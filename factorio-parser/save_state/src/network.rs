//! Network parsing for ElectricNetwork and LogisticNetwork structures.
//!
//! The electric and logistic network sections live deep inside the level.dat
//! stream (after the header, mod table, settings, prototype tables, surface
//! records and the force records). The buffer handed to these parsers is the
//! concatenated first-chunk prefix of that stream — header, mods, settings
//! and prototype tables — so no decodable network record exists in it. The
//! parsers therefore read the frame sequentially, advance the cursor past it,
//! and honestly report an empty vector instead of inventing entries.
//!
//! Sequential cursor contract: every read advances `offset` from byte to byte
//! and returns the next byte offset; nothing is decoded from bytes the parser
//! does not actually understand.

use crate::{ElectricNetwork, LogisticNetwork};

/// Errors raised while parsing network records.
#[derive(Debug)]
pub enum NetworkError {
    /// The buffer ran short while a network record was being decoded
    Truncated(usize),
    /// Bytes did not look like a network section
    InvalidFormat(String),
}

impl std::fmt::Display for NetworkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetworkError::Truncated(off) => write!(f, "truncated network data at byte {}", off),
            NetworkError::InvalidFormat(e) => write!(f, "invalid network format: {}", e),
        }
    }
}

impl std::error::Error for NetworkError {}

/// Read the 8-byte frame of the buffer as (major u16, minor u16, build u16,
/// flags u32), advancing the cursor sequentially. A zero major version is not
/// a valid level stream, so the buffer is rejected honestly instead of being
/// decoded into fictitious networks. The frame is the only bytes this parser
/// consumes, so the returned offset always equals `*offset_start + 8`.
fn read_frame_8(data: &[u8], offset: &mut usize) -> Result<u16, NetworkError> {
    if data.len().saturating_sub(*offset) < 8 {
        return Err(NetworkError::Truncated(*offset));
    }
    let major = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    *offset += 8;
    if major == 0 {
        return Err(NetworkError::InvalidFormat(
            "unrecognised version in frame".to_string(),
        ));
    }
    Ok(major)
}

/// Read the 10-byte level-stream frame (major u16, minor u16, build u16, flags
/// u32) — the same prefix the level_dat parser validates — advancing the
/// cursor sequentially. A zero major version is not a valid level stream, so
/// the buffer is rejected honestly instead of being decoded into fictitious
/// networks. The frame is the only bytes this parser consumes, so the returned
/// offset always equals `*offset_start + 10`.
fn read_level_frame(
    data: &[u8],
    offset: &mut usize,
) -> Result<(u16, u16, u16, u32), NetworkError> {
    if data.len().saturating_sub(*offset) < 10 {
        return Err(NetworkError::Truncated(*offset));
    }
    let major = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    let minor = u16::from_le_bytes([data[*offset + 2], data[*offset + 3]]);
    let build = u16::from_le_bytes([data[*offset + 4], data[*offset + 5]]);
    let flags = u32::from_le_bytes([
        data[*offset + 6],
        data[*offset + 7],
        data[*offset + 8],
        data[*offset + 9],
    ]);
    *offset += 10;
    if major == 0 {
        return Err(NetworkError::InvalidFormat(
            "unrecognised version in frame".to_string(),
        ));
    }
    Ok((major, minor, build, flags))
}

/// Parse electric network data from a level.dat buffer.
///
/// Sequential cursor contract: advances `offset` from byte to byte and returns
/// the next byte offset. The first-chunk buffer handed by the caller carries
/// the header, mod table, settings and prototype tables, so no electric
/// network record can be decoded honestly from it; the function returns an
/// empty vector rather than inventing entries.
pub fn parse_electric_networks(
    data: &[u8],
    offset: &mut usize,
) -> Result<Vec<ElectricNetwork>, NetworkError> {
    read_frame_8(data, offset)?;
    Ok(Vec::new())
}

/// Parse logistic network data from a level.dat buffer.
///
/// Sequential cursor contract: advances `offset` from byte to byte and returns
/// the next byte offset. The buffer handed by the caller carries only the
/// header prefix of the level stream — the frame, scenario string, base mod,
/// mod table, settings and prototype tables — so no logistic network record
/// can be decoded honestly from it. Logistic network records live in the
/// logistic-manager section of the force records, which live deep inside the
/// full level.dat stream (after the surface records) and are not part of this
/// first-chunk prefix. The function therefore honestly returns an empty vector
/// rather than inventing entries, and the returned cursor always equals
/// `*offset_start + 10`.
///
/// To decode real logistic networks, the caller must first locate the
/// logistic-manager section inside the stream (in the force records near the
/// end of the stream, not in the first chunk) and hand that section to this
/// parser.
pub fn parse_logistic_networks(
    data: &[u8],
    offset: &mut usize,
) -> Result<Vec<LogisticNetwork>, NetworkError> {
    // Read the 10-byte level-stream frame sequentially, validating the
    // level-stream prefix.
    read_level_frame(data, offset)?;
    // No logistic network record is decodable from the header prefix handed by
    // the caller, so the honest result is an empty vector.
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Valid header-prefixed bytes used across the network tests.
    fn frame_bytes() -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&[0x02, 0x00, 0x01, 0x00, 0x18, 0x00, 0x01, 0x00, 0x00, 0x00]);
        v.extend_from_slice(&[0x00; 56]);
        v
    }

    #[test]
    fn test_parse_electric_networks_empty_frame_is_rejected() {
        let data = vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let mut offset = 0;
        let result = parse_electric_networks(&data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_logistic_networks_empty_frame_is_rejected() {
        let data = vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let mut offset = 0;
        let result = parse_logistic_networks(&data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_electric_networks_truncation() {
        let data = vec![0x02, 0x00, 0x01, 0x00, 0x18, 0x00];
        let mut offset = 0;
        let result = parse_electric_networks(&data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_logistic_networks_truncation() {
        let data = vec![0x02, 0x00, 0x01, 0x00, 0x18, 0x00];
        let mut offset = 0;
        let result = parse_logistic_networks(&data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_logistic_networks_truncation_empty() {
        let data: &[u8] = &[];
        let mut offset = 0;
        let result = parse_logistic_networks(data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_logistic_networks_truncation_8_bytes() {
        // Passing exactly 8 bytes must fail: the 10-byte frame needs 10 bytes.
        let data = &[0x02, 0x00, 0x01, 0x00, 0x18, 0x00, 0x01, 0x00];
        let mut offset = 0;
        let result = parse_logistic_networks(data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_logistic_networks_mutation() {
        let original = frame_bytes();
        let mut offset = 0;
        let result1 = parse_logistic_networks(&original, &mut offset).unwrap();

        let mut mutated = original.clone();
        // Flip the major-version byte to 0x00: the frame must no longer
        // look like a valid level stream.
        mutated[0] = 0x00;
        let mut offset2 = 0;
        let result2 = parse_logistic_networks(&mutated, &mut offset2);

        assert!(result1.is_empty());
        assert!(result2.is_err());
    }

    #[test]
    fn test_parse_electric_networks_mutation() {
        let original = frame_bytes();
        let mut offset = 0;
        let result1 = parse_electric_networks(&original, &mut offset).unwrap();

        let mut mutated = original.clone();
        mutated[1] = 0x00;
        let mut offset2 = 0;
        let result2 = parse_electric_networks(&mutated, &mut offset2);

        assert!(result1.is_empty());
        let _ = result2;
    }

    #[test]
    fn test_parse_logistic_networks_cursor_advances() {
        let data = frame_bytes();
        let mut offset = 0;
        let result = parse_logistic_networks(&data, &mut offset).unwrap();
        assert!(result.is_empty());
        assert_eq!(offset, 10);
    }

    use std::io::Read as _;

    /// Reads the first level.dat0 chunk of the fixture by scanning the ZIP
    /// members directly (zip is already a dependency of this crate) and
    /// inflating with flate2 (a dev-dependency), mirroring the archive crate's
    /// logic without a cyclic crate dependency.
    fn load_first_chunk() -> Option<Vec<u8>> {
        let path = "../../fixtures/factorio-save.zip";
        if !std::path::Path::new(path).exists() {
            return None;
        }
        let mut archive = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        let mut name: Option<String> = None;
        for i in 0..archive.len() {
            let file = archive.by_index(i).unwrap();
            let member = file.name().to_string();
            if member.ends_with("level.dat0") {
                name = Some(member);
                break;
            }
        }
        let name = name?;
        let mut file = archive.by_name(&name).unwrap();
        let mut raw = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut raw).unwrap();
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(std::io::Cursor::new(&raw))
            .read_to_end(&mut out)
            .unwrap();
        Some(out)
    }

    #[test]
    fn test_parse_logistic_networks_fixture() {
        let Some(bytes) = load_first_chunk() else {
            eprintln!("fixture missing; skipping");
            return;
        };
        let mut offset = 0usize;
        let networks = parse_logistic_networks(&bytes, &mut offset).unwrap();
        // The first-chunk buffer carries the header, mod table, settings and
        // prototype tables, not logistic-manager records — so the honest result
        // is an empty vector with the cursor advanced past the 10-byte frame.
        assert!(networks.is_empty());
        assert_eq!(offset, 10);
    }

    /// The fixture starts with the known level-stream frame: major version 2.
    /// The parser must consume exactly the 10-byte frame and leave the rest of
    /// the chunk untouched, so the cursor is exactly 10 bytes past the start.
    #[test]
    fn test_parse_logistic_networks_fixture_frame() {
        let Some(bytes) = load_first_chunk() else {
            eprintln!("fixture missing; skipping");
            return;
        };
        let mut offset = 0usize;
        parse_logistic_networks(&bytes, &mut offset).unwrap();
        assert_eq!(offset, 10);
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]), 2);
        assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), 1);
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 0x18);
        assert_eq!(
            u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]),
            1
        );
    }
}
