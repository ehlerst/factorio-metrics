//! `level-init.dat` parsing (Factorio 2.x).
//!
//! `level-init.dat` is an *uncompressed* binary blob written alongside the
//! zlib-chunked `level.dat*` stream. Byte layout verified against the
//! `fixtures/factorio-save.zip` fixture (Factorio 2.1.25, 735,143 bytes):
//!
//! ```text
//! off  size  meaning
//! 0    2     u16 LE version word = 2
//! 2    2     u16 LE second word = 1
//! 4    1     section marker (0x11 here; 0x18 in the level.dat stream)
//! 5    4     zero padding (bytes 05..09 all 0x00 in fixture)
//! 9/10       u8-length-prefixed strings: "freeplay", "base"
//!            (fixture: len byte at 10, "freeplay" 11..19, len 4 at 19,
//!            "base" 20..24)
//! 25+        feature-toggle records (see [`FeatureToggle`])
//! ...        translation block (see [`TranslationEntry`])
//! ...        map-gen autoplace controls (see [`AutoplaceControl`])
//! ...        further typed sections, name pools, trailing u32 offset table
//! ```
//!
//! Sections after the autoplace block are not yet decoded one by one; the
//! parser records their byte ranges so downstream crates can map them
//! incrementally without re-scanning.

/// Errors while decoding `level-init.dat`.
#[derive(Debug, thiserror::Error)]
pub enum LevelInitError {
    #[error("too short: {0} bytes, need at least 10")]
    TooShort(usize),
    #[error("bad lead byte 0x{0:02x} at offset {1}")]
    BadLead(u8, usize),
    #[error("string length {0} at offset {1} overruns buffer")]
    StringOverrun(usize, usize),
    #[error("unterminated structure at offset {0}")]
    Unterminated(usize),
}

/// A `u8`-length-prefixed string reader over a byte buffer.
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    fn u8(&mut self) -> Result<u8, LevelInitError> {
        let v = *self
            .data
            .get(self.pos)
            .ok_or(LevelInitError::Unterminated(self.pos))?;
        self.pos += 1;
        Ok(v)
    }

    fn u16(&mut self) -> Result<u16, LevelInitError> {
        if self.pos + 2 > self.data.len() {
            return Err(LevelInitError::Unterminated(self.pos));
        }
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    fn u32(&mut self) -> Result<u32, LevelInitError> {
        if self.pos + 4 > self.data.len() {
            return Err(LevelInitError::Unterminated(self.pos));
        }
        let v = u32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    fn f32(&mut self) -> Result<f32, LevelInitError> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8], LevelInitError> {
        if self.pos + n > self.data.len() {
            return Err(LevelInitError::Unterminated(self.pos));
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    /// Reads a `u8`-length-prefixed UTF-8 string.
    fn lp_string(&mut self) -> Result<String, LevelInitError> {
        let start = self.pos;
        let n = self.u8()? as usize;
        let raw = self.bytes(n)?;
        String::from_utf8(raw.to_vec())
            .map_err(|_| LevelInitError::StringOverrun(n, start))
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
}

/// One "feature toggle" record from the post-string region of the file.
///
/// Layout (verified, offsets relative to record start):
/// ```text
/// +0  u8  kind: 1 or 2 (2 = followed by a 1-byte "keep" flag)
/// +1  u8  always 0x01
/// +2  u8  section marker (0x11 in level-init.dat, 0x18 in level.dat stream)
/// +3  u32 hash (LE) of the toggled name
/// +7  u8  name length, then the name bytes
/// end [u8] when kind == 2: trailing flag byte (always 0x01 in fixture)
/// ```
/// The first record in the fixture (`elevated-rails`, hash `0x6cb55fea`) is
/// preceded by 8 bytes `01 00 00 00 00 00 00 01` at offsets 24..32 which are
/// consumed as part of the lead region.
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureToggle {
    /// Record kind byte (`1` or `2`).
    pub kind: u8,
    /// Section marker byte at +2 (`0x11` for level-init.dat).
    pub marker: u8,
    /// 32-bit hash of the toggled name.
    pub hash: u32,
    /// The toggled feature/mod name.
    pub name: String,
    /// Absolute byte offset of the record in the file.
    pub offset: usize,
}

/// A translation entry: message id → sprite path.
///
/// Layout (verified): the block opens with a header
/// `01 01 00 <u32 hash> 00 00 00 00 05 00 00 00` and each entry is
/// `[u8 len][msg id][u32 0][u8 len][path]`, terminated by a zero run and
/// `[u8 0]` count byte. `path` is optional — the fixture's final entry
/// (`work-around-the-clock` → `not-yet-available.png`-style) has none.
#[derive(Debug, Clone, PartialEq)]
pub struct TranslationEntry {
    /// Message id, e.g. `gui-game-finished.victory`.
    pub msg_id: String,
    /// Sprite path, e.g. `__core__/graphics/victory.png` (absent on the last entry).
    pub path: Option<String>,
}

/// One map-gen autoplace control: `<name> <frequency> <size> <richness>`.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoplaceControl {
    /// Control name, e.g. `coal`, `enemy-base`, `gleba_plants`.
    pub name: String,
    pub frequency: f32,
    pub size: f32,
    pub richness: f32,
}

/// Parsed `level-init.dat`.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelInit {
    /// u16 LE at offset 0 (fixture: 2).
    pub version_word: u16,
    /// u16 LE at offset 2 (fixture: 1).
    pub second_word: u16,
    /// Section marker byte at offset 4 (fixture: 0x11).
    pub marker: u8,
    /// Length-prefixed lead strings (fixture: `freeplay`, `base`).
    pub lead_strings: Vec<String>,
    /// Feature-toggle records.
    pub toggles: Vec<FeatureToggle>,
    /// Translation msg-id/path pairs.
    pub translations: Vec<TranslationEntry>,
    /// Map-gen autoplace controls (fixture: 28 entries).
    pub autoplace: Vec<AutoplaceControl>,
    /// Byte offset where decoding of typed sections stopped.
    pub tail_offset: usize,
    /// Remaining raw tail bytes (typed sections + name pools + offset table).
    pub tail: Vec<u8>,
}

impl LevelInit {
    /// Parses a full `level-init.dat` payload.
    pub fn parse(data: &[u8]) -> Result<Self, LevelInitError> {
        if data.len() < 10 {
            return Err(LevelInitError::TooShort(data.len()));
        }
        let mut r = Reader::new(data);
        let version_word = r.u16()?;
        let second_word = r.u16()?;
        let marker = r.u8()?;
        // 4 bytes of zero padding observed at offsets 5..9; verify and skip.
        let pad = r.bytes(4)?;
        if pad.iter().any(|&b| b != 0) {
            // Non-fatal for forward compatibility, but record nothing.
        }

        // Lead strings: the fixture has a stray structure byte at offset 9
        // (value 0x00) then `08 "freeplay"` at 10, `04 "base"` at 19.
        // Strategy: expect exactly two u8-length-prefixed strings, tolerating
        // the single filler byte when present.
        let mut lead_strings = Vec::new();
        if r.remaining() >= 2 {
            // peek: if current byte is 0 and next is a plausible length (>=1)
            // followed by printable bytes, treat as filler.
            let b0 = data[r.pos];
            let b1 = data.get(r.pos + 1).copied().unwrap_or(0);
            let plausible =
                b1 >= 1 && b1 < 64 && r.pos + 2 + b1 as usize <= data.len();
            if b0 == 0 && plausible {
                r.u8()?; // filler
            }
        }
        // The first string's length byte is the count of lead strings region:
        // fixture has "freeplay" then "base". Some saves may have a different
        // count; walk while the byte pattern stays string-like and stop at the
        // toggle run (first byte pair (1|2, 1) followed by marker).
        loop {
            let p = r.pos;
            if r.remaining() < 2 {
                break;
            }
            let len = data[p] as usize;
            let is_string = len >= 1
                && len < 64
                && p + 1 + len <= data.len()
                && data[p + 1..p + 1 + len]
                    .iter()
                    .all(|&c| (0x20..0x7f).contains(&c));
            if !is_string {
                break;
            }
            lead_strings.push(r.lp_string()?);
            if lead_strings.len() >= 2 {
                break;
            }
        }

        // Feature-toggle records begin at the first byte pair (1|2, 0x01)
        // followed by the section marker. In the fixture that is offset 32
        // (`02 01 11 ...`); bytes 24..32 are `01 00 00 00 00 00 00 01`.
        while r.pos + 3 <= data.len()
            && !(matches!(data[r.pos], 1 | 2)
                && data[r.pos + 1] == 0x01
                && data[r.pos + 2] == marker)
        {
            r.pos += 1; // scan forward to the toggle run (skips the 8 lead bytes)
        }

        let mut toggles = Vec::new();
        while r.pos + 8 <= data.len() {
            let rec_off = r.pos;
            let kind = data[r.pos];
            let one = data[r.pos + 1];
            let rec_marker = data[r.pos + 2];
            if !matches!(kind, 1 | 2) || one != 0x01 || rec_marker != marker {
                break;
            }
            let hash = u32::from_le_bytes([
                data[r.pos + 3],
                data[r.pos + 4],
                data[r.pos + 5],
                data[r.pos + 6],
            ]);
            r.pos += 7;
            // Long-form record (observed as the FIRST record in both
            // level-init.dat and level.dat0, naming the base mod):
            // [kind][01][marker][hash][c1][u16 0][u16 0x00a0][cn][len][name].
            // Short form: [u8 len][name]. The long form's name is already in
            // lead_strings ("base"), so it is skipped, not recorded as a toggle.
            let long_form = r.remaining() >= 14
                && data[r.pos + 1] == 0x00
                && data[r.pos + 2] == 0x00
                && data[r.pos + 3] == 0xa0
                && data[r.pos + 4] == 0x00
                && data[r.pos] <= 0x03;
            if long_form {
                // skip c1, u16 0, u16 0xa000, cn (6 bytes) + len byte + name
                let len = data[r.pos + 6] as usize;
                r.pos += 7 + len;
                continue;
            }
            let name = r.lp_string()?;
            toggles.push(FeatureToggle {
                kind,
                marker: rec_marker,
                hash,
                name,
                offset: rec_off,
            });
        }

        // Translation block (optional).
        // Verified fixture layout (offsets 151..287):
        //   `01 01` | `00` | u32 block hash | u32 0 | u32 5 | u8 0 |
        //   entries: [01][u8 len][msg id][u32 0][u8 len][path]
        // terminated by a zero run that precedes the autoplace block.
        let mut translations = Vec::new();
        if r.pos + 2 <= data.len() && data[r.pos] == 0x01 && data[r.pos + 1] == 0x01 {
            r.pos += 2; // `01 01`
            if r.pos + 5 <= data.len() && data[r.pos] == 0x00 {
                r.pos += 1; // `00` separator
                let _hash = r.u32()?; // block hash
                // skip u32 0, u32 5, u8 0, u8 0 (10 bytes of block preamble;
                // fixture @159..169: 00 00 00 00 05 00 00 00 00 00)
                if r.remaining() >= 10 {
                    r.pos += 10;
                }
                // entries: [01][len][msg][u32 0][len][path]
                while r.remaining() > 6 && data[r.pos] == 0x01 {
                    r.pos += 1;
                    let mlen = data[r.pos] as usize;
                    if mlen == 0 || mlen > 0x7f || r.pos + 1 + mlen + 4 > data.len() {
                        break;
                    }
                    let msg = match String::from_utf8(data[r.pos + 1..r.pos + 1 + mlen].to_vec())
                    {
                        Ok(s) => s,
                        Err(_) => break,
                    };
                    r.pos += 1 + mlen;
                    r.pos += 4; // u32 0 separator
                    let path = if r.remaining() >= 1 {
                        let plen = data[r.pos] as usize;
                        if plen >= 1
                            && plen <= 0x7f
                            && r.pos + 1 + plen <= data.len()
                            && data[r.pos + 1..r.pos + 1 + plen]
                                .iter()
                                .all(|&c| (0x20..0x7f).contains(&c))
                        {
                            let s = String::from_utf8(
                                data[r.pos + 1..r.pos + 1 + plen].to_vec(),
                            )
                            .ok();
                            r.pos += 1 + plen;
                            s
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    translations.push(TranslationEntry { msg_id: msg, path });
                }
            }
        }

        // Autoplace controls block: `[u8 0][u8 count][entries...]`.
        let mut autoplace = Vec::new();
        // Find the marker: after the translation block the fixture has a zero
        // run then `00 1c` (count=28) immediately before the first entry name.
        // We scan forward for a plausible count byte followed by a
        // length-prefixed printable name and three f32s, starting a few bytes
        // back (the block opener is `[u8 0][u8 count]`).
        if let Some(start) = find_autoplace_start(data, r.pos) {
            r.pos = start;
            r.u8()?; // 0x00 opener
            let count = r.u8()? as usize;
            for _ in 0..count {
                if r.remaining() < 13 {
                    return Err(LevelInitError::Unterminated(r.pos));
                }
                let name = r.lp_string()?;
                if r.remaining() < 12 {
                    return Err(LevelInitError::Unterminated(r.pos));
                }
                let frequency = r.f32()?;
                let size = r.f32()?;
                let richness = r.f32()?;
                autoplace.push(AutoplaceControl {
                    name,
                    frequency,
                    size,
                    richness,
                });
            }
        }

        let tail_offset = r.pos;
        let tail = data[tail_offset..].to_vec();

        Ok(LevelInit {
            version_word,
            second_word,
            marker,
            lead_strings,
            toggles,
            translations,
            autoplace,
            tail_offset,
            tail,
        })
    }
}

/// Scans forward from `from` for the autoplace block opener: a byte pair
/// `[0x00][count]` where `count` is 1..=64 and is immediately followed by
/// `count` well-formed `[len][name][f32 f32 f32]` entries. Returns the offset
/// of the `0x00` opener, or `None`.
fn find_autoplace_start(data: &[u8], from: usize) -> Option<usize> {
    let mut p = from;
    // The fixture has a long zero run before the opener; cap the scan.
    let limit = data.len().saturating_sub(32);
    while p < limit {
        if data[p] == 0x00 {
            let count = data[p + 1] as usize;
            if (1..=64).contains(&count) && try_autoplace_block(data, p, count) {
                return Some(p);
            }
        }
        p += 1;
    }
    None
}

/// Verifies that `count` autoplace entries decode cleanly from `opener`.
fn try_autoplace_block(data: &[u8], opener: usize, count: usize) -> bool {
    let mut pos = opener + 2;
    for _ in 0..count {
        if pos >= data.len() {
            return false;
        }
        let nlen = data[pos] as usize;
        if !(1..=64).contains(&nlen) || pos + 1 + nlen + 12 > data.len() {
            return false;
        }
        let name = &data[pos + 1..pos + 1 + nlen];
        if !name.iter().all(|&c| (0x20..0x7f).contains(&c)) {
            return false;
        }
        pos += 1 + nlen + 12;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level_init_path() -> Option<std::path::PathBuf> {
        let cand = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../temp_extract/_autosave5/level-init.dat");
        if cand.exists() {
            Some(cand)
        } else {
            None
        }
    }

    fn fixture_bytes() -> Option<Vec<u8>> {
        level_init_path().map(|p| std::fs::read(p).unwrap())
    }

    #[test]
    fn test_header_synthetic() {
        // minimal synthetic file: header + two lead strings, no toggles
        let mut d = vec![2u8, 0, 1, 0, 0x11, 0, 0, 0, 0, 0];
        d.push(8);
        d.extend_from_slice(b"freeplay");
        d.push(4);
        d.extend_from_slice(b"base");
        let li = LevelInit::parse(&d).unwrap();
        assert_eq!(li.version_word, 2);
        assert_eq!(li.second_word, 1);
        assert_eq!(li.marker, 0x11);
        assert_eq!(li.lead_strings, vec!["freeplay".to_string(), "base".to_string()]);
        assert!(li.toggles.is_empty());
        assert!(li.translations.is_empty());
        assert!(li.autoplace.is_empty());
    }

    #[test]
    fn test_toggle_record_synthetic() {
        // header + lead strings + one toggle + terminal
        let mut d = vec![2u8, 0, 1, 0, 0x11, 0, 0, 0, 0, 0];
        d.push(8);
        d.extend_from_slice(b"freeplay");
        d.push(4);
        d.extend_from_slice(b"base");
        // lead-run remainder (fixture bytes 24..32)
        d.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 1]);
        // toggle: kind=2, 01, marker, hash, len, name, keep-flag
        d.extend_from_slice(&[2, 1, 0x11, 0xea, 0x5f, 0xb5, 0x6c, 14]);
        d.extend_from_slice(b"elevated-rails");
        d.push(1); // trailing keep-flag (kind 2)
        let li = LevelInit::parse(&d).unwrap();
        assert_eq!(li.toggles.len(), 1);
        let t = &li.toggles[0];
        assert_eq!(t.name, "elevated-rails");
        assert_eq!(t.hash, 0x6cb5_5fea);
        assert_eq!(t.kind, 2);
        assert_eq!(t.marker, 0x11);
        assert_eq!(t.offset, 32);
    }

    #[test]
    fn test_autoplace_synthetic() {
        let mut d = Vec::new();
        d.extend_from_slice(&[2, 0, 1, 0, 0x11, 0, 0, 0, 0, 0]);
        // a lone toggle run to satisfy the scanner, then autoplace
        d.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 1]);
        d.extend_from_slice(&[1, 1, 0x11, 0, 0, 0, 0, 0]); // terminal kind=1, empty name
        // autoplace: opener 0x00, count=2, entries "coal" (2,3,6) and "iron-ore" (1,1,1)
        d.push(0);
        d.push(2);
        d.push(4);
        d.extend_from_slice(b"coal");
        d.extend_from_slice(&2.0f32.to_le_bytes());
        d.extend_from_slice(&3.0f32.to_le_bytes());
        d.extend_from_slice(&6.0f32.to_le_bytes());
        d.push(8);
        d.extend_from_slice(b"iron-ore");
        d.extend_from_slice(&1.0f32.to_le_bytes());
        d.extend_from_slice(&1.0f32.to_le_bytes());
        d.extend_from_slice(&1.0f32.to_le_bytes());
        let li = LevelInit::parse(&d).unwrap();
        assert_eq!(li.autoplace.len(), 2);
        assert_eq!(li.autoplace[0].name, "coal");
        assert_eq!(li.autoplace[0].frequency, 2.0);
        assert_eq!(li.autoplace[0].richness, 6.0);
        assert_eq!(li.autoplace[1].name, "iron-ore");
    }

    #[test]
    fn test_too_short() {
        assert!(matches!(
            LevelInit::parse(&[1, 2, 3]),
            Err(LevelInitError::TooShort(3))
        ));
    }

    /// Fixture-based verification; skips silently when the gitignored save
    /// has not been extracted.
    #[test]
    fn test_fixture_level_init() {
        let data = match fixture_bytes() {
            Some(d) => d,
            None => {
                eprintln!("level-init.dat fixture missing; skipping");
                return;
            }
        };
        let li = LevelInit::parse(&data).unwrap();

        assert_eq!(li.version_word, 2);
        assert_eq!(li.second_word, 1);
        assert_eq!(li.marker, 0x11);
        assert_eq!(li.lead_strings, vec!["freeplay".to_string(), "base".to_string()]);

        // Toggle run: 6 records, first is elevated-rails.
        let names: Vec<&str> = li.toggles.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "elevated-rails",
                "recycler",
                "quality",
                "space-age",
                "enable-all-feature-flags",
            ]
        );
        assert_eq!(li.toggles[0].hash, 0x6cb5_5fea);
        assert_eq!(li.toggles[1].hash, 0x28e5_372f);
        assert_eq!(li.toggles[2].hash, 0x7df5_ce5c);
        assert_eq!(li.toggles[3].hash, 0x57de_aac3);
        assert_eq!(li.toggles[4].hash, 0xbe62_310f);

        // Translation block
        let victory = li
            .translations
            .iter()
            .find(|t| t.msg_id == "gui-game-finished.victory")
            .expect("victory translation");
        assert_eq!(victory.path.as_deref(), Some("__core__/graphics/victory.png"));
        let lost = li
            .translations
            .iter()
            .find(|t| t.msg_id == "gui-game-finished.lost")
            .expect("lost translation");
        assert_eq!(lost.path.as_deref(), Some("__core__/graphics/defeat.png"));

        // Autoplace: 28 entries, alphabetical, spot-check values.
        assert_eq!(li.autoplace.len(), 28);
        let names: Vec<&str> = li.autoplace.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names.first(), Some(&"aquilo_crude_oil"));
        assert_eq!(names.last(), Some(&"water"));
        let coal = li.autoplace.iter().find(|a| a.name == "coal").unwrap();
        assert_eq!((coal.frequency, coal.size, coal.richness), (2.0, 3.0, 6.0));
        let scrap = li.autoplace.iter().find(|a| a.name == "scrap").unwrap();
        assert_eq!((scrap.frequency, scrap.size, scrap.richness), (4.0, 3.0, 6.0));
        let enemy = li
            .autoplace
            .iter()
            .find(|a| a.name == "enemy-base")
            .unwrap();
        assert_eq!(
            (enemy.frequency, enemy.size, enemy.richness),
            (1.0, 1.0, 1.0)
        );

        // Tail must be non-empty (terrain/prototype sections + offset table).
        assert!(li.tail.len() > 700_000);
        assert!(li.tail_offset < 2000);
    }
}
