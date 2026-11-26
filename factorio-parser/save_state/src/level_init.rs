//! level-init.dat header parsing for Factorio save files.
//!
//! Verified against `fixtures/factorio-save.zip` (2.1.25): the member starts
//! with the same shape as `level.dat0` (see SPEC.md):
//!
//! ```text
//! u16 major, u16 minor, u16 build   -- e.g. 2, 1, 0x11 (level-init) / 0x18 (level.dat)
//! u32 flags                          -- 0 in level-init, 1 in level.dat0
//! u8  len, scenario name             -- "freeplay" (8)
//! u8  len, starting-mod name         -- "base" (4)
//! ... mod/string tables (documented in SPEC.md; not decoded here yet)
//! ```
//!
//! Unlike `level.dat*` members, `level-init.dat` is NOT stored zlib-deflated
//! as a whole (its body mixes locale-string records with binary data).

/// Parsed header of `level-init.dat` (or `level.dat0` — same prologue).
#[derive(Debug, Clone, PartialEq)]
pub struct SaveFileHeader {
    /// Save version major (2 in the fixture)
    pub major: u16,
    /// Save version minor (1 in the fixture)
    pub minor: u16,
    /// Save version build/sub (0x11 for level-init, 0x18 for level.dat0 here)
    pub build: u16,
    /// u32 directly after the version triple (0 in level-init, 1 in level.dat0)
    pub flags: u32,
    /// Scenario name, e.g. "freeplay"
    pub scenario: String,
    /// Starting/base mod name, e.g. "base"
    pub base_mod: String,
    /// Offset of the first byte after the base_mod string (parse position)
    pub header_end: usize,
}

/// Errors while parsing the save-file prologue.
#[derive(Debug)]
pub enum HeaderError {
    /// Input ended before a complete header was present
    Truncated(usize),
    /// A string length byte exceeded 255 (impossible) or was absurd (>1024)
    BadStringLength(usize),
}

impl std::fmt::Display for HeaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HeaderError::Truncated(off) => write!(f, "truncated header at byte {}", off),
            HeaderError::BadStringLength(off) => {
                write!(f, "implausible string length at byte {}", off)
            }
        }
    }
}

impl std::error::Error for HeaderError {}

/// Parses the common prologue of `level-init.dat` / `level.dat0`.
pub fn parse_save_file_header(data: &[u8]) -> Result<SaveFileHeader, HeaderError> {
    let need = |off: usize, n: usize| -> Result<(), HeaderError> {
        if off + n > data.len() {
            Err(HeaderError::Truncated(off))
        } else {
            Ok(())
        }
    };
    need(0, 6)?;
    let major = u16::from_le_bytes([data[0], data[1]]);
    let minor = u16::from_le_bytes([data[2], data[3]]);
    let build = u16::from_le_bytes([data[4], data[5]]);
    let flags = u32::from_le_bytes([data[6], data[7], data[8], data[9]]);
    let mut off = 10usize;

    let mut read_str = |off: &mut usize| -> Result<String, HeaderError> {
        need(*off, 1)?;
        let len = data[*off] as usize;
        *off += 1;
        if len > 1024 {
            return Err(HeaderError::BadStringLength(*off - 1));
        }
        need(*off, len)?;
        let s = String::from_utf8_lossy(&data[*off..*off + len]).into_owned();
        *off += len;
        Ok(s)
    };

    let scenario = read_str(&mut off)?;
    let base_mod = read_str(&mut off)?;
    Ok(SaveFileHeader {
        major,
        minor,
        build,
        flags,
        scenario,
        base_mod,
        header_end: off,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_level_init_header() {
        // From fixture: 02 00 01 00 11 00 | 00 00 00 00 | 08 freeplay 04 base
        let data = [
            0x02, 0x00, 0x01, 0x00, 0x11, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, b'f', b'r', b'e',
            b'e', b'p', b'l', b'a', b'y', 0x04, b'b', b'a', b's', b'e',
        ];
        let h = parse_save_file_header(&data).unwrap();
        assert_eq!(h.major, 2);
        assert_eq!(h.minor, 1);
        assert_eq!(h.build, 0x11);
        assert_eq!(h.flags, 0);
        assert_eq!(h.scenario, "freeplay");
        assert_eq!(h.base_mod, "base");
        assert_eq!(h.header_end, 24);
    }

    #[test]
    fn test_truncated() {
        let data = [0x02u8, 0x00];
        assert!(matches!(
            parse_save_file_header(&data),
            Err(HeaderError::Truncated(_))
        ));
    }

    #[test]
    fn test_oversized_string_len_rejected() {
        // len byte 0xff followed by plenty of bytes parses as a 255-byte string;
        // to trigger BadStringLength the len must exceed 1024 - impossible for a
        // u8, so this error variant is defensive only. Verify the parse succeeds.
        let mut data = vec![0x02, 0x00, 0x01, 0x00, 0x11, 0x00, 0, 0, 0, 0, 0xff];
        data.extend(std::iter::repeat(b'a').take(255));
        data.extend([0x04, b'b', b'a', b's', b'e']);
        let h = parse_save_file_header(&data).unwrap();
        assert_eq!(h.scenario.len(), 255);
        assert_eq!(h.base_mod, "base");
    }

    #[test]
    fn test_fixture_level_init_and_dat0() {
        let p0 = "../../temp_extract/fm-tzy/level.dat0";
        if !std::path::Path::new(p0).exists() {
            eprintln!("fixture extraction missing; skipping");
            return;
        }
        use flate2::read::ZlibDecoder;
        use std::io::Read;
        let mut d0 = Vec::new();
        ZlibDecoder::new(std::fs::File::open(p0).unwrap())
            .read_to_end(&mut d0)
            .unwrap();
        let h0 = parse_save_file_header(&d0).unwrap();
        assert_eq!((h0.major, h0.minor, h0.build), (2, 1, 0x18));
        assert_eq!(h0.flags, 1);
        assert_eq!(h0.scenario, "freeplay");
        assert_eq!(h0.base_mod, "base");

        // level-init.dat via the archive member (uncompressed inside the zip)
        let zip_path = "../../fixtures/factorio-save.zip";
        if !std::path::Path::new(zip_path).exists() {
            eprintln!("fixture missing; skipping level-init part");
            return;
        }
        let mut za = zip::ZipArchive::new(std::fs::File::open(zip_path).unwrap()).unwrap();
        let name = za
            .file_names()
            .find(|n| n.ends_with("/level-init.dat"))
            .unwrap()
            .to_string();
        let mut li = Vec::new();
        za.by_name(&name).unwrap().read_to_end(&mut li).unwrap();
        let hli = parse_save_file_header(&li).unwrap();
        assert_eq!((hli.major, hli.minor, hli.build), (2, 1, 0x11));
        assert_eq!(hli.flags, 0);
        assert_eq!(hli.scenario, "freeplay");
        assert_eq!(hli.base_mod, "base");
    }
}
