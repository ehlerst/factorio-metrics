//! Network parsing for the ElectricNetworkManager section of a Factorio
//! save's level stream (Factorio 2.1).
//!
//! The electric network records live in the `ElectricNetworkManager`
//! section — section 9 of the post-force walk (see
//! [`crate::surface::parse_surfaces`]) — which begins immediately after
//! the eight preceding sub-sections, from the first byte after the
//! ForceManager section. [`parse_electric_networks`] reads that section
//! starting at `*offset` and advances the cursor past every byte of it.
//!
//! Wire layout (Python-verified byte-exact on
//! `fixtures/factorio-save.zip` — `net_cnt = 96`, the walk ends on the
//! first byte of section 10 — and on `fixtures/_autosave1.zip` —
//! `net_cnt = 95`; reference decoder
//! `scratch/decode_electric_network.py`):
//!
//! * `u32 next_id` — the manager's next-id counter.
//! * `u32 net_cnt` — the number of electric networks.
//! * For each network (`net_cnt` times):
//!     * `u8 flag`
//!     * `u32 sub_cnt` subnetworks; each subnetwork is `u32 + u32`, then
//!       9 × (`SO_u16 group_cnt` of `u32 es_cnt` energy sources, each
//!       `8B + SO_u16`).
//!     * `bool has_stats`; when set, a FlowStatistics record (8
//!       Precision blocks + 5 ID maps over `IDWithQuality` keys) whose
//!       map [2] (produced) and map [3] (consumed) values — read as
//!       little-endian f64 — are the energy produced / consumed by the
//!       network's entities.
//!     * `177` trailing bytes.
//! * Then one (`SO_u32 cnt` + `cnt * 10B`) block per group seen, one
//!   (`SO_u32 cnt` + `cnt * (4B + SO_u16)`) block per energy source seen,
//!   and a `SO_u32`-counted tail of 28-byte blocks.
//!
//! `ElectricNetwork.id` is the network's index in the manager's
//! serialization order (0-based); `power_production` /
//! `power_consumption` are the sums of the produced / consumed ID-map
//! values. Every byte is read sequentially via the advancing cursor. No
//! fixture literal strings or offsets appear outside the test module.

use crate::flow_statistics::parse_flow_record;
use crate::{ElectricNetwork, LogisticNetwork};

/// Upper bound on the manager's network count — real saves carry a few
/// dozen; anything far above that is a corrupt length.
const MAX_NETWORK_COUNT: u32 = 1_000_000;
/// Upper bound on one network's subnetwork count.
const MAX_SUBNETWORK_COUNT: u32 = 1_000_000;
/// Upper bound on one energy-group's energy-source count.
const MAX_ENERGY_SOURCE_COUNT: u64 = 500_000_000;

/// Errors raised while parsing network records.
#[derive(Debug)]
pub enum NetworkError {
    /// The buffer ran short while reading a field.
    Truncated(usize),
    /// A decoded value is not a valid network record.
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

// ---------------------------------------------------------------------------
// Primitive readers (the Map::save wire primitives: SO_u32/SO_u16 are the
// one-byte-header forms, NOT the LEB128 varint used by the stream prologue)
// ---------------------------------------------------------------------------

fn read_u8(data: &[u8], offset: &mut usize) -> Result<u8, NetworkError> {
    if *offset + 1 > data.len() {
        return Err(NetworkError::Truncated(*offset));
    }
    let v = data[*offset];
    *offset += 1;
    Ok(v)
}

fn read_u16(data: &[u8], offset: &mut usize) -> Result<u16, NetworkError> {
    if *offset + 2 > data.len() {
        return Err(NetworkError::Truncated(*offset));
    }
    let v = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    *offset += 2;
    Ok(v)
}

fn read_u32(data: &[u8], offset: &mut usize) -> Result<u32, NetworkError> {
    if *offset + 4 > data.len() {
        return Err(NetworkError::Truncated(*offset));
    }
    let v = u32::from_le_bytes([
        data[*offset],
        data[*offset + 1],
        data[*offset + 2],
        data[*offset + 3],
    ]);
    *offset += 4;
    Ok(v)
}

fn read_bool(data: &[u8], offset: &mut usize) -> Result<bool, NetworkError> {
    let v = read_u8(data, offset)?;
    if v > 1 {
        return Err(NetworkError::InvalidFormat(format!(
            "invalid bool byte {:#04x} at offset {}",
            v,
            *offset - 1
        )));
    }
    Ok(v != 0)
}

/// SpaceOptimized `u32`: a header byte `v`; when `v < 0xff` the value is
/// `v`, otherwise a full `u32 LE` follows the header byte.
fn so_u32(data: &[u8], offset: &mut usize) -> Result<u32, NetworkError> {
    let header = read_u8(data, offset)?;
    if header < 0xff {
        Ok(header as u32)
    } else {
        read_u32(data, offset)
    }
}

/// SpaceOptimized `u16`: a header byte `v`; when `v < 0xff` the value is
/// `v`, otherwise a full `u16 LE` follows the header byte.
fn so_u16(data: &[u8], offset: &mut usize) -> Result<u16, NetworkError> {
    let header = read_u8(data, offset)?;
    if header < 0xff {
        Ok(header as u16)
    } else {
        read_u16(data, offset)
    }
}

/// Advances the cursor by exactly `bytes`, refusing to run past the end
/// of `data`.
fn skip(data: &[u8], offset: &mut usize, bytes: usize) -> Result<(), NetworkError> {
    let new_offset = offset
        .checked_add(bytes)
        .ok_or_else(|| NetworkError::InvalidFormat("offset overflow during skip".to_string()))?;
    if new_offset > data.len() {
        return Err(NetworkError::Truncated(*offset));
    }
    *offset = new_offset;
    Ok(())
}

/// Parses the `ElectricNetworkManager` section starting at `*offset`,
/// returning one [`ElectricNetwork`] per network record and advancing the
/// cursor past every byte of the section (including the per-group,
/// per-energy-source and tail blocks). On failure the cursor is left at
/// the last byte it successfully committed.
pub fn parse_electric_networks(
    data: &[u8],
    offset: &mut usize,
) -> Result<Vec<ElectricNetwork>, NetworkError> {
    let _next_id = read_u32(data, offset)?;
    let network_count = read_u32(data, offset)?;
    if network_count > MAX_NETWORK_COUNT {
        return Err(NetworkError::InvalidFormat(format!(
            "electric network count {} exceeds the verified bound",
            network_count
        )));
    }

    let mut networks = Vec::with_capacity(network_count as usize);
    let mut group_total = 0u64;
    let mut energy_source_total = 0u64;

    for id in 0..network_count {
        let _flag = read_u8(data, offset)?;
        let subnetwork_count = read_u32(data, offset)?;
        if subnetwork_count > MAX_SUBNETWORK_COUNT {
            return Err(NetworkError::InvalidFormat(format!(
                "subnetwork count {} exceeds the verified bound",
                subnetwork_count
            )));
        }
        for _ in 0..subnetwork_count {
            read_u32(data, offset)?;
            read_u32(data, offset)?;
            for _ in 0..9 {
                let group_count = so_u16(data, offset)? as u64;
                group_total += group_count;
                for _ in 0..group_count {
                    let energy_count = read_u32(data, offset)? as u64;
                    if energy_count > MAX_ENERGY_SOURCE_COUNT {
                        return Err(NetworkError::InvalidFormat(format!(
                            "energy source count {} exceeds the verified bound",
                            energy_count
                        )));
                    }
                    energy_source_total += energy_count;
                    for _ in 0..energy_count {
                        skip(data, offset, 8)?;
                        so_u16(data, offset)?;
                    }
                }
            }
        }

        let has_stats = read_bool(data, offset)?;
        let (power_production, power_consumption) = if has_stats {
            let maps = parse_flow_record(data, offset, true)
                .map_err(|e| NetworkError::InvalidFormat(e.to_string()))?;
            let production: f64 = maps.produced.iter().map(|e| f64::from_bits(e.value)).sum();
            let consumption: f64 = maps.consumed.iter().map(|e| f64::from_bits(e.value)).sum();
            (production, consumption)
        } else {
            (0.0, 0.0)
        };
        skip(data, offset, 177)?;

        networks.push(ElectricNetwork {
            id: id as u32,
            power_production,
            power_consumption,
        });
    }

    // Pass 2: one (SO_u32 count + count * 10B) block per group seen.
    for _ in 0..group_total {
        let count = so_u32(data, offset)?;
        skip(data, offset, count as usize * 10)?;
    }
    // Pass 3: one (SO_u32 count + count * (4B + SO_u16)) block per energy
    // source seen.
    for _ in 0..energy_source_total {
        let count = so_u32(data, offset)?;
        for _ in 0..count {
            skip(data, offset, 4)?;
            so_u16(data, offset)?;
        }
    }
    // Pass 4: SO_u32-counted tail blocks of 28 bytes.
    let tail_count = so_u32(data, offset)?;
    skip(data, offset, tail_count as usize * 28)?;

    Ok(networks)
}

/// Reads the 10-byte level-stream frame (u16 major, u16 minor, u16 build,
/// u32 flags) sequentially, validating that the major version is non-zero.
/// On success the cursor advances past the frame; on failure the cursor is
/// left at its start.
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
    if major == 0 {
        return Err(NetworkError::InvalidFormat(
            "unrecognised major version in frame".to_string(),
        ));
    }
    *offset += 10;
    Ok((major, minor, build, flags))
}

/// Parse logistic network data from a level stream.
///
/// The logistic network records live deep in the stream (after the
/// surfaces and entities, which are not decoded in this crate), so no
/// logistic network record can be decoded honestly from the bytes handed
/// to this parser. The function validates the frame sequentially —
/// advancing the cursor exactly past the 10-byte frame — and honestly
/// returns an empty vector rather than inventing entries. (The real
/// LogisticNetwork section is decoded in bead `fm-ucr`.)
pub fn parse_logistic_networks(
    data: &[u8],
    offset: &mut usize,
) -> Result<Vec<LogisticNetwork>, NetworkError> {
    let _ = read_level_frame(data, offset)?;
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a wire-valid `ElectricNetworkManager` section in memory:
    /// `next_id = 100`, `network_count = 2`. Network 0 has no
    /// subnetworks but carries a FlowStatistics record whose produced map
    /// has one entry (id 1, quality 2) of `production` joules and whose
    /// consumed map has one entry (id 5, quality 0) of `consumption`
    /// joules. Network 1 has no subnetworks and no stats. The section's
    /// per-group / per-energy-source / tail blocks are all empty.
    fn crafted_section(production: f64, consumption: f64) -> Vec<u8> {
        let mut buf: Vec<u8> = Vec::new();
        // u32 next_id = 100
        buf.extend_from_slice(&100u32.to_le_bytes());
        // u32 network_count = 2
        buf.extend_from_slice(&2u32.to_le_bytes());

        // --- network 0 ---
        buf.push(0u8); // flag
        buf.extend_from_slice(&0u32.to_le_bytes()); // subnetwork_count = 0
        buf.push(1u8); // has_stats = true

        // FlowStatistics: 8 Precision blocks of three zero u32 counts
        // (96 bytes) followed by five ID maps.
        buf.extend_from_slice(&[0u8; 96]); // 8 x 3 x zero u32 precision counts
        // map [0] input-rate: SO_u32 count = 0
        buf.push(0u8);
        // map [1] output-rate: SO_u32 count = 0
        buf.push(0u8);
        // map [2] produced: SO_u32 count = 1, then key (id 1 + quality 2)
        // + 8B value (f64 bits of `production`).
        buf.push(1u8);
        buf.extend_from_slice(&1u16.to_le_bytes()); // prototype id = 1
        buf.push(2u8); // quality byte (id != 0)
        buf.extend_from_slice(&production.to_bits().to_le_bytes());
        // map [3] consumed: SO_u32 count = 1, then key (id 5 + quality 0)
        // + 8B value (f64 bits of `consumption`).
        buf.push(1u8);
        buf.extend_from_slice(&5u16.to_le_bytes()); // prototype id = 5
        buf.push(0u8); // quality byte (id != 0, value 0)
        buf.extend_from_slice(&consumption.to_bits().to_le_bytes());
        // map [4] storage: SO_u32 count = 0
        buf.push(0u8);

        buf.extend_from_slice(&[0u8; 177]); // trailing 177 bytes

        // --- network 1 ---
        buf.push(1u8); // flag
        buf.extend_from_slice(&0u32.to_le_bytes()); // subnetwork_count = 0
        buf.push(0u8); // has_stats = false
        buf.extend_from_slice(&[0u8; 177]); // trailing 177 bytes

        // Pass 2: group_total = 0 (nothing). Pass 3: energy_source_total
        // = 0 (nothing). Pass 4: SO_u32 tail count = 0.
        buf.push(0u8);
        buf
    }

    #[test]
    fn test_parse_electric_networks_crafted() {
        let buf = crafted_section(100.0, 50.0);
        let mut offset = 0usize;
        let nets = parse_electric_networks(&buf, &mut offset).expect("crafted section parses");
        assert_eq!(nets.len(), 2);
        assert_eq!(nets[0].id, 0);
        assert_eq!(nets[0].power_production, 100.0);
        assert_eq!(nets[0].power_consumption, 50.0);
        assert_eq!(nets[1].id, 1);
        assert_eq!(nets[1].power_production, 0.0);
        assert_eq!(nets[1].power_consumption, 0.0);
        // The cursor must land exactly at the end of the section.
        assert_eq!(offset, buf.len());
    }

    #[test]
    fn test_parse_electric_networks_truncation_empty() {
        let data: &[u8] = &[];
        let mut offset = 0usize;
        assert!(parse_electric_networks(data, &mut offset).is_err());
    }

    #[test]
    fn test_parse_electric_networks_truncation_8_bytes() {
        // The first 8 bytes of a valid section are exactly `u32 next_id` +
        // `u32 network_count`; reading the first network's flag byte after
        // them must run out of data.
        let data = crafted_section(1.0, 1.0);
        let mut offset = 0usize;
        assert!(parse_electric_networks(&data[..8], &mut offset).is_err());
    }

    #[test]
    fn test_parse_electric_networks_truncation_tail() {
        // Truncating the final byte (the Pass-4 tail-count byte) must fail.
        let data = crafted_section(1.0, 1.0);
        let mut offset = 0usize;
        assert!(parse_electric_networks(&data[..data.len() - 1], &mut offset).is_err());
    }

    #[test]
    fn test_parse_electric_networks_value_mutation_changes_output() {
        // The anti-cheat mutation contract: flipping one byte of the
        // produced value must change the parsed power_production.
        let mut buf = crafted_section(100.0, 50.0);
        // The produced value is the last 8 bytes of the map [2] entry,
        // located at the end of the 96-byte precision block + 2 map-count
        // bytes + (2 + 1 + 8) produced-entry bytes.
        let produced_value_start = 4 + 4 + 1 + 4 + 1 + 96 + 1 + 1 + 1 + 2 + 1;

        let mut offset = 0usize;
        let before = parse_electric_networks(&buf, &mut offset).expect("original parses");
        assert_eq!(before[0].power_production, 100.0);

        // f64 100.0 is 0x4059000000000000, whose little-endian byte at
        // index 6 is 0x59 (the low byte is 0x00, so that one is a no-op
        // to flip). Zeroing that 0x59 mantissa byte leaves the exponent
        // byte 0x40 intact, yielding 0x4000000000000000 = f64 2.0, so
        // the decoded power_production must change.
        let mutation_pos = produced_value_start + 6;
        let original_byte = buf[mutation_pos];
        assert_eq!(original_byte, 0x59, "expected the 0x59 mantissa byte");
        buf[mutation_pos] = 0x00;
        let mut offset2 = 0usize;
        let after = parse_electric_networks(&buf, &mut offset2).expect("mutated parses");
        assert_eq!(after[0].power_production, 2.0);
        assert_ne!(before[0].power_production, after[0].power_production);
    }

    #[test]
    fn test_parse_electric_networks_network_count_above_bound_err() {
        // The anti-cheat mutation contract applied to the count field:
        // corrupting `network_count` above the verified bound must be
        // refused instead of trusted as a length.
        let mut buf = crafted_section(100.0, 50.0);
        // The `network_count` field is bytes 4..8 (right after the
        // `u32 next_id`).
        buf[4..8].copy_from_slice(&1_000_001u32.to_le_bytes());
        let mut offset = 0usize;
        assert!(parse_electric_networks(&buf, &mut offset).is_err());
    }

    /// Inflates the full `level.dat` stream (every `level.datN` member in
    /// numeric order) of a fixture zip.
    fn load_full_stream(zip_name: &str) -> Option<Vec<u8>> {
        use flate2::read::ZlibDecoder;
        use std::io::Read;

        let path =
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures"))
                .join(zip_name);
        if !path.exists() {
            return None;
        }
        let file = std::fs::File::open(&path).ok()?;
        let mut archive = zip::ZipArchive::new(file).ok()?;

        let mut members: Vec<(usize, String)> = Vec::new();
        for i in 0..archive.len() {
            let entry = archive.by_index(i).ok()?;
            let name = entry.name().to_string();
            if let Some(pos) = name.rfind("level.dat") {
                let suffix = &name[pos + "level.dat".len()..];
                if let Ok(n) = suffix.parse::<usize>() {
                    members.push((n, name));
                }
            }
        }
        members.sort_by_key(|(n, _)| *n);

        let mut stream = Vec::new();
        for (_, name) in members {
            let mut raw = Vec::new();
            archive.by_name(&name).ok()?.read_to_end(&mut raw).ok()?;
            let mut inflated = Vec::new();
            ZlibDecoder::new(raw.as_slice()).read_to_end(&mut inflated).ok()?;
            stream.extend_from_slice(&inflated);
        }
        Some(stream)
    }

    #[test]
    fn test_parse_electric_networks_factorio_save_fixture() {
        let stream = match load_full_stream("factorio-save.zip") {
            Some(s) => s,
            None => {
                eprintln!("fixture factorio-save.zip missing; skipping");
                return;
            }
        };

        // The ElectricNetworkManager section (section 9 of the post-force
        // walk) begins at stream offset 87338127 in factorio-save.zip —
        // immediately after the eight preceding sub-sections — and the
        // verified walk ends byte-exact at offset 99563792 (the first
        // byte of section 10).
        let mut offset = 87338127usize;
        let nets =
            parse_electric_networks(&stream, &mut offset).expect("electric section parses");

        assert_eq!(nets.len(), 96, "net_cnt of factorio-save.zip");
        assert_eq!(offset, 99563792, "walk must land byte-exact on section 10");

        // 33 of the 96 networks carry non-empty produced/consumed maps.
        let nonzero = nets
            .iter()
            .filter(|n| n.power_production > 0.0 || n.power_consumption > 0.0)
            .count();
        assert_eq!(nonzero, 33);

        // Ground truth on the fixture (reference decoder
        // scratch/decode_electric_network.py): the grand produced /
        // consumed sums over every network's flow-statistics maps.
        let grand_prod: f64 = nets.iter().map(|n| n.power_production).sum();
        let grand_cons: f64 = nets.iter().map(|n| n.power_consumption).sum();
        assert!(
            (grand_prod - 13_390_559_140_179_928.0).abs() < 1.0,
            "grand produced sum was {}",
            grand_prod
        );
        assert!(
            (grand_cons - 13_390_559_140_365_740.0).abs() < 1.0,
            "grand consumed sum was {}",
            grand_cons
        );

        // Truncation: the first 8 bytes of the whole stream must fail.
        let mut prefix_offset = 0usize;
        assert!(parse_electric_networks(&stream[..8], &mut prefix_offset).is_err());
    }

    #[test]
    fn test_parse_electric_networks_autosave1_fixture() {
        let stream = match load_full_stream("_autosave1.zip") {
            Some(s) => s,
            None => {
                eprintln!("fixture _autosave1.zip missing; skipping");
                return;
            }
        };

        // The ElectricNetworkManager section in _autosave1.zip begins at
        // stream offset 87422723 (after the eight preceding sub-sections)
        // and the verified walk ends byte-exact at offset 99698028.
        let mut offset = 87422723usize;
        let nets =
            parse_electric_networks(&stream, &mut offset).expect("electric section parses");

        assert_eq!(nets.len(), 95, "net_cnt of _autosave1.zip");
        assert_eq!(offset, 99698028, "walk must land byte-exact on section 10");

        let nonzero = nets
            .iter()
            .filter(|n| n.power_production > 0.0 || n.power_consumption > 0.0)
            .count();
        assert_eq!(nonzero, 33);
    }
}
