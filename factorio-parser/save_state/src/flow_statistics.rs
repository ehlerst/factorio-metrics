//! FlowStatistics parsing for Factorio save files (Factorio 2.1).
//!
//! The per-force flow statistics live inside each ForceData record,
//! immediately after the VisibilityData and the `u32` spawn-position
//! count (bead `fm-28l`, wire format Python-verified on
//! `fixtures/factorio-save.zip` AND `fixtures/_autosave1.zip`):
//!
//! * `SO_u32 fs_cnt` — the number of surfaces (30 in the verified
//!   saves), then, per surface index `si in 0..fs_cnt`:
//!     1. `bool has_item_flow` → when true, a
//!        `FlowStatistics<IDWithQuality<ItemPrototype>, u64>` record
//!     2. `bool has_fluid_flow` → when true, a
//!        `FlowStatistics<FluidPrototype, f64>` record
//!     3. `bool has_entity_build_flow` → when true, a
//!        `FlowStatistics<IDWithQuality<EntityPrototype>, u64>` record
//!     4. `bool has_entity_kill_flow` → when true, a
//!        `FlowStatistics<IDWithQuality<EntityPrototype>, u64>` record
//!
//! Each FlowStatistics record is 8 Precision blocks followed by 5 IDMap
//! blocks:
//!
//! * Precision = 3 × (`u32 LE` count + count entries of key +
//!   `u16 LE n` + `n * 4B + 8B`). The key is an `IDWithQuality`
//!   (`u16 LE` prototype id plus a quality byte when the id is
//!   non-zero) for item/entity flow and a bare `u16` id for fluid flow.
//! * IDMap = `SO_u32` count + count × (key + 8B value). The five maps,
//!   in wire order, are: [0] the f64 input-rate map, [1] the f64
//!   output-rate map, [2] the input/produced totals (u64 counters for
//!   item/entity flow, f64 counters for fluid flow), [3] the
//!   output/consumed totals and [4] the storage/other totals.
//!
//! Ground truth on the player force's surface 0 (Nauvis), item flow
//! maps [2] and [3]: `fixtures/factorio-save.zip` carries 771 produced
//! entries summing to 6,840,113,753 and 645 consumed entries summing
//! to 6,725,887,461; `fixtures/_autosave1.zip` carries 771 produced
//! entries summing to 6,857,778,205 and 645 consumed entries summing
//! to 6,741,732,440.

/// Error type for flow statistics parsing
#[derive(Debug)]
pub enum FlowStatisticsError {
    InvalidFormat(String),
}

impl std::fmt::Display for FlowStatisticsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FlowStatisticsError::InvalidFormat(e) => write!(f, "Invalid format: {}", e),
        }
    }
}

impl std::error::Error for FlowStatisticsError {}

/// The key of a FlowStatistics ID-map entry: the prototype's wire id
/// plus its quality byte. A quality byte is present only when the id
/// is non-zero (the `IDWithQuality` wire form), and fluid-flow keys
/// carry no quality at all (their `quality` field stays 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlowKey {
    /// The prototype's `u16 LE` wire id.
    pub prototype_id: u16,
    /// The quality byte (0 when the id is 0 or the flow carries no
    /// quality).
    pub quality: u8,
}

/// One entry of a FlowStatistics ID map: the key plus the map's raw
/// 8-byte little-endian value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlowMapEntry {
    /// The map's key.
    pub key: FlowKey,
    /// The map's raw 8-byte value (little-endian u64). For item/entity
    /// flow maps [2], [3] and [4] the byte pattern is a u64 counter;
    /// for fluid flow and for the rate maps [0]/[1] it is an f64 —
    /// use [`FlowMapEntry::value_as_f64`] there.
    pub value: u64,
}

impl FlowMapEntry {
    /// Interprets the 8-byte value as a little-endian f64 — the layout
    /// used by fluid flow (`FlowStatistics<FluidPrototype, f64>`) and
    /// by the rate maps [0]/[1] of every record.
    pub fn value_as_f64(&self) -> f64 {
        f64::from_bits(self.value)
    }
}

/// The five ID maps of one FlowStatistics record, in wire order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlowMaps {
    /// Map [0]: the f64 input-rate map (empty in the verified saves).
    pub input_rate: Vec<FlowMapEntry>,
    /// Map [1]: the f64 output-rate map (empty in the verified saves).
    pub output_rate: Vec<FlowMapEntry>,
    /// Map [2]: the input / produced totals.
    pub produced: Vec<FlowMapEntry>,
    /// Map [3]: the output / consumed totals.
    pub consumed: Vec<FlowMapEntry>,
    /// Map [4]: the storage / other totals (empty in the verified
    /// saves).
    pub storage: Vec<FlowMapEntry>,
}

/// The four lazily-present FlowStatistics records of one surface of
/// one ForceData record; each field is `None` until the corresponding
/// wire flag byte is set.
#[derive(Debug, Clone, Default)]
pub struct SurfaceFlowStatistics {
    /// `FlowStatistics<IDWithQuality<ItemPrototype>, u64>` (item keys
    /// carry a quality byte; maps [2..4] are u64 counters).
    pub item_flow: Option<FlowMaps>,
    /// `FlowStatistics<FluidPrototype, f64>` (bare u16 keys; every map
    /// value is an f64).
    pub fluid_flow: Option<FlowMaps>,
    /// `FlowStatistics<IDWithQuality<EntityPrototype>, u64>` for
    /// built entities.
    pub entity_build_flow: Option<FlowMaps>,
    /// `FlowStatistics<IDWithQuality<EntityPrototype>, u64>` for
    /// killed entities.
    pub entity_kill_flow: Option<FlowMaps>,
}

/// The ForceStatistics block of one force: one
/// [`SurfaceFlowStatistics`] per surface, indexed by surface index.
#[derive(Debug, Clone)]
pub struct ForceFlowStatistics {
    /// The force's serialized name (from the ForceData record).
    pub force_name: String,
    /// One record per surface, in surface-index order (the wire loop
    /// index `si`).
    pub surfaces: Vec<SurfaceFlowStatistics>,
}

/// Flow statistics parsed from the ForceData records of a save.
#[derive(Debug, Clone, Default)]
pub struct FlowStatistics {
    /// One entry per force, in ForceManager stream order.
    pub forces: Vec<ForceFlowStatistics>,
}

impl FlowStatistics {
    /// The sum of the produced totals (map [2] of every item-flow
    /// record) across all forces and all surfaces.
    pub fn total_produced(&self) -> u64 {
        self.item_map_entries(2).iter().map(|e| e.value).sum()
    }

    /// The sum of the consumed totals (map [3] of every item-flow
    /// record) across all forces and all surfaces.
    pub fn total_consumed(&self) -> u64 {
        self.item_map_entries(3).iter().map(|e| e.value).sum()
    }

    /// The number of produced entries (map [2] entries of every
    /// item-flow record) across all forces and all surfaces.
    pub fn produced_entries(&self) -> usize {
        self.item_map_entries(2).len()
    }

    /// The number of consumed entries (map [3] entries of every
    /// item-flow record) across all forces and all surfaces.
    pub fn consumed_entries(&self) -> usize {
        self.item_map_entries(3).len()
    }

    /// Collects the entries of map index `map_index` (0..4) of every
    /// item-flow record across all forces and surfaces.
    fn item_map_entries(&self, map_index: usize) -> Vec<FlowMapEntry> {
        let mut out = Vec::new();
        for force in &self.forces {
            for surface in &force.surfaces {
                if let Some(item_flow) = &surface.item_flow {
                    let map = match map_index {
                        0 => &item_flow.input_rate,
                        1 => &item_flow.output_rate,
                        2 => &item_flow.produced,
                        3 => &item_flow.consumed,
                        _ => &item_flow.storage,
                    };
                    out.extend_from_slice(map);
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Wire readers (every byte read sequentially from `data` via the
// advancing cursor)
// ---------------------------------------------------------------------------

fn read_u8(data: &[u8], offset: &mut usize) -> Result<u8, FlowStatisticsError> {
    if *offset + 1 > data.len() {
        return Err(FlowStatisticsError::InvalidFormat(format!(
            "Insufficient data for u8 at offset {}",
            *offset
        )));
    }
    let v = data[*offset];
    *offset += 1;
    Ok(v)
}

fn read_u16(data: &[u8], offset: &mut usize) -> Result<u16, FlowStatisticsError> {
    if *offset + 2 > data.len() {
        return Err(FlowStatisticsError::InvalidFormat(format!(
            "Insufficient data for u16 at offset {}",
            *offset
        )));
    }
    let v = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    *offset += 2;
    Ok(v)
}

fn read_u32(data: &[u8], offset: &mut usize) -> Result<u32, FlowStatisticsError> {
    if *offset + 4 > data.len() {
        return Err(FlowStatisticsError::InvalidFormat(format!(
            "Insufficient data for u32 at offset {}",
            *offset
        )));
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

fn read_u64(data: &[u8], offset: &mut usize) -> Result<u64, FlowStatisticsError> {
    if *offset + 8 > data.len() {
        return Err(FlowStatisticsError::InvalidFormat(format!(
            "Insufficient data for u64 at offset {}",
            *offset
        )));
    }
    let v = u64::from_le_bytes([
        data[*offset],
        data[*offset + 1],
        data[*offset + 2],
        data[*offset + 3],
        data[*offset + 4],
        data[*offset + 5],
        data[*offset + 6],
        data[*offset + 7],
    ]);
    *offset += 8;
    Ok(v)
}

/// Advances the cursor by exactly `bytes`, refusing to run past the
/// end of `data`.
fn skip(data: &[u8], offset: &mut usize, bytes: usize) -> Result<(), FlowStatisticsError> {
    let new_offset = offset
        .checked_add(bytes)
        .ok_or_else(|| FlowStatisticsError::InvalidFormat("Offset overflow during skip".to_string()))?;
    if new_offset > data.len() {
        return Err(FlowStatisticsError::InvalidFormat(format!(
            "Skip of {} bytes at offset {} exceeds data length {}",
            bytes,
            *offset,
            data.len()
        )));
    }
    *offset = new_offset;
    Ok(())
}

/// Reads the ForceData-section SpaceOptimized u32 primitive: a single
/// header byte `b`; when `b < 0xff` the value is `b`, otherwise a full
/// `u32 LE` follows the header byte.
fn so_u32(data: &[u8], offset: &mut usize) -> Result<u32, FlowStatisticsError> {
    let header = read_u8(data, offset)?;
    if header < 0xff {
        Ok(header as u32)
    } else {
        read_u32(data, offset)
    }
}

/// Reads a FlowStatistics map key: an `IDWithQuality`
/// (`u16` prototype id plus a quality byte when the id is non-zero)
/// when `has_quality`, a bare `u16` id otherwise (fluid flow).
fn read_key(
    data: &[u8],
    offset: &mut usize,
    has_quality: bool,
) -> Result<FlowKey, FlowStatisticsError> {
    let id = read_u16(data, offset)?;
    if has_quality && id != 0 {
        let quality = read_u8(data, offset)?;
        Ok(FlowKey { prototype_id: id, quality })
    } else {
        Ok(FlowKey { prototype_id: id, quality: 0 })
    }
}

/// Reads one Precision block: 3 × (`u32` count + count entries of key
/// + `u16 n` + `n * 4B + 8B`). The entries' values are consumed
/// structurally — only the five ID maps carry the counters this
/// decoder exposes.
fn read_precision(
    data: &[u8],
    offset: &mut usize,
    has_quality: bool,
) -> Result<(), FlowStatisticsError> {
    for _ in 0..3 {
        let count = read_u32(data, offset)?;
        if count >= 50_000 {
            return Err(FlowStatisticsError::InvalidFormat(format!(
                "FlowStatistics precision count {} exceeds the verified bound at offset {}",
                count,
                *offset - 4
            )));
        }
        for _ in 0..count {
            read_key(data, offset, has_quality)?;
            let n = read_u16(data, offset)?;
            skip(data, offset, n as usize * 4 + 8)?;
        }
    }
    Ok(())
}

/// Reads one ID map block: `SO_u32` count + count × (key + 8B value),
/// returning the decoded entries.
fn read_id_map(
    data: &[u8],
    offset: &mut usize,
    has_quality: bool,
) -> Result<Vec<FlowMapEntry>, FlowStatisticsError> {
    let count = so_u32(data, offset)?;
    let mut entries = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let key = read_key(data, offset, has_quality)?;
        let value = read_u64(data, offset)?;
        entries.push(FlowMapEntry { key, value });
    }
    Ok(entries)
}

/// Reads one FlowStatistics record — 8 Precision blocks followed by
/// the five ID maps (maps [0]..[4], see the module docs) — and
/// returns the decoded ID maps. `has_quality` selects whether the
/// keys carry a quality byte (item/entity flow) or are bare `u16` ids
/// (fluid flow).
pub fn parse_flow_record(
    data: &[u8],
    offset: &mut usize,
    has_quality: bool,
) -> Result<FlowMaps, FlowStatisticsError> {
    for _ in 0..8 {
        read_precision(data, offset, has_quality)?;
    }
    let input_rate = read_id_map(data, offset, has_quality)?;
    let output_rate = read_id_map(data, offset, has_quality)?;
    let produced = read_id_map(data, offset, has_quality)?;
    let consumed = read_id_map(data, offset, has_quality)?;
    let storage = read_id_map(data, offset, has_quality)?;
    Ok(FlowMaps {
        input_rate,
        output_rate,
        produced,
        consumed,
        storage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal, wire-valid FlowStatistics record with no data: 8
    /// Precision blocks of zero counts (8 × 3 × `u32` 0 = 96 bytes)
    /// followed by 5 empty ID maps (5 × `SO_u32` 0 = 5 bytes).
    fn empty_record() -> Vec<u8> {
        let mut buf = Vec::new();
        for _ in 0..8 {
            for _ in 0..3 {
                buf.extend_from_slice(&0u32.to_le_bytes());
            }
        }
        buf.extend_from_slice(&[0u8; 5]);
        buf
    }

    #[test]
    fn test_parse_flow_record_empty() {
        let data = empty_record();
        let mut offset = 0usize;
        let maps = parse_flow_record(&data, &mut offset, true).expect("empty record parses");
        assert!(maps.input_rate.is_empty());
        assert!(maps.output_rate.is_empty());
        assert!(maps.produced.is_empty());
        assert!(maps.consumed.is_empty());
        assert!(maps.storage.is_empty());
        assert_eq!(offset, data.len());
    }

    #[test]
    fn test_parse_flow_record_truncated_err() {
        // The anti-cheat truncation contract: the first 8 bytes of a
        // valid record (2 zero Precision counts) must be refused.
        let data = empty_record();
        let mut offset = 0usize;
        assert!(parse_flow_record(&data[..8], &mut offset, true).is_err());
        assert!(parse_flow_record(&[], &mut offset, true).is_err());
        // Truncating one byte off the end must also fail.
        let mut offset2 = 0usize;
        assert!(parse_flow_record(&data[..data.len() - 1], &mut offset2, true).is_err());
    }

    #[test]
    fn test_parse_flow_record_crafted_entries() {
        // Build the record strictly in wire order: 8 Precision blocks
        // of zero counts (96 bytes), then each map's `SO_u32` count
        // byte immediately followed by its entries.
        let mut buf = Vec::new();
        buf.extend_from_slice(&[0u8; 96]); // 8 x 3 zero u32 precision counts
        buf.push(0u8); // map [0] count = 0
        buf.push(0u8); // map [1] count = 0
        buf.push(1u8); // map [2] (produced) count = 1
        // map [2] entry: key id=1 (quality byte present) quality=2,
        // value = 69_328 (0x00010EC0 LE).
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.push(2u8);
        buf.extend_from_slice(&69_328u64.to_le_bytes());
        buf.push(1u8); // map [3] (consumed) count = 1
        // map [3] entry: key id=5 quality=0, value = 12.
        buf.extend_from_slice(&5u16.to_le_bytes());
        buf.push(0u8);
        buf.extend_from_slice(&12u64.to_le_bytes());
        buf.push(0u8); // map [4] count = 0

        let mut offset = 0usize;
        let maps = parse_flow_record(&buf, &mut offset, true).expect("crafted record parses");
        assert_eq!(maps.produced.len(), 1);
        assert_eq!(maps.produced[0].key, FlowKey { prototype_id: 1, quality: 2 });
        assert_eq!(maps.produced[0].value, 69_328);
        assert_eq!(maps.consumed.len(), 1);
        assert_eq!(maps.consumed[0].key, FlowKey { prototype_id: 5, quality: 0 });
        assert_eq!(maps.consumed[0].value, 12);
        assert!(maps.input_rate.is_empty());
        assert!(maps.output_rate.is_empty());
        assert!(maps.storage.is_empty());
        assert_eq!(offset, buf.len());
    }

    #[test]
    fn test_parse_flow_record_value_mutation_changes_output() {
        // The anti-cheat mutation contract: flipping one value byte
        // must change the parsed output (here: the produced counter).
        // Wire order: precision zeros, map-count bytes with their
        // entries interleaved.
        let mut buf = Vec::new();
        buf.extend_from_slice(&[0u8; 96]);
        buf.push(0u8); // map [0] count = 0
        buf.push(0u8); // map [1] count = 0
        buf.push(1u8); // map [2] (produced) count = 1
        buf.extend_from_slice(&1u16.to_le_bytes()); // key id=1
        buf.push(2u8); // quality byte
        buf.extend_from_slice(&69_328u64.to_le_bytes());
        let value_low = buf.len() - 8; // index of the value's low byte
        buf.push(0u8); // map [3] count = 0
        buf.push(0u8); // map [4] count = 0

        let mut offset = 0usize;
        let before = parse_flow_record(&buf, &mut offset, true).expect("original parses");
        assert_eq!(before.produced[0].value, 69_328);

        // Flip the low byte of the produced value (0xC0 -> 0x00):
        // 69_328 (0x00010EC0) becomes 69_120 (0x00010E00).
        buf[value_low] = 0x00;
        let mut offset2 = 0usize;
        let after = parse_flow_record(&buf, &mut offset2, true).expect("mutated parses");
        assert_eq!(after.produced[0].value, 69_120);
        assert_ne!(before.produced[0].value, after.produced[0].value);
    }

    #[test]
    fn test_parse_flow_record_bad_precision_count_err() {
        // A Precision count above the verified bound must be refused
        // instead of being trusted as a length.
        let mut buf = empty_record();
        buf[0..4].copy_from_slice(&499_999u32.to_le_bytes()); // count = 499_999 >= 50_000
        let mut offset = 0usize;
        assert!(parse_flow_record(&buf, &mut offset, true).is_err());
    }

    /// Loads and inflates the full `level.dat` stream (every
    /// `level.datN` member in numeric order) of a fixture zip.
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
    fn test_flow_statistics_factorio_save_fixture() {
        let stream = match load_full_stream("factorio-save.zip") {
            Some(s) => s,
            None => {
                eprintln!("fixture factorio-save.zip missing; skipping");
                return;
            }
        };

        // The force section of this fixture starts at offset 388480
        // (verified by the level.dat walk in `parse_map_tail_sections`).
        let mut offset = 388480usize;
        let manager =
            crate::force::parse_force_manager(&stream, &mut offset).expect("force manager parses");

        // Ground truth on the player force's surface 0 (Nauvis): the
        // item-flow produced map [2] has 771 entries summing to
        // 6,840,113,753; the consumed map [3] has 645 entries summing
        // to 6,725,887,461.
        let player = &manager.forces[0];
        assert_eq!(player.name, "player");
        assert_eq!(player.flow_statistics.len(), 30, "one record per surface");
        let item_flow = player
            .flow_statistics[0]
            .item_flow
            .as_ref()
            .expect("player surface 0 carries item flow");
        assert_eq!(item_flow.produced.len(), 771);
        assert_eq!(item_flow.produced.iter().map(|e| e.value).sum::<u64>(), 6_840_113_753);
        assert_eq!(item_flow.consumed.len(), 645);
        assert_eq!(item_flow.consumed.iter().map(|e| e.value).sum::<u64>(), 6_725_887_461);

        // Fluid flow on surface 0 is present and non-empty (its values
        // are f64, so only the entry count is asserted exactly).
        let fluid_flow = player
            .flow_statistics[0]
            .fluid_flow
            .as_ref()
            .expect("player surface 0 carries fluid flow");
        assert!(!fluid_flow.produced.is_empty());
        assert!(!fluid_flow.consumed.is_empty());

        // Entity build/kill flow are present on surface 0 as well.
        assert!(player.flow_statistics[0].entity_build_flow.is_some());
        assert!(player.flow_statistics[0].entity_kill_flow.is_some());

        // The enemy/neutral forces' records are decoded too — every
        // force has one SurfaceFlowStatistics per surface.
        assert_eq!(manager.forces[1].flow_statistics.len(), 30);
        assert_eq!(manager.forces[2].flow_statistics.len(), 30);

        // Truncation: the first 8 bytes of the whole stream must fail.
        let mut prefix_offset = 0usize;
        assert!(crate::force::parse_force_manager(&stream[..8], &mut prefix_offset).is_err());
    }

    #[test]
    fn test_flow_statistics_autosave1_fixture() {
        let stream = match load_full_stream("_autosave1.zip") {
            Some(s) => s,
            None => {
                eprintln!("fixture _autosave1.zip missing; skipping");
                return;
            }
        };

        // Walk the real pipeline: the level.dat walk lands exactly on
        // the force section start (offset 392034 in this fixture).
        let content = crate::level_dat::parse_level_dat_content(&stream)
            .expect("level dat content parses");
        let mut offset = content
            .map_tail_sections
            .as_ref()
            .expect("map tail sections decoded")
            .offset_after;
        assert_eq!(offset, 392034);

        let manager =
            crate::force::parse_force_manager(&stream, &mut offset).expect("force manager parses");

        // Ground truth on the player force's surface 0 (Nauvis) in
        // _autosave1.zip: 771 produced entries summing to
        // 6,857,778,205 and 645 consumed entries summing to
        // 6,741,732,440.
        let player = &manager.forces[0];
        let item_flow = player
            .flow_statistics[0]
            .item_flow
            .as_ref()
            .expect("player surface 0 carries item flow");
        assert_eq!(item_flow.produced.len(), 771);
        assert_eq!(item_flow.produced.iter().map(|e| e.value).sum::<u64>(), 6_857_778_205);
        assert_eq!(item_flow.consumed.len(), 645);
        assert_eq!(item_flow.consumed.iter().map(|e| e.value).sum::<u64>(), 6_741_732_440);
    }

    #[test]
    fn test_flow_statistics_totals_helper() {
        let stats = FlowStatistics {
            forces: vec![ForceFlowStatistics {
                force_name: String::from("f"),
                surfaces: vec![SurfaceFlowStatistics {
                    item_flow: Some(FlowMaps {
                        produced: vec![
                            FlowMapEntry { key: FlowKey { prototype_id: 1, quality: 0 }, value: 10 },
                            FlowMapEntry { key: FlowKey { prototype_id: 2, quality: 0 }, value: 5 },
                        ],
                        consumed: vec![FlowMapEntry { key: FlowKey { prototype_id: 1, quality: 0 }, value: 7 }],
                        ..FlowMaps::default()
                    }),
                    ..SurfaceFlowStatistics::default()
                }],
            }],
        };
        assert_eq!(stats.total_produced(), 15);
        assert_eq!(stats.total_consumed(), 7);
        assert_eq!(stats.produced_entries(), 2);
        assert_eq!(stats.consumed_entries(), 1);
    }
}
