//! ForceManager parsing for Factorio save files (Factorio 2.1).
//!
//! The ForceManager section begins immediately after the `Map::save` tail
//! section — offset 388480 in the inflated stream of
//! `fixtures/factorio-save.zip` and offset 392034 in
//! `fixtures/_autosave1.zip` — and ends at offset 85509826 in
//! `fixtures/factorio-save.zip` and offset 85585830 in
//! `fixtures/_autosave1.zip`.
//!
//! NOTE (bead fm-5ea): that end offset is the first byte of the
//! POST-FORCE section, which is NOT the Surface section. The bytes there
//! are an SO_u32 count (53461 in factorio-save.zip) followed by exactly
//! that many 0x01 bytes — a count-prefixed byte array belonging to the
//! next Map::save sub-section (the decompiled save order puts
//! RawPointerToTargetable / ElectricNetworkManager / FluidBuffer /
//! HeatBufferGroup / Inventory / LocalisedString between the force
//! section and the Surface::save() loop, which runs much later in the
//! stream). The real Surface section start is not yet identified.
//!
//! Wire format (100% Python-verified on both fixtures, bead `fm-1hg`;
//! reference decoder `decode_forcedata.py`):
//!
//! * `u32 LE force_count`, followed by that many ForceData records.
//! * Each ForceData record is, in order: a `u8 force_index`, an
//!   `SO_str name`, three flag bytes, the EvolutionFactors map, the
//!   recipe and technology ID sections, the ResearchManager block,
//!   LogisticManagers, ConstructionManagers, the SpacePlatforms (each
//!   carrying a NavMesh and a train-style Schedulable),
//!   SpacePlatformToBeDeleted, CustomChartTags, the ID-indexed data
//!   block, a fixed combat/modifier scalar block, Charts/SubCharts,
//!   VisibilityData, per-surface ForceStatistics (FlowStatistics), tail
//!   scalars, two LogisticGroup maps, a surface-index vector, the
//!   discovered-space-location list, per-surface targeter lists and the
//!   OrbitalLogistics entries.
//! * After the records: `u32 LE forces_to_delete` followed by that many
//!   `u16 LE` force IDs.
//!
//! Every field is read sequentially from `data` via the advancing cursor.
//! Sub-sections whose values are not yet semantically mapped (research
//! progress values, entity lists, nav-mesh cells, …) are consumed
//! structurally and their counts are reported instead of the raw bytes.
//! No fixture literal strings appear outside of the test module.

use crate::flow_statistics::{parse_flow_record, FlowMaps, SurfaceFlowStatistics};
use crate::LogisticNetwork;

/// Error type for force parsing
#[derive(Debug)]
pub enum ForceError {
    InvalidFormat(String),
    Io(std::io::Error),
}

impl std::fmt::Display for ForceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ForceError::InvalidFormat(e) => write!(f, "Invalid format: {}", e),
            ForceError::Io(e) => write!(f, "IO error: {}", e),
        }
    }
}

impl std::error::Error for ForceError {}

impl From<std::io::Error> for ForceError {
    fn from(error: std::io::Error) -> Self {
        ForceError::Io(error)
    }
}

/// One space platform owned by a force: the decoded identity fields of
/// the SpacePlatform record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpacePlatform {
    /// The platform's leading `u32 LE` index field.
    pub index: u32,
    /// The platform state discriminator byte.
    pub state: u8,
    /// The platform name string.
    pub name: String,
}

/// One ForceData record decoded from the ForceManager section.
#[derive(Debug, Clone)]
pub struct Force {
    /// The force's serialized name (decoded from the record's `SO_str`).
    pub name: String,
    /// The force's wire index (`u8`, 1-based in the verified saves).
    pub force_index: u8,
    /// The number of technologies in the record's Technologies section
    /// (`u16 LE` count).
    pub technology_count: u16,
    /// The number of research-progress entries in the ResearchManager
    /// block (the entries are consumed structurally; their values are not
    /// semantically mapped by this decoder).
    pub research_progress_entries: u32,
    /// The space platforms owned by this force, in stream order.
    pub space_platforms: Vec<SpacePlatform>,
    /// The per-surface ForceStatistics block of the record: one
    /// [`SurfaceFlowStatistics`] per surface (surface-index order),
    /// each carrying the lazily-present item/fluid/entity-build/
    /// entity-kill FlowStatistics ID maps (bead fm-28l).
    pub flow_statistics: Vec<SurfaceFlowStatistics>,
    /// The logistic networks owned by this force's LogisticNetworkManager
    /// records — each a network id plus the counts of its LogisticSupply
    /// entries and request entries — in stream order across every present
    /// manager of the force (bead fm-ucr).
    pub logistic_networks: Vec<LogisticNetwork>,
}

impl Force {
    /// Creates a force record with the given name and wire index.
    pub fn new(name: String, force_index: u8) -> Self {
        Force {
            name,
            force_index,
            technology_count: 0,
            research_progress_entries: 0,
            space_platforms: Vec::new(),
            flow_statistics: Vec::new(),
            logistic_networks: Vec::new(),
        }
    }
}

/// The complete ForceManager section: the ForceData records plus the
/// trailing `forces_to_delete` ID list.
#[derive(Debug, Clone)]
pub struct ForceManager {
    /// The decoded ForceData records, in stream order.
    pub forces: Vec<Force>,
    /// The `u16 LE` force IDs listed in the trailing
    /// `forces_to_delete` section (empty when the count is zero).
    pub forces_to_delete: Vec<u16>,
    /// The stream offset immediately after the section — the first byte
    /// of the post-force section (NOT the Surface section; see the
    /// module-level note about bead fm-5ea).
    pub offset_after: usize,
}

// ---------------------------------------------------------------------------
// Primitive readers (the Map::save wire primitives: SO_u32 is the
// one-byte-header form, NOT the LEB128 varint used by the stream prologue)
// ---------------------------------------------------------------------------

fn read_u8(data: &[u8], offset: &mut usize) -> Result<u8, ForceError> {
    if *offset + 1 > data.len() {
        return Err(ForceError::InvalidFormat(format!(
            "Insufficient data for u8 at offset {}",
            *offset
        )));
    }
    let v = data[*offset];
    *offset += 1;
    Ok(v)
}

/// Reads one byte that must be `0x00` or `0x01`.
fn read_bool(data: &[u8], offset: &mut usize) -> Result<bool, ForceError> {
    let byte = read_u8(data, offset)?;
    if byte > 1 {
        return Err(ForceError::InvalidFormat(format!(
            "Invalid bool byte 0x{:02x} at offset {}",
            byte,
            *offset - 1
        )));
    }
    Ok(byte != 0)
}

fn read_u16(data: &[u8], offset: &mut usize) -> Result<u16, ForceError> {
    if *offset + 2 > data.len() {
        return Err(ForceError::InvalidFormat(format!(
            "Insufficient data for u16 at offset {}",
            *offset
        )));
    }
    let v = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    *offset += 2;
    Ok(v)
}

fn read_i16(data: &[u8], offset: &mut usize) -> Result<i16, ForceError> {
    Ok(read_u16(data, offset)? as i16)
}

fn read_u32(data: &[u8], offset: &mut usize) -> Result<u32, ForceError> {
    if *offset + 4 > data.len() {
        return Err(ForceError::InvalidFormat(format!(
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

fn read_i32(data: &[u8], offset: &mut usize) -> Result<i32, ForceError> {
    Ok(read_u32(data, offset)? as i32)
}

/// Advances the cursor by exactly `bytes`, refusing to run past the end
/// of `data`.
fn skip(data: &[u8], offset: &mut usize, bytes: usize) -> Result<(), ForceError> {
    let new_offset = offset
        .checked_add(bytes)
        .ok_or_else(|| ForceError::InvalidFormat("Offset overflow during skip".to_string()))?;
    if new_offset > data.len() {
        return Err(ForceError::InvalidFormat(format!(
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
fn so_u32(data: &[u8], offset: &mut usize) -> Result<u32, ForceError> {
    let header = read_u8(data, offset)?;
    if header < 0xff {
        Ok(header as u32)
    } else {
        read_u32(data, offset)
    }
}

/// Reads an `SO_str` (SpaceOptimized-length-prefixed UTF-8 string).
fn so_string(data: &[u8], offset: &mut usize) -> Result<String, ForceError> {
    let length = so_u32(data, offset)? as usize;
    if *offset + length > data.len() {
        return Err(ForceError::InvalidFormat(format!(
            "Insufficient data for SO string of length {} at offset {}",
            length, *offset
        )));
    }
    let s = String::from_utf8(data[*offset..*offset + length].to_vec())
        .map_err(|e| ForceError::InvalidFormat(format!("Invalid SO string payload: {}", e)))?;
    *offset += length;
    Ok(s)
}

/// Reads an `IDWithQuality` reference: `u16 LE` prototype id plus a
/// quality byte when the id is non-zero.
fn read_id_with_quality(
    data: &[u8],
    offset: &mut usize,
) -> Result<(u16, Option<u8>), ForceError> {
    let id = read_u16(data, offset)?;
    if id != 0 {
        Ok((id, Some(read_u8(data, offset)?)))
    } else {
        Ok((id, None))
    }
}

/// A Factorio `MapPosition`: an `i16` x-tag; when the tag is `0x7fff`
/// two `i32` coordinates follow (10 bytes), otherwise an `i16` y follows
/// (4 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MapPosition {
    /// Relative form: (x-tag, y).
    Relative(i16, i16),
    /// Absolute form (x-tag == 0x7fff): (x, y).
    Absolute(i32, i32),
}

fn read_map_position(data: &[u8], offset: &mut usize) -> Result<MapPosition, ForceError> {
    let tag = read_u16(data, offset)?;
    if tag == 0x7fff {
        let x = read_i32(data, offset)?;
        let y = read_i32(data, offset)?;
        Ok(MapPosition::Absolute(x, y))
    } else {
        let dy = read_i16(data, offset)?;
        Ok(MapPosition::Relative(tag as i16, dy))
    }
}

/// Reads a `std::set<uint64>`-style block: `SO_u32` count + count * 8B.
fn read_std_set_u64(data: &[u8], offset: &mut usize) -> Result<u32, ForceError> {
    let count = so_u32(data, offset)?;
    skip(data, offset, count as usize * 8)?;
    Ok(count)
}

/// Reads an IntrusiveList whose entries are 2-byte-wide
/// (presence byte plus an optional value byte).
fn read_intrusive_list_2b(data: &[u8], offset: &mut usize) -> Result<u32, ForceError> {
    let count = so_u32(data, offset)?;
    for _ in 0..count {
        let has_value = read_bool(data, offset)?;
        if has_value {
            read_u8(data, offset)?;
        }
    }
    Ok(count)
}

// ---------------------------------------------------------------------------
// Compound sub-structures
// ---------------------------------------------------------------------------

/// Reads a `LogisticSupply` block: `u16` count, then per entry an
/// `IDWithQuality` plus four groups (the third group prefixed by an
/// IntrusiveList) of `u32 c + c * 10B`; a trailing IntrusiveList.
fn read_logistic_supply(data: &[u8], offset: &mut usize) -> Result<u16, ForceError> {
    let count = read_u16(data, offset)?;
    for _ in 0..count {
        read_id_with_quality(data, offset)?;
        for group in 0..4u8 {
            if group == 2 {
                read_intrusive_list_2b(data, offset)?;
            }
            let entries = read_u32(data, offset)?;
            skip(data, offset, entries as usize * 10)?;
        }
    }
    read_intrusive_list_2b(data, offset)?;
    Ok(count)
}

/// Reads the NavMesh of a SpacePlatform (two MapPositions, two
/// u64-sets, per-cell and per-edge sets, the point-set blocks, the
/// bounding MapPosition and the ray-search count, which must be zero in
/// the verified saves).
fn read_navmesh(data: &[u8], offset: &mut usize) -> Result<(), ForceError> {
    read_map_position(data, offset)?;
    read_map_position(data, offset)?;
    skip(data, offset, 4)?;
    read_std_set_u64(data, offset)?;
    read_std_set_u64(data, offset)?;

    let cells = so_u32(data, offset)?;
    for _ in 0..cells {
        skip(data, offset, 24)?;
        read_std_set_u64(data, offset)?;
        read_std_set_u64(data, offset)?;
    }

    let edges = so_u32(data, offset)?;
    for _ in 0..edges {
        skip(data, offset, 21)?;
        read_std_set_u64(data, offset)?;
        read_std_set_u64(data, offset)?;
        read_std_set_u64(data, offset)?;
    }

    let c1 = so_u32(data, offset)?;
    skip(data, offset, c1 as usize * 8)?;
    let c2 = so_u32(data, offset)?;
    skip(data, offset, c2 as usize * 16)?;
    let c2b = so_u32(data, offset)?;
    for _ in 0..c2b {
        skip(data, offset, 8)?;
        read_std_set_u64(data, offset)?;
        read_std_set_u64(data, offset)?;
    }
    let c3 = so_u32(data, offset)?;
    skip(data, offset, c3 as usize * 8)?;
    read_std_set_u64(data, offset)?;
    skip(data, offset, 16)?;
    let c4 = so_u32(data, offset)?;
    skip(data, offset, c4 as usize * 8)?;
    let c5 = so_u32(data, offset)?;
    skip(data, offset, c5 as usize * 8)?;
    read_std_set_u64(data, offset)?;
    skip(data, offset, 8)?;
    let c6 = so_u32(data, offset)?;
    skip(data, offset, c6 as usize * 28)?;
    read_map_position(data, offset)?;
    skip(data, offset, 5)?;
    read_std_set_u64(data, offset)?;
    read_std_set_u64(data, offset)?;

    let ray_search = so_u32(data, offset)?;
    if ray_search != 0 {
        return Err(ForceError::InvalidFormat(format!(
            "NavMesh ray-search count {} is non-zero at offset {}",
            ray_search,
            *offset - 1
        )));
    }
    Ok(())
}

/// Reads one SpacePlatform record and returns its decoded identity
/// fields (index, state, name). The record's NavMesh, Schedulable and
/// entity lists are consumed structurally.
fn read_space_platform(data: &[u8], offset: &mut usize) -> Result<SpacePlatform, ForceError> {
    let index = read_u32(data, offset)?;
    let state = read_u8(data, offset)?;
    // States whose bit is set in 0x103 carry an IDWithQuality.
    if state < 32 && (0x103u32 >> state) & 1 == 1 {
        read_id_with_quality(data, offset)?;
    }
    let at_location = read_bool(data, offset)?;
    read_u16(data, offset)?;
    if !at_location {
        skip(data, offset, 8)?;
    }
    read_u16(data, offset)?;
    skip(data, offset, 12)?;
    so_u32(data, offset)?; // count-only field (payload not serialized)
    read_navmesh(data, offset)?;

    let targeters = so_u32(data, offset)?;
    for _ in 0..targeters {
        read_u8(data, offset)?;
        read_map_position(data, offset)?;
        skip(data, offset, 7)?;
    }

    let extra_groups = so_u32(data, offset)?;
    if extra_groups != 0 {
        return Err(ForceError::InvalidFormat(format!(
            "SpacePlatform extra-group count {} is non-zero at offset {}",
            extra_groups,
            *offset - 1
        )));
    }

    let c7162 = so_u32(data, offset)?;
    for _ in 0..c7162 {
        skip(data, offset, 4)?;
        read_id_with_quality(data, offset)?;
        skip(data, offset, 8)?;
    }
    skip(data, offset, 6)?;

    let action_count = so_u32(data, offset)?;
    skip(data, offset, action_count as usize * 37)?;

    let station_count = so_u32(data, offset)?;
    for _ in 0..station_count {
        read_id_with_quality(data, offset)?;
        let tail = so_u32(data, offset)?;
        skip(data, offset, tail as usize)?;
    }

    let name = so_string(data, offset)?;

    // The platform's Schedulable block shares the exact wire layout of
    // the train Schedulable decoded by the level.dat walk.
    if let Err(e) = crate::level_dat::parse_schedulable(data, offset) {
        return Err(ForceError::InvalidFormat(format!(
            "SpacePlatform schedulable block: {}",
            e
        )));
    }

    for _ in 0..5 {
        let ce_cnt = so_u32(data, offset)?;
        for _ in 0..ce_cnt {
            read_u8(data, offset)?;
            read_id_with_quality(data, offset)?;
            skip(data, offset, 5)?;
        }
    }
    read_id_with_quality(data, offset)?;

    let c7577 = so_u32(data, offset)?;
    for _ in 0..c7577 {
        read_id_with_quality(data, offset)?;
        skip(data, offset, 4)?;
    }
    skip(data, offset, 1)?;

    let c7666 = so_u32(data, offset)?;
    for _ in 0..c7666 {
        read_id_with_quality(data, offset)?;
        skip(data, offset, 2)?;
    }
    skip(data, offset, 2)?;

    let c7724 = so_u32(data, offset)?;
    skip(data, offset, c7724 as usize * 10)?;
    let c7772 = so_u32(data, offset)?;
    skip(data, offset, c7772 as usize * 12)?;
    let c7850 = so_u32(data, offset)?;
    if c7850 != 0 {
        skip(data, offset, c7850 as usize * 2 + 1)?;
    }
    read_map_position(data, offset)?;
    read_map_position(data, offset)?;
    skip(data, offset, 20)?;

    so_u32(data, offset)?; // count-only field (payload not serialized)
    skip(data, offset, 8)?;

    let jobs = so_u32(data, offset)?;
    for _ in 0..jobs {
        read_id_with_quality(data, offset)?;
        read_map_position(data, offset)?;
        skip(data, offset, 40)?;
    }
    skip(data, offset, 28)?;

    Ok(SpacePlatform { index, state, name })
}

/// Reads one FlowStatistics record (8 Precision blocks + 5 ID maps,
/// see [`crate::flow_statistics::parse_flow_record`]) and decodes the
/// ID-map values instead of skipping them (bead fm-28l).
fn read_flow_record(
    data: &[u8],
    offset: &mut usize,
    has_quality: bool,
) -> Result<FlowMaps, ForceError> {
    parse_flow_record(data, offset, has_quality)
        .map_err(|e| ForceError::InvalidFormat(e.to_string()))
}

/// Reads a (possibly nested) LocalisedString: a `u8` mode byte; when
/// non-zero, an `SO_str` key, a `u8` parameter count and that many
/// nested LocalisedStrings.
fn read_localised_string(data: &[u8], offset: &mut usize) -> Result<(), ForceError> {
    let mode = read_u8(data, offset)?;
    if mode != 0 {
        so_string(data, offset)?;
        let params = read_u8(data, offset)? as usize;
        for _ in 0..params {
            read_localised_string(data, offset)?;
        }
    }
    Ok(())
}

/// Reads one LogisticGroup entry (after its name string): `SO_u32 fc`
/// count of (u8 stype + kind payload + 16B) items, a bool, `SO_u32 tc`
/// bytes and `SO_u32 lc` LocalisedStrings.
fn read_logistic_group(data: &[u8], offset: &mut usize) -> Result<(), ForceError> {
    let fc = so_u32(data, offset)?;
    for _ in 0..fc {
        let stype = read_u8(data, offset)?;
        match stype {
            6 => {
                read_u8(data, offset)?;
            }
            0 => {
                read_id_with_quality(data, offset)?;
            }
            _ => {
                skip(data, offset, 3)?;
            }
        }
        skip(data, offset, 16)?;
    }
    read_bool(data, offset)?;
    let tc = so_u32(data, offset)?;
    skip(data, offset, tc as usize)?;
    let lc = so_u32(data, offset)?;
    for _ in 0..lc {
        read_localised_string(data, offset)?;
    }
    Ok(())
}

/// Reads the LogisticManagers section: `u32` count of managers, each a
/// presence byte and (when present) the robot count, a targeter list,
/// and the network list with its LogisticSupply and request lists.
///
/// Every network's identity and size are captured (not merely consumed):
/// the network id, the count of its LogisticSupply entries and the count
/// of its request entries are returned as [`LogisticNetwork`] records in
/// stream order, across every present manager of the force (bead fm-ucr).
fn read_logistic_managers(
    data: &[u8],
    offset: &mut usize,
) -> Result<Vec<LogisticNetwork>, ForceError> {
    let mut networks = Vec::new();
    let lm_count = read_u32(data, offset)?;
    for _ in 0..lm_count {
        let has_lm = read_bool(data, offset)?;
        if !has_lm {
            continue;
        }
        let rob_cnt = so_u32(data, offset)?;
        skip(data, offset, rob_cnt as usize)?;
        read_intrusive_list_2b(data, offset)?;
        let net_cnt = read_u32(data, offset)?;
        for _ in 0..net_cnt {
            let net_id = read_u32(data, offset)?; // network id
            so_string(data, offset)?; // network name
            skip(data, offset, 12)?;
            let supply_count = read_logistic_supply(data, offset)?;
            let ent_cnt = so_u32(data, offset)?;
            skip(data, offset, ent_cnt as usize)?;
            let nrob_cnt = so_u32(data, offset)?;
            skip(data, offset, nrob_cnt as usize)?;
            for _ in 0..6 {
                read_intrusive_list_2b(data, offset)?;
            }
            let req_cnt = so_u32(data, offset)?;
            for _ in 0..req_cnt {
                read_id_with_quality(data, offset)?;
            }
            for _ in 0..req_cnt {
                for _ in 0..3 {
                    read_intrusive_list_2b(data, offset)?;
                }
            }
            networks.push(LogisticNetwork {
                id: net_id,
                request_count: req_cnt as u64,
                supply_count: supply_count as u64,
            });
        }
    }
    Ok(networks)
}

/// Reads the ConstructionManagers section: `u32` count of records, each
/// a presence byte and (when present) six 1-byte vectors, two 10-byte
/// vectors, two 8-byte vectors, two 9-byte vectors, the priority /
/// interrupt / claim-length vectors and three scalar counts that must
/// be zero in the verified saves.
fn read_construction_managers(data: &[u8], offset: &mut usize) -> Result<u32, ForceError> {
    let cm_count = read_u32(data, offset)?;
    for i in 0..cm_count {
        let has_cm = read_bool(data, offset)?;
        if !has_cm {
            continue;
        }
        for _ in 0..6 {
            let c = so_u32(data, offset)?;
            skip(data, offset, c as usize)?;
        }
        for _ in 0..2 {
            let c = so_u32(data, offset)?;
            skip(data, offset, c as usize * 10)?;
        }
        for _ in 0..2 {
            let c = so_u32(data, offset)?;
            skip(data, offset, c as usize * 8)?;
        }
        for _ in 0..2 {
            let c = so_u32(data, offset)?;
            skip(data, offset, c as usize * 9)?;
        }
        let pc = so_u32(data, offset)?;
        skip(data, offset, pc as usize * 5)?;
        let ic = so_u32(data, offset)?;
        skip(data, offset, ic as usize)?;
        let cl = so_u32(data, offset)?;
        skip(data, offset, cl as usize * 5)?;
        for _ in 0..3 {
            let ec = so_u32(data, offset)?;
            if ec != 0 {
                return Err(ForceError::InvalidFormat(format!(
                    "ConstructionManager[{}] trailing count {} is non-zero at offset {}",
                    i,
                    ec,
                    *offset - 1
                )));
            }
        }
    }
    Ok(cm_count)
}

/// Reads the CustomChartTags section: a `u32` next-id, then per surface
/// a surface index and `SO_u32` tags of (MapPosition, SO_str text,
/// u32 number, u8 stype + kind payload, u8 last-user).
fn read_custom_chart_tags(data: &[u8], offset: &mut usize) -> Result<(), ForceError> {
    read_u32(data, offset)?; // next tag id
    let surf_cnt = so_u32(data, offset)?;
    for _ in 0..surf_cnt {
        so_u32(data, offset)?; // surface index
        let tcnt = so_u32(data, offset)?;
        for _ in 0..tcnt {
            read_map_position(data, offset)?;
            so_string(data, offset)?;
            read_u32(data, offset)?;
            let stype = read_u8(data, offset)?;
            if stype == 6 {
                read_u8(data, offset)?;
            } else {
                read_id_with_quality(data, offset)?;
            }
            read_u8(data, offset)?; // last user
        }
    }
    Ok(())
}

/// Reads the Charts/SubCharts section: `u32` chart count, each with a
/// surface index, `u32` sub-charts of (i32 x, i32 y, u32 tag bytes,
/// 32x32 palette-RLE pixels, 8B tail), a deleted-sub-chart vector and a
/// 5-byte tail.
fn read_charts(data: &[u8], offset: &mut usize) -> Result<(), ForceError> {
    let chart_cnt = read_u32(data, offset)?;
    for _ in 0..chart_cnt {
        so_u32(data, offset)?; // surface index
        let sc_cnt = read_u32(data, offset)?;
        let mut palette_size = 0u32;
        for _ in 0..sc_cnt {
            read_i32(data, offset)?;
            read_i32(data, offset)?;
            let tag_cnt = read_u32(data, offset)?;
            skip(data, offset, tag_cnt as usize)?;

            // The 32x32 = 1024-pixel palette RLE block: an index byte
            // (a fresh index extends the palette by 3 bytes), then a
            // run-length byte that re-emits the pixel.
            let mut pixels = 0usize;
            let mut run = 0u8;
            while pixels < 1024 {
                if run == 0 {
                    let idx = read_u8(data, offset)? as u32;
                    if idx >= palette_size {
                        skip(data, offset, 3)?;
                        palette_size += 1;
                    }
                    run = read_u8(data, offset)?;
                } else {
                    run -= 1;
                }
                pixels += 1;
            }
            skip(data, offset, 8)?;
        }
        let d_cnt = so_u32(data, offset)?;
        for _ in 0..d_cnt {
            skip(data, offset, 8)?;
            let cc = so_u32(data, offset)?;
            skip(data, offset, cc as usize * 8)?;
        }
        skip(data, offset, 5)?;
    }
    Ok(())
}

/// Reads the OrbitalLogistics section: `SO_u32` count of entries of
/// (u16 location, three one-byte vectors, u32, LogisticSupply, four
/// targeter lists, and the request ID + list blocks).
fn read_orbital_logistics(data: &[u8], offset: &mut usize) -> Result<u32, ForceError> {
    let ol_count = so_u32(data, offset)?;
    for _ in 0..ol_count {
        read_u16(data, offset)?; // location id
        let sp = so_u32(data, offset)?;
        skip(data, offset, sp as usize)?;
        let rs = so_u32(data, offset)?;
        skip(data, offset, rs as usize)?;
        let cl = so_u32(data, offset)?;
        skip(data, offset, cl as usize)?;
        read_u32(data, offset)?;
        read_logistic_supply(data, offset)?;
        for _ in 0..4 {
            read_intrusive_list_2b(data, offset)?;
        }
        let req_cnt = so_u32(data, offset)?;
        for _ in 0..req_cnt {
            read_id_with_quality(data, offset)?;
        }
        for _ in 0..req_cnt {
            for _ in 0..3 {
                read_intrusive_list_2b(data, offset)?;
            }
        }
    }
    Ok(ol_count)
}

/// Reads one ForceData record and returns the decoded [`Force`].
fn parse_force_data(data: &[u8], offset: &mut usize) -> Result<Force, ForceError> {
    let force_index = read_u8(data, offset)?;
    let name = so_string(data, offset)?;
    skip(data, offset, 3)?; // three flag bytes

    // EvolutionFactors: SO_u32 count + count * (SO_u32 surface index +
    // 7 f64 factors = 57 bytes per entry).
    let evo_cnt = so_u32(data, offset)?;
    for _ in 0..evo_cnt {
        so_u32(data, offset)?;
        skip(data, offset, 7 * 8)?;
    }

    // Recipes: u16 count + (count - 1) * 8B; the first recipe record is
    // implicit on the wire, so a count of 0 contributes no bytes.
    let recipe_count = read_u16(data, offset)?;
    skip(data, offset, recipe_count.saturating_sub(1) as usize * 8)?;

    // Technologies: u16 count + (count - 1) entries of (bool, bool,
    // SO_u32 level, bool has_trigger[, u8 kind, bool, kind payload]).
    let technology_count = read_u16(data, offset)?;
    for _ in 0..technology_count.saturating_sub(1) {
        read_bool(data, offset)?;
        read_bool(data, offset)?;
        so_u32(data, offset)?; // technology level
        let has_trigger = read_bool(data, offset)?;
        if has_trigger {
            let kind = read_u8(data, offset)?;
            read_bool(data, offset)?;
            if kind == 0 {
                skip(data, offset, 4)?;
            } else if kind == 2 {
                skip(data, offset, 8)?;
            }
        }
    }

    // ResearchManager: leading bool + 8B, the state vector (SO_u32
    // surface index + 8B per entry), a u8 + 4B, the u32-counted queue
    // (2B per entry), the research-progress entries (10B each) and a
    // 2-byte tail.
    read_bool(data, offset)?;
    skip(data, offset, 8)?;
    let state_cnt = so_u32(data, offset)?;
    for _ in 0..state_cnt {
        so_u32(data, offset)?;
        skip(data, offset, 8)?;
    }
    read_u8(data, offset)?;
    skip(data, offset, 4)?;
    let queue_cnt = read_u32(data, offset)?;
    skip(data, offset, queue_cnt as usize * 2)?;
    let progress_entries = so_u32(data, offset)?;
    skip(data, offset, progress_entries as usize * 10)?;
    skip(data, offset, 2)?;

    // The force's LogisticNetworkManager records carry the real
    // LogisticNetwork objects: capture each network's id and the counts
    // of its LogisticSupply and request entries (bead fm-ucr).
    let logistic_networks = read_logistic_managers(data, offset)?;
    read_construction_managers(data, offset)?;

    // SpacePlatforms.
    let sp_cnt = so_u32(data, offset)?;
    let mut space_platforms = Vec::with_capacity(sp_cnt as usize);
    for _ in 0..sp_cnt {
        space_platforms.push(read_space_platform(data, offset)?);
    }

    // SpacePlatformToBeDeleted: zero in the verified saves.
    let platforms_to_delete = so_u32(data, offset)?;
    if platforms_to_delete != 0 {
        return Err(ForceError::InvalidFormat(format!(
            "SpacePlatformToBeDeleted count {} is non-zero at offset {}",
            platforms_to_delete,
            *offset - 1
        )));
    }

    read_custom_chart_tags(data, offset)?;

    // IDIndexedData: 3 * (SO_u32 count + count * 8B).
    for _ in 0..3 {
        let c = so_u32(data, offset)?;
        skip(data, offset, c as usize * 8)?;
    }

    // Combat/modifier scalar block: 257B + 10B + 16B.
    skip(data, offset, 257 + 10 + 16)?;

    read_charts(data, offset)?;

    // VisibilityData: surface vector, 9B, nine 1-byte vectors, a
    // 1-byte vector and a u32 spawn-position count.
    let vc = so_u32(data, offset)?;
    for _ in 0..vc {
        so_u32(data, offset)?;
    }
    skip(data, offset, 9)?;
    for _ in 0..9 {
        let c = so_u32(data, offset)?;
        skip(data, offset, c as usize)?;
    }
    let c_sl = so_u32(data, offset)?;
    skip(data, offset, c_sl as usize)?;
    read_u32(data, offset)?; // spawn positions count

    // ForceStatistics: per-surface lazy-created flow statistics. The
    // ID-map values are decoded into `flow_statistics` (bead fm-28l),
    // not skipped.
    let fs_cnt = so_u32(data, offset)?;
    let mut flow_statistics = Vec::with_capacity(fs_cnt as usize);
    for _ in 0..fs_cnt {
        let mut surface_stats = SurfaceFlowStatistics::default();
        let has_item_flow = read_bool(data, offset)?;
        if has_item_flow {
            surface_stats.item_flow = Some(read_flow_record(data, offset, true)?);
        }
        let has_fluid_flow = read_bool(data, offset)?;
        if has_fluid_flow {
            surface_stats.fluid_flow = Some(read_flow_record(data, offset, false)?);
        }
        let has_entity_build_flow = read_bool(data, offset)?;
        if has_entity_build_flow {
            surface_stats.entity_build_flow = Some(read_flow_record(data, offset, true)?);
        }
        let has_entity_kill_flow = read_bool(data, offset)?;
        if has_entity_kill_flow {
            surface_stats.entity_kill_flow = Some(read_flow_record(data, offset, true)?);
        }
        flow_statistics.push(surface_stats);
    }

    // Tail scalars (16B + 4B), the 6B-per-entry vector and the
    // ArtilleryFlare targeter list.
    skip(data, offset, 16 + 4)?;
    let m1 = so_u32(data, offset)?;
    skip(data, offset, m1 as usize * 6)?;
    let flare_cnt = so_u32(data, offset)?;
    skip(data, offset, flare_cnt as usize)?;

    // Two LogisticGroup maps, each: SO_u32 count of (SO_str name +
    // LogisticGroup entry).
    for _ in 0..2 {
        let gc = so_u32(data, offset)?;
        for _ in 0..gc {
            so_string(data, offset)?; // group name
            read_logistic_group(data, offset)?;
        }
    }

    // Surface-index vector: SO_u32 count + count * SO_u32.
    let c15675 = so_u32(data, offset)?;
    for _ in 0..c15675 {
        so_u32(data, offset)?;
    }

    // Discovered SpaceLocations: 2B per entry.
    let disc_cnt = so_u32(data, offset)?;
    skip(data, offset, disc_cnt as usize * 2)?;

    // Per-surface targeter lists.
    let surf_t_cnt = so_u32(data, offset)?;
    for _ in 0..surf_t_cnt {
        so_u32(data, offset)?; // surface index
        let tc = so_u32(data, offset)?;
        skip(data, offset, tc as usize)?;
    }

    read_orbital_logistics(data, offset)?;

    Ok(Force {
        name,
        force_index,
        technology_count,
        research_progress_entries: progress_entries,
        space_platforms,
        flow_statistics,
        logistic_networks,
    })
}

/// Parses the ForceManager section starting at `*offset`.
///
/// The section is `u32 LE force_count` followed by that many ForceData
/// records (see [`parse_force_data`]) and a trailing
/// `u32 forces_to_delete` count with that many `u16 LE` force IDs. On
/// success the cursor lands exactly on the first byte of the post-force
/// section (offset 85509826 in `fixtures/factorio-save.zip` and offset
/// 85585830 in `fixtures/_autosave1.zip`) — that byte is NOT the start
/// of the Surface section (bead fm-5ea).
pub fn parse_force_manager(
    data: &[u8],
    offset: &mut usize,
) -> Result<ForceManager, ForceError> {
    let force_count = read_u32(data, offset)?;
    let mut forces = Vec::with_capacity(force_count as usize);
    for _ in 0..force_count {
        forces.push(parse_force_data(data, offset)?);
    }

    let delete_count = read_u32(data, offset)?;
    let mut forces_to_delete = Vec::with_capacity(delete_count as usize);
    for _ in 0..delete_count {
        forces_to_delete.push(read_u16(data, offset)?);
    }

    Ok(ForceManager {
        forces,
        forces_to_delete,
        offset_after: *offset,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Builds a minimal but wire-valid ForceManager buffer carrying a
    /// single empty force record named "a" with wire index 1.
    fn minimal_force_manager_buffer(name_byte: u8) -> Vec<u8> {
        let mut buf: Vec<u8> = Vec::new();
        // u32 force_count = 1
        buf.extend_from_slice(&1u32.to_le_bytes());
        // force[0]: u8 index, SO_str name (1 byte), 3 flag bytes
        buf.push(1u8);
        buf.extend_from_slice(&[1u8, name_byte]);
        buf.extend_from_slice(&[0u8, 0u8, 0u8]);
        // EvolutionFactors: SO_u32 0
        buf.push(0);
        // Recipes: u16 count = 1 -> (1-1)*8 = 0 bytes
        buf.extend_from_slice(&1u16.to_le_bytes());
        // Technologies: u16 count = 1 -> 0 entries
        buf.extend_from_slice(&1u16.to_le_bytes());
        // ResearchManager: bool 0 + 8B + SO_u32 0 + u8 0 + 4B + u32 0
        // + SO_u32 0 + 2B
        buf.extend_from_slice(&[0u8]);
        buf.extend_from_slice(&[0u8; 8]);
        buf.push(0);
        buf.push(0);
        buf.extend_from_slice(&[0u8; 4]);
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(&[0u8; 2]);
        // LogisticManagers: u32 0; ConstructionManagers: u32 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        // SpacePlatforms: SO_u32 0; SpacePlatformToBeDeleted: SO_u32 0
        buf.push(0);
        buf.push(0);
        // CustomChartTags: u32 next_id 0 + SO_u32 surf count 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.push(0);
        // IDIndexedData: 3 * SO_u32 0
        buf.extend_from_slice(&[0u8, 0u8, 0u8]);
        // Combat/modifier scalar block: 257B + 10B + 16B
        buf.extend_from_slice(&[0u8; 257 + 10 + 16]);
        // Charts: u32 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        // VisibilityData: SO_u32 0 + 9B + 9 * SO_u32 0 + SO_u32 0 + u32 0
        buf.push(0);
        buf.extend_from_slice(&[0u8; 9]);
        buf.extend_from_slice(&[0u8; 9]);
        buf.push(0);
        buf.extend_from_slice(&0u32.to_le_bytes());
        // ForceStatistics: SO_u32 0
        buf.push(0);
        // Tail scalars: 16B + 4B + SO_u32 0 + SO_u32 0
        buf.extend_from_slice(&[0u8; 20]);
        buf.push(0);
        buf.push(0);
        // 2x LogisticGroup maps: SO_u32 0 each
        buf.push(0);
        buf.push(0);
        // Surface-index vector: SO_u32 0
        buf.push(0);
        // Discovered SpaceLocations: SO_u32 0
        buf.push(0);
        // Per-surface targeter lists: SO_u32 0
        buf.push(0);
        // OrbitalLogistics: SO_u32 0
        buf.push(0);
        // forces_to_delete: u32 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf
    }

    #[test]
    fn test_force_creation() {
        let force = Force::new("test".to_string(), 7);
        assert_eq!(force.name, "test");
        assert_eq!(force.force_index, 7);
        assert!(force.space_platforms.is_empty());
    }

    #[test]
    fn test_parse_force_manager_empty_input_err() {
        let data: &[u8] = &[];
        let mut offset = 0usize;
        assert!(parse_force_manager(data, &mut offset).is_err());
    }

    #[test]
    fn test_parse_force_manager_truncated_stream_prefix8_err() {
        // The first 8 bytes of a real level stream form a force_count of
        // 0x00010002 followed by almost nothing: the record walk must
        // refuse rather than invent forces.
        let data = [0x02, 0x00, 0x01, 0x00, 0x18, 0x00, 0x01, 0x00];
        let mut offset = 0usize;
        assert!(parse_force_manager(&data, &mut offset).is_err());
    }

    #[test]
    fn test_parse_force_manager_minimal_record() {
        let data = minimal_force_manager_buffer(b'a');
        let mut offset = 0usize;
        let manager = parse_force_manager(&data, &mut offset).expect("minimal record parses");
        assert_eq!(manager.forces.len(), 1);
        assert_eq!(manager.forces[0].name, "a");
        assert_eq!(manager.forces[0].force_index, 1);
        assert_eq!(manager.forces[0].technology_count, 1);
        assert!(manager.forces[0].space_platforms.is_empty());
        assert!(manager.forces_to_delete.is_empty());
        // The cursor must land exactly at the end of the buffer.
        assert_eq!(manager.offset_after, data.len());
        assert_eq!(offset, data.len());
    }

    #[test]
    fn test_parse_force_manager_minimal_record_name_mutation() {
        let original = minimal_force_manager_buffer(b'a');
        let mut offset = 0usize;
        let before = parse_force_manager(&original, &mut offset).expect("original parses");

        // Flipping the name byte must change the parsed name.
        let mut mutated = original.clone();
        mutated[6] = b'b'; // the name payload byte
        let mut offset2 = 0usize;
        let after = parse_force_manager(&mut mutated, &mut offset2).expect("mutated parses");

        assert_eq!(before.forces[0].name, "a");
        assert_eq!(after.forces[0].name, "b");
        assert_ne!(before.forces[0].name, after.forces[0].name);
    }

    #[test]
    fn test_parse_force_manager_minimal_record_truncated_err() {
        let full = minimal_force_manager_buffer(b'a');
        // Truncating the final forces_to_delete word must fail.
        let truncated = &full[..full.len() - 1];
        let mut offset = 0usize;
        assert!(parse_force_manager(truncated, &mut offset).is_err());
    }

    #[test]
    fn test_parse_force_manager_minimal_record_index_mutation() {
        let original = minimal_force_manager_buffer(b'a');
        let mut offset = 0usize;
        let before = parse_force_manager(&original, &mut offset).expect("original parses");

        let mut mutated = original.clone();
        mutated[4] = 9; // the force_index byte
        let mut offset2 = 0usize;
        let after = parse_force_manager(&mut mutated, &mut offset2).expect("mutated parses");

        assert_eq!(before.forces[0].force_index, 1);
        assert_eq!(after.forces[0].force_index, 9);
    }

    #[test]
    fn test_parse_force_manager_factorio_save_full() {
        let stream = match load_full_stream("factorio-save.zip") {
            Some(s) => s,
            None => {
                eprintln!("fixture factorio-save.zip missing; skipping");
                return;
            }
        };

        // The force section of this fixture starts at offset 388480
        // (verified by the level.dat walk in `parse_map_tail_sections`).
        let force_start = 388480usize;
        let mut offset = force_start;
        let manager =
            parse_force_manager(&stream, &mut offset).expect("force manager parses cleanly");

        assert_eq!(manager.forces.len(), 3);
        assert_eq!(manager.forces[0].name, "player");
        assert_eq!(manager.forces[0].force_index, 1);
        assert_eq!(manager.forces[0].space_platforms.len(), 25);
        assert_eq!(manager.forces[1].name, "enemy");
        assert_eq!(manager.forces[1].force_index, 2);
        assert_eq!(manager.forces[1].space_platforms.len(), 0);
        assert_eq!(manager.forces[2].name, "neutral");
        assert_eq!(manager.forces[2].force_index, 3);
        assert_eq!(manager.forces[2].space_platforms.len(), 0);
        assert!(manager.forces_to_delete.is_empty());

        // Verified end offset: the first byte of the post-force section
        // (NOT the Surface section — see bead fm-5ea).
        assert_eq!(manager.offset_after, 85509826);

        // Truncation: the first 8 bytes of the whole stream must fail.
        let mut prefix_offset = 0usize;
        assert!(parse_force_manager(&stream[..8], &mut prefix_offset).is_err());

        // Truncation: 8 bytes of the force section (count + record head)
        // must fail before the record walk can complete.
        let mut section_prefix_offset = 0usize;
        assert!(parse_force_manager(&stream[force_start..force_start + 8], &mut section_prefix_offset).is_err());

        // Mutation: flipping the first byte of the "player" name
        // (offset 388486) must change the parsed name.
        let mut mutated = stream.clone();
        mutated[force_start + 6] = b'q'; // 'p' -> 'q'
        let mut mut_offset = force_start;
        let mut_manager =
            parse_force_manager(&mutated, &mut mut_offset).expect("mutated stream still parses");
        assert_eq!(mut_manager.forces[0].name, "qlayer");
        assert_ne!(manager.forces[0].name, mut_manager.forces[0].name);
    }

    #[test]
    fn test_parse_force_manager_autosave1_full() {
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
        let force_start = content
            .map_tail_sections
            .as_ref()
            .expect("map tail sections decoded")
            .offset_after;
        assert_eq!(force_start, 392034);

        let mut offset = force_start;
        let manager =
            parse_force_manager(&stream, &mut offset).expect("force manager parses cleanly");

        assert_eq!(manager.forces.len(), 3);
        assert_eq!(manager.forces[0].name, "player");
        assert_eq!(manager.forces[0].force_index, 1);
        assert_eq!(manager.forces[0].space_platforms.len(), 25);
        assert_eq!(manager.forces[1].name, "enemy");
        assert_eq!(manager.forces[1].force_index, 2);
        assert_eq!(manager.forces[2].name, "neutral");
        assert_eq!(manager.forces[2].force_index, 3);
        assert!(manager.forces_to_delete.is_empty());

        // Verified end offset: the first byte of the post-force section
        // (NOT the Surface section — see bead fm-5ea).
        assert_eq!(manager.offset_after, 85585830);
    }

    /// Builds just the `LogisticManagers` section bytes: one present
    /// manager carrying a single network (id `net_id`) with
    /// `supply_count` LogisticSupply entries and `request_count`
    /// request entries. Every count/ID field is the wire format the
    /// real parser consumes.
    fn logistic_managers_buffer(
        net_id: u32,
        supply_count: u16,
        request_count: u32,
    ) -> Vec<u8> {
        let mut buf: Vec<u8> = Vec::new();
        // u32 lm_count = 1
        buf.extend_from_slice(&1u32.to_le_bytes());
        // presence byte = 1 (manager present)
        buf.push(1u8);
        // rob_cnt = SO_u32 0
        buf.push(0u8);
        // targeter IntrusiveList = SO_u32 0
        buf.push(0u8);
        // u32 net_cnt = 1
        buf.extend_from_slice(&1u32.to_le_bytes());
        // network id
        buf.extend_from_slice(&net_id.to_le_bytes());
        // network name = SO_str "" (SO_u32 len 0)
        buf.push(0u8);
        // 12 skipped bytes (3 x u32)
        buf.extend_from_slice(&[0u8; 12]);
        // LogisticSupply: u16 count + count * (IDWithQuality + 4 groups)
        buf.extend_from_slice(&supply_count.to_le_bytes());
        for _ in 0..supply_count {
            buf.extend_from_slice(&0u16.to_le_bytes()); // IDWithQuality id 0
            buf.extend_from_slice(&0u32.to_le_bytes()); // group0 u32 entries 0
            buf.extend_from_slice(&0u32.to_le_bytes()); // group1 u32 entries 0
            // group2 = an IntrusiveList_2b (SO_u32) FOLLOWED by a u32-
            // counted array — both are read by read_logistic_supply.
            buf.push(0u8); // group2 IntrusiveList SO_u32 0
            buf.extend_from_slice(&0u32.to_le_bytes()); // group2 u32 entries 0
            buf.extend_from_slice(&0u32.to_le_bytes()); // group3 u32 entries 0
        }
        buf.push(0u8); // trailing IntrusiveList SO_u32 0
        buf.push(0u8); // ent_cnt SO_u32 0
        buf.push(0u8); // nrob_cnt SO_u32 0
        buf.extend_from_slice(&[0u8; 6]); // 6 x IntrusiveList SO_u32 0
        // req_cnt = SO_u32 request_count (single-byte form, < 0xff)
        buf.push(request_count as u8);
        for _ in 0..request_count {
            buf.extend_from_slice(&0u16.to_le_bytes()); // IDWithQuality id 0
        }
        for _ in 0..request_count {
            for _ in 0..3 {
                buf.push(0u8); // IntrusiveList SO_u32 0
            }
        }
        buf
    }

    #[test]
    fn test_read_logistic_managers_decodes_networks() {
        let buf = logistic_managers_buffer(42, 2, 2);
        let mut off = 0usize;
        let nets =
            read_logistic_managers(&buf, &mut off).expect("logistic section parses");
        assert_eq!(nets.len(), 1);
        assert_eq!(nets[0].id, 42);
        assert_eq!(nets[0].supply_count, 2);
        assert_eq!(nets[0].request_count, 2);
        // The cursor must land exactly at the end of the section.
        assert_eq!(off, buf.len());
    }

    #[test]
    fn test_read_logistic_managers_empty_section() {
        // A zero-manager section yields no networks and consumes 4 bytes.
        let buf: Vec<u8> = 0u32.to_le_bytes().to_vec();
        let mut off = 0usize;
        let nets = read_logistic_managers(&buf, &mut off).expect("empty section parses");
        assert!(nets.is_empty());
        assert_eq!(off, buf.len());
    }

    // Anti-cheat: truncation. The first 8 bytes of a logistic section
    // (a partial lm_count + one presence byte) must be refused.
    #[test]
    fn test_read_logistic_managers_truncated_prefix8_err() {
        let buf = logistic_managers_buffer(42, 2, 2);
        let mut off = 0usize;
        assert!(read_logistic_managers(&buf[..8], &mut off).is_err());
    }

    // Anti-cheat: truncation. Cutting a final request-list byte off a
    // valid section must fail rather than invent a network.
    #[test]
    fn test_read_logistic_managers_truncated_tail_err() {
        let buf = logistic_managers_buffer(42, 2, 2);
        let truncated = &buf[..buf.len() - 1];
        let mut off = 0usize;
        assert!(read_logistic_managers(truncated, &mut off).is_err());
    }

    // Anti-cheat: mutation. Flipping the low byte of the network id
    // (section offset 11) must change the parsed id.
    #[test]
    fn test_read_logistic_managers_id_mutation() {
        let base = logistic_managers_buffer(42, 2, 2);
        let before = read_logistic_managers(&base, &mut 0usize).unwrap();

        let mut mutated = base.clone();
        mutated[11] = 0x2b; // net_id 0x2a (42) -> 0x2b (43)
        let after = read_logistic_managers(&mutated, &mut 0usize).unwrap();

        assert_eq!(before[0].id, 42);
        assert_eq!(after[0].id, 43);
        assert_ne!(before[0].id, after[0].id);
    }

    // Anti-cheat: mutation. Bumping the LogisticSupply count past the
    // number of encoded entries must desync the walk and be refused.
    #[test]
    fn test_read_logistic_managers_supply_count_mutation_err() {
        let base = logistic_managers_buffer(42, 2, 2);
        let mut mutated = base.clone();
        // supply_count u16 sits right after net_id(4)+name(1)+skip(12)
        // following lm_count(4)+has(1)+rob(1)+targeters(1)+net_cnt(4):
        // offset 4+1+1+1+4 = 11 + 4 + 1 + 12 = 28.
        mutated[28] = 0x63; // supply_count 2 -> 99
        let mut off = 0usize;
        assert!(read_logistic_managers(&mutated, &mut off).is_err());
    }

    #[test]
    fn test_logistic_networks_decoded_from_force_fixture() {
        let stream = match load_full_stream("factorio-save.zip") {
            Some(s) => s,
            None => {
                eprintln!("fixture factorio-save.zip missing; skipping");
                return;
            }
        };

        let force_start = 388480usize;
        let mut offset = force_start;
        let manager =
            parse_force_manager(&stream, &mut offset).expect("force manager parses cleanly");

        // The player force's LogisticNetworkManager records carry the
        // real networks (bead fm-ucr): managers 0,5,8,11,16 are present
        // with 6,5,2,2,1 networks respectively => 16 total. The first
        // manager's networks keep their global object ids.
        let player = &manager.forces[0];
        assert_eq!(player.name, "player");
        assert_eq!(player.logistic_networks.len(), 16);
        let first_ids: Vec<u32> = player
            .logistic_networks
            .iter()
            .take(6)
            .map(|n| n.id)
            .collect();
        assert_eq!(first_ids, vec![8837, 12746, 12747, 12872, 13300, 4]);
        // The big "main" network (id 4) carries a large supply + request
        // set on this fixture.
        let main = player
            .logistic_networks
            .iter()
            .find(|n| n.id == 4)
            .expect("network id 4 present");
        assert_eq!(main.supply_count, 869);
        assert_eq!(main.request_count, 143);
    }
}
