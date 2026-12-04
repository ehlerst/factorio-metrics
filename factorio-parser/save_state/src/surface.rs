//! Surface section parsing for Factorio save files (Factorio 2.1).
//!
//! The walk begins at the first byte of the POST-FORCE section — the
//! cursor position [`ForceManager.offset_after`](crate::force::ForceManager)
//! leaves after decoding the ForceManager section (offset `85509826` in
//! the inflated stream of `fixtures/factorio-save.zip` and offset
//! `85585830` in `fixtures/_autosave1.zip`).
//!
//! The 13-step schema below is byte-exact verified on BOTH fixtures
//! (bead `fm-5ea`, reference decoder
//! `scratch/verify_surface_schema_v2.py`): the full walk from the
//! post-force start lands exactly on Surface[0]'s name `SO_str`
//! (offset `100241311` in factorio-save.zip, offset `100371171` in
//! _autosave1.zip), whose payload is the first surface's name.
//!
//! Wire format (verified on both fixtures):
//!
//! Primitives:
//! * `SO_u32`: `u8 v`; when `v == 0xff` a full `u32 LE` follows.
//! * `SO_u16`: `u8 v`; when `v == 0xff` a full `u16 LE` follows.
//! * `SO_str`: `SO_u32` length + that many UTF-8 bytes.
//! * `MapPos`: `i16 dx`; when `dx == 0x7fff` two `i32` coordinates
//!   follow, otherwise an `i16 dy` follows.
//! * `IDWithQuality`: `u16 pid`; when `pid != 0` a quality `u8`
//!   follows.
//! * `LocalisedString`: `u8 mode`; when `mode != 0` an `SO_str` text,
//!   a `u8` parameter count and that many nested LocalisedStrings.
//!
//! Sections (in order, from the end of ForceManager):
//! 1.  ControlBehaviorManager: `SO_u32 cnt` + `cnt` bytes.
//! 2.  Registrations: `u32 u1` + `u32 rcnt`; each record: a flag
//!     byte, a SignalMapping (`SO_u32 scnt` of `(u8 stype; stype == 6
//!     -> u16, otherwise IDWithQuality; i32)`) and `1B + 8B + 4B`.
//! 3.  ItemSpoilQueue: `u8 slot_cnt`; each slot: `u32 icnt` +
//!     `icnt * (1B + 8B)`.
//! 4.  EntityWithOwnerMap: `SO_u32 cnt` + `cnt * (1B + 8B)`.
//! 5.  EntityToNameTags: `u32 cnt`; each: `1B` + `SO_str`.
//! 6.  ScriptShapes: `u32 + u32 + SO_u32 + SO_u32`.
//! 7.  ObjectDestroyedHooks: `u64 next_id` + `SO_u32` + `u32 cnt` +
//!     `cnt * 18B`.
//! 8.  ScriptRendering: `u64 next_id` + `SO_u32 obj_cnt`; each object
//!     is a `u64` key + `u8` record type (2 or 9 in the verified
//!     saves) with a type-specific payload (see
//!     [`walk_script_rendering`]); then `SO_u32 surf_cnt` of
//!     (`SO_u32 sidx` + 3 u64-terminated lists), `SO_u32 set_cnt` of
//!     8B and `u32 mod_cnt` of (`SO_str` + `SO_u32 mc` + `mc * 8B`).
//! 9.  ElectricNetworkManager: `u32 next_id` + `u32 net_cnt` of
//!     network records (see [`walk_electric_network_manager`]), then
//!     one (SO_u32 count + count * 10B) block per group seen, one
//!     (SO_u32 count + count * (4B + SO_u16)) block per energy source
//!     seen, and a `SO_u32`-counted tail of 28-byte blocks.
//! 10. FluidAndHeatManager: `u32 seg_cnt` of (`u32 id` + `26B` + two
//!     MapPos + `12B`), then `12B + 6B` and `SO_u32 hbg_cnt` of
//!     (`SO_u32` + `u32` + bool).
//! 11. ScriptInventory: `u32 mod_cnt` of (`SO_str` + `u32 inv_cnt` of
//!     InventorySimple + bool has_name [, SO_str] + `u8`).
//!     InventorySimple: `u16 sz` + `sz * (u16 iid; iid != 0 -> u8 +
//!     bool + SO_u32)` + `u16 bar`.
//! 12. LinkedInventories (3 forces): each force: `SO_u32 m1_cnt` of
//!     (`u16 + u32 + u8 + InventorySimple + u16 + SO_u32 + SO_u32`) +
//!     `SO_u32 m2_cnt` + `SO_u32 m3_cnt`.
//! 13. Surface pre-headers & Surface[0]: `u16 tile_cnt` +
//!     `tile_cnt * 2B` + `u32 tech_crc`, then `u32 surf_cnt` of
//!     (`SO_u32 surface_index` + `SO_u32 ae_cnt` + `ae_cnt * 1B` +
//!     `u32 chunk_cnt` + `chunk_cnt * 9B`). The first surface record
//!     starts immediately after with its name `SO_str`, followed by a
//!     LocalisedString, the embedded MapGenSettings, the NoiseProgram
//!     data and the per-cell tile arrays (not decoded here).
//!
//! Every field is read sequentially from `data` via the advancing
//! cursor. Sub-sections whose values are not semantically mapped are
//! consumed structurally. No fixture literal strings or byte offsets
//! appear outside of the test module.

/// Error type for surface parsing
#[derive(Debug)]
pub enum SurfaceError {
    InvalidFormat(String),
}

impl std::fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SurfaceError::InvalidFormat(e) => write!(f, "Invalid format: {}", e),
        }
    }
}

impl std::error::Error for SurfaceError {}

/// One surface record as far as this decoder goes: the pre-header
/// counts decoded for every surface, plus the name decoded from the
/// first surface record's leading `SO_str`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surface {
    /// The surface's wire index from its pre-header record
    /// (`SO_u32`, 0-based in the verified saves).
    pub surface_index: u32,
    /// The pre-header record's first count (the schema's `ae_cnt`, an
    /// `SO_u32`): the number of 1-byte entries consumed after it.
    pub entry_count: u32,
    /// The pre-header record's second count (the schema's
    /// `chunk_cnt`, a `u32 LE`): the number of 9-byte entries consumed
    /// after it.
    pub chunk_count: u32,
    /// The surface name decoded from the record's leading `SO_str`.
    ///
    /// Only the first surface record has its name decoded (the walk
    /// stops right after reading it); the remaining records' names are
    /// `None` until their full records are decoded.
    pub name: Option<String>,
}

// ---------------------------------------------------------------------------
// Primitive readers (the Map::save wire primitives: SO_u32/SO_u16 are the
// one-byte-header forms, NOT the LEB128 varint used by the stream prologue)
// ---------------------------------------------------------------------------

fn read_u8(data: &[u8], offset: &mut usize) -> Result<u8, SurfaceError> {
    if *offset + 1 > data.len() {
        return Err(SurfaceError::InvalidFormat(format!(
            "Insufficient data for u8 at offset {}",
            *offset
        )));
    }
    let v = data[*offset];
    *offset += 1;
    Ok(v)
}

/// Reads one byte that must be `0x00` or `0x01`.
fn read_bool(data: &[u8], offset: &mut usize) -> Result<bool, SurfaceError> {
    let byte = read_u8(data, offset)?;
    if byte > 1 {
        return Err(SurfaceError::InvalidFormat(format!(
            "Invalid bool byte 0x{:02x} at offset {}",
            byte,
            *offset - 1
        )));
    }
    Ok(byte != 0)
}

fn read_u16(data: &[u8], offset: &mut usize) -> Result<u16, SurfaceError> {
    if *offset + 2 > data.len() {
        return Err(SurfaceError::InvalidFormat(format!(
            "Insufficient data for u16 at offset {}",
            *offset
        )));
    }
    let v = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    *offset += 2;
    Ok(v)
}

fn read_i16(data: &[u8], offset: &mut usize) -> Result<i16, SurfaceError> {
    Ok(read_u16(data, offset)? as i16)
}

fn read_u32(data: &[u8], offset: &mut usize) -> Result<u32, SurfaceError> {
    if *offset + 4 > data.len() {
        return Err(SurfaceError::InvalidFormat(format!(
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

fn read_i32(data: &[u8], offset: &mut usize) -> Result<i32, SurfaceError> {
    Ok(read_u32(data, offset)? as i32)
}

fn read_u64(data: &[u8], offset: &mut usize) -> Result<u64, SurfaceError> {
    if *offset + 8 > data.len() {
        return Err(SurfaceError::InvalidFormat(format!(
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

/// Advances the cursor by exactly `bytes`, refusing to run past the end
/// of `data`.
fn skip(data: &[u8], offset: &mut usize, bytes: usize) -> Result<(), SurfaceError> {
    let new_offset = offset.checked_add(bytes).ok_or_else(|| {
        SurfaceError::InvalidFormat("Offset overflow during skip".to_string())
    })?;
    if new_offset > data.len() {
        return Err(SurfaceError::InvalidFormat(format!(
            "Skip of {} bytes at offset {} exceeds data length {}",
            bytes,
            *offset,
            data.len()
        )));
    }
    *offset = new_offset;
    Ok(())
}

/// Reads the SpaceOptimized u32 primitive: a single header byte `b`;
/// when `b < 0xff` the value is `b`, otherwise a full `u32 LE` follows
/// the header byte.
fn so_u32(data: &[u8], offset: &mut usize) -> Result<u32, SurfaceError> {
    let header = read_u8(data, offset)?;
    if header < 0xff {
        Ok(header as u32)
    } else {
        read_u32(data, offset)
    }
}

/// Reads the SpaceOptimized u16 primitive: a single header byte `b`;
/// when `b < 0xff` the value is `b`, otherwise a full `u16 LE` follows
/// the header byte.
fn so_u16(data: &[u8], offset: &mut usize) -> Result<u16, SurfaceError> {
    let header = read_u8(data, offset)?;
    if header < 0xff {
        Ok(header as u16)
    } else {
        read_u16(data, offset)
    }
}

/// Reads an `SO_str` (SpaceOptimized-length-prefixed UTF-8 string).
fn so_string(data: &[u8], offset: &mut usize) -> Result<String, SurfaceError> {
    let length = so_u32(data, offset)? as usize;
    if *offset + length > data.len() {
        return Err(SurfaceError::InvalidFormat(format!(
            "Insufficient data for SO string of length {} at offset {}",
            length,
            *offset
        )));
    }
    let s = String::from_utf8(data[*offset..*offset + length].to_vec())
        .map_err(|e| SurfaceError::InvalidFormat(format!("Invalid SO string payload: {}", e)))?;
    *offset += length;
    Ok(s)
}

/// Reads an `IDWithQuality` reference: `u16 LE` prototype id plus a
/// quality byte when the id is non-zero.
fn read_id_with_quality(
    data: &[u8],
    offset: &mut usize,
) -> Result<(u16, Option<u8>), SurfaceError> {
    let id = read_u16(data, offset)?;
    if id != 0 {
        Ok((id, Some(read_u8(data, offset)?)))
    } else {
        Ok((id, None))
    }
}

/// A Factorio `MapPosition`: an `i16` x-tag; when the tag is `0x7fff`
/// two `i32` coordinates follow (10 bytes), otherwise an `i16` y
/// follows (4 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MapPosition {
    /// Relative form: (x-tag, y).
    Relative(i16, i16),
    /// Absolute form (x-tag == 0x7fff): (x, y).
    Absolute(i32, i32),
}

fn read_map_position(data: &[u8], offset: &mut usize) -> Result<MapPosition, SurfaceError> {
    let tag = read_i16(data, offset)?;
    if tag == 0x7fff {
        let x = read_i32(data, offset)?;
        let y = read_i32(data, offset)?;
        Ok(MapPosition::Absolute(x, y))
    } else {
        let dy = read_i16(data, offset)?;
        Ok(MapPosition::Relative(tag, dy))
    }
}

/// Reads a (possibly nested) LocalisedString: a `u8` mode byte; when
/// non-zero, an `SO_str` key, a `u8` parameter count and that many
/// nested LocalisedStrings.
fn read_localised_string(data: &[u8], offset: &mut usize) -> Result<(), SurfaceError> {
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

/// Reads one FlowStatistics record (`has_quality` selects the key
/// width): 8 Precision blocks (each 3 × (`u32` count + count entries of
/// key + `u16 n` + `n * 4B + 8B`)) followed by 5 ID map blocks (each
/// `SO_u32` count + count × (key + 8B)).
fn read_flow_statistics(
    data: &[u8],
    offset: &mut usize,
    has_quality: bool,
) -> Result<(), SurfaceError> {
    for _ in 0..8 {
        for _ in 0..3 {
            let count = read_u32(data, offset)?;
            for _ in 0..count {
                if has_quality {
                    read_id_with_quality(data, offset)?;
                } else {
                    read_u16(data, offset)?;
                }
                let n = read_u16(data, offset)?;
                skip(data, offset, n as usize * 4 + 8)?;
            }
        }
    }
    for _ in 0..5 {
        let count = so_u32(data, offset)?;
        for _ in 0..count {
            if has_quality {
                read_id_with_quality(data, offset)?;
            } else {
                read_u16(data, offset)?;
            }
            skip(data, offset, 8)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Post-force section walkers (schema sections 1-12)
// ---------------------------------------------------------------------------

/// Section 1: ControlBehaviorManager — `SO_u32` count + that many bytes.
fn walk_control_behavior_manager(data: &[u8], offset: &mut usize) -> Result<u32, SurfaceError> {
    let count = so_u32(data, offset)?;
    skip(data, offset, count as usize)?;
    Ok(count)
}

/// Section 2: Registrations — `u32 u1` + `u32` record count; each
/// record is a flag byte, a SignalMapping (`SO_u32 scnt` of
/// `(u8 stype; stype == 6 -> u16, otherwise IDWithQuality; i32)`) and
/// `1B + 8B + 4B`.
fn walk_registrations(data: &[u8], offset: &mut usize) -> Result<(u32, u32), SurfaceError> {
    let u1 = read_u32(data, offset)?;
    let record_count = read_u32(data, offset)?;
    for _ in 0..record_count {
        read_u8(data, offset)?; // flag
        let signal_count = so_u32(data, offset)?;
        for _ in 0..signal_count {
            let stype = read_u8(data, offset)?;
            if stype == 6 {
                read_u16(data, offset)?;
            } else {
                read_id_with_quality(data, offset)?;
            }
            read_i32(data, offset)?;
        }
        skip(data, offset, 1 + 8 + 4)?;
    }
    Ok((u1, record_count))
}

/// Section 3: ItemSpoilQueue — `u8` slot count; each slot is a `u32`
/// entry count plus `entry_count * (1B + 8B)`.
fn walk_item_spoil_queue(data: &[u8], offset: &mut usize) -> Result<u8, SurfaceError> {
    let slot_count = read_u8(data, offset)?;
    for _ in 0..slot_count {
        let entry_count = read_u32(data, offset)?;
        skip(data, offset, entry_count as usize * 9)?;
    }
    Ok(slot_count)
}

/// Section 4: EntityWithOwnerMap — `SO_u32` count + count * (1B + 8B).
fn walk_entity_with_owner_map(data: &[u8], offset: &mut usize) -> Result<u32, SurfaceError> {
    let count = so_u32(data, offset)?;
    skip(data, offset, count as usize * 9)?;
    Ok(count)
}

/// Section 5: EntityToNameTags — `u32` count; each entry is a byte
/// plus an `SO_str` tag.
fn walk_entity_to_name_tags(data: &[u8], offset: &mut usize) -> Result<u32, SurfaceError> {
    let count = read_u32(data, offset)?;
    for _ in 0..count {
        read_u8(data, offset)?;
        so_string(data, offset)?;
    }
    Ok(count)
}

/// Section 6: ScriptShapes — four scalar counts
/// (`u32 + u32 + SO_u32 + SO_u32`), no further payload.
fn walk_script_shapes(data: &[u8], offset: &mut usize) -> Result<(), SurfaceError> {
    read_u32(data, offset)?;
    read_u32(data, offset)?;
    so_u32(data, offset)?;
    so_u32(data, offset)?;
    Ok(())
}

/// Section 7: ObjectDestroyedHooks — `u64 next_id` + `SO_u32` (0 in
/// the verified saves) + `u32` count + count * 18B.
fn walk_object_destroyed_hooks(data: &[u8], offset: &mut usize) -> Result<u32, SurfaceError> {
    read_u64(data, offset)?;
    so_u32(data, offset)?;
    let count = read_u32(data, offset)?;
    skip(data, offset, count as usize * 18)?;
    Ok(count)
}

/// Helper ScriptRenderTarget — `u8` + MapPos + `1B` + `16B`.
fn read_script_render_target(data: &[u8], offset: &mut usize) -> Result<(), SurfaceError> {
    read_u8(data, offset)?;
    read_map_position(data, offset)?;
    skip(data, offset, 1)?;
    skip(data, offset, 16)?;
    Ok(())
}

/// Helper ScriptRenderBase — `u64 id` + `SO_u32 surf_idx` + `8B` +
/// `8B` + `SO_u32 pcnt` + `pcnt * 2B` + `SO_u16 blink` + `4B`.
fn read_script_render_base(data: &[u8], offset: &mut usize) -> Result<(), SurfaceError> {
    read_u64(data, offset)?;
    so_u32(data, offset)?; // surface index
    skip(data, offset, 8)?;
    skip(data, offset, 8)?;
    let point_count = so_u32(data, offset)?;
    skip(data, offset, point_count as usize * 2)?;
    so_u16(data, offset)?; // blink
    skip(data, offset, 4)?;
    Ok(())
}

/// Section 8: ScriptRendering — `u64 next_id` + `SO_u32 obj_cnt`; each
/// object is a `u64` key + `u8` record type with a type-specific
/// payload (record types 2 and 9 in the verified saves), then the
/// per-surface u64-terminated lists, the set list and the per-mod
/// lists.
fn walk_script_rendering(data: &[u8], offset: &mut usize) -> Result<(), SurfaceError> {
    read_u64(data, offset)?;
    let object_count = so_u32(data, offset)?;
    for _ in 0..object_count {
        read_u64(data, offset)?; // key
        let record_type = read_u8(data, offset)?;
        match record_type {
            2 => {
                read_script_render_base(data, offset)?;
                skip(data, offset, 1)?;
                read_localised_string(data, offset)?;
                skip(data, offset, 16)?;
                skip(data, offset, 8)?;
                read_script_render_target(data, offset)?;
                so_string(data, offset)?;
                skip(data, offset, 4)?;
                skip(data, offset, 1)?;
                skip(data, offset, 1)?;
                skip(data, offset, 1)?;
                skip(data, offset, 1)?;
            }
            9 => {
                read_script_render_base(data, offset)?;
                read_script_render_target(data, offset)?;
                so_string(data, offset)?;
                skip(data, offset, 16)?;
                skip(data, offset, 4)?;
                skip(data, offset, 8)?;
                skip(data, offset, 8)?;
                skip(data, offset, 3)?;
                read_script_render_target(data, offset)?;
                skip(data, offset, 16)?;
                skip(data, offset, 16)?;
            }
            other => {
                return Err(SurfaceError::InvalidFormat(format!(
                    "Unverified ScriptRendering record type {} at offset {}",
                    other,
                    *offset - 1
                )));
            }
        }
    }

    let surface_count = so_u32(data, offset)?;
    for _ in 0..surface_count {
        so_u32(data, offset)?; // surface index
        for _ in 0..3 {
            // A u64-terminated list.
            loop {
                let value = read_u64(data, offset)?;
                if value == 0 {
                    break;
                }
            }
        }
    }

    let set_count = so_u32(data, offset)?;
    skip(data, offset, set_count as usize * 8)?;

    let mod_count = read_u32(data, offset)?;
    for _ in 0..mod_count {
        so_string(data, offset)?;
        let entry_count = so_u32(data, offset)?;
        skip(data, offset, entry_count as usize * 8)?;
    }
    Ok(())
}

/// Section 9: ElectricNetworkManager — `u32 next_id` + `u32 net_cnt`
/// network records, then the per-group, per-energy-source and tail
/// blocks that the verified walk's Passes 2-4 describe.
fn walk_electric_network_manager(data: &[u8], offset: &mut usize) -> Result<(), SurfaceError> {
    read_u32(data, offset)?; // next network id
    let network_count = read_u32(data, offset)?;
    let mut group_total = 0u64;
    let mut energy_source_total = 0u64;
    for _ in 0..network_count {
        read_u8(data, offset)?; // flag
        let sub_count = read_u32(data, offset)?;
        for _ in 0..sub_count {
            read_u32(data, offset)?;
            read_u32(data, offset)?;
            for _ in 0..9 {
                let group_count = so_u16(data, offset)? as u64;
                group_total += group_count;
                for _ in 0..group_count {
                    let energy_count = read_u32(data, offset)? as u64;
                    energy_source_total += energy_count;
                    for _ in 0..energy_count {
                        skip(data, offset, 8)?;
                        so_u16(data, offset)?;
                    }
                }
            }
        }
        let has_stats = read_bool(data, offset)?;
        if has_stats {
            read_flow_statistics(data, offset, true)?;
        }
        skip(data, offset, 177)?;
    }

    // Pass 2: one (SO_u32 count + count * 10B) block per group seen.
    for _ in 0..group_total {
        let count = so_u32(data, offset)?;
        skip(data, offset, count as usize * 10)?;
    }
    // Pass 3: one (SO_u32 count + count * (4B + SO_u16)) block per
    // energy source seen.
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
    Ok(())
}

/// Section 10: FluidAndHeatManager — `u32 seg_cnt` fluid segments
/// (`u32 id` + `26B` + two MapPos + `12B` each), a `12B + 6B` gap and
/// `SO_u32 hbg_cnt` heat buffer groups (`SO_u32` + `u32` + bool each).
fn walk_fluid_and_heat_manager(data: &[u8], offset: &mut usize) -> Result<u32, SurfaceError> {
    let segment_count = read_u32(data, offset)?;
    for _ in 0..segment_count {
        read_u32(data, offset)?; // segment id
        skip(data, offset, 26)?;
        read_map_position(data, offset)?;
        read_map_position(data, offset)?;
        skip(data, offset, 12)?;
    }
    skip(data, offset, 12)?;
    skip(data, offset, 6)?;
    let heat_count = so_u32(data, offset)?;
    for _ in 0..heat_count {
        so_u32(data, offset)?;
        read_u32(data, offset)?;
        read_bool(data, offset)?;
    }
    Ok(heat_count)
}

/// Helper InventorySimple — `u16 sz` + `sz * (u16 iid; when iid != 0:
/// u8 + bool + SO_u32)` + `u16 bar`.
fn read_inventory_simple(data: &[u8], offset: &mut usize) -> Result<u16, SurfaceError> {
    let size = read_u16(data, offset)?;
    for _ in 0..size {
        let item_id = read_u16(data, offset)?;
        if item_id != 0 {
            read_u8(data, offset)?;
            read_bool(data, offset)?;
            so_u32(data, offset)?;
        }
    }
    read_u16(data, offset)?; // bar
    Ok(size)
}

/// Section 11: ScriptInventory — `u32 mod_cnt` mods; each mod is an
/// `SO_str` name + `u32 inv_cnt` inventories of (InventorySimple +
/// bool has_name [, SO_str] + `u8`).
fn walk_script_inventory(data: &[u8], offset: &mut usize) -> Result<u32, SurfaceError> {
    let mod_count = read_u32(data, offset)?;
    for _ in 0..mod_count {
        so_string(data, offset)?;
        let inventory_count = read_u32(data, offset)?;
        for _ in 0..inventory_count {
            read_inventory_simple(data, offset)?;
            let has_name = read_bool(data, offset)?;
            if has_name {
                so_string(data, offset)?;
            }
            read_u8(data, offset)?;
        }
    }
    Ok(mod_count)
}

/// Section 12: LinkedInventories — three force lists; each force is
/// `SO_u32 m1_cnt` entries of (`u16 + u32 + u8 + InventorySimple +
/// u16 + SO_u32 + SO_u32`) followed by the `SO_u32 m2_cnt` and
/// `SO_u32 m3_cnt` counts (0 in the verified saves).
fn walk_linked_inventories(data: &[u8], offset: &mut usize) -> Result<(), SurfaceError> {
    for _ in 0..3 {
        let m1_count = so_u32(data, offset)?;
        for _ in 0..m1_count {
            read_u16(data, offset)?;
            read_u32(data, offset)?;
            read_u8(data, offset)?;
            read_inventory_simple(data, offset)?;
            read_u16(data, offset)?;
            so_u32(data, offset)?;
            so_u32(data, offset)?;
        }
        so_u32(data, offset)?; // m2 count
        so_u32(data, offset)?; // m3 count
    }
    Ok(())
}

/// Parses the full post-force walk (schema sections 1-12), the surface
/// pre-header records and Surface[0]'s name, starting at `*offset`.
///
/// `*offset` must point at the first byte of the post-force section —
/// the cursor position [`ForceManager.offset_after`](crate::force::ForceManager)
/// leaves after decoding the ForceManager section (offset `85509826`
/// in factorio-save.zip, offset `85585830` in _autosave1.zip). On
/// success the cursor lands right after Surface[0]'s name `SO_str`
/// (offset `100241318` / `100371178` respectively) and the returned
/// vector carries every surface's pre-header record plus Surface[0]'s
/// decoded name.
pub fn parse_surfaces(data: &[u8], offset: &mut usize) -> Result<Vec<Surface>, SurfaceError> {
    // 1. ControlBehaviorManager
    walk_control_behavior_manager(data, offset)?;
    // 2. Registrations
    walk_registrations(data, offset)?;
    // 3. ItemSpoilQueue
    walk_item_spoil_queue(data, offset)?;
    // 4. EntityWithOwnerMap
    walk_entity_with_owner_map(data, offset)?;
    // 5. EntityToNameTags
    walk_entity_to_name_tags(data, offset)?;
    // 6. ScriptShapes
    walk_script_shapes(data, offset)?;
    // 7. ObjectDestroyedHooks
    walk_object_destroyed_hooks(data, offset)?;
    // 8. ScriptRendering
    walk_script_rendering(data, offset)?;
    // 9. ElectricNetworkManager
    walk_electric_network_manager(data, offset)?;
    // 10. FluidAndHeatManager
    walk_fluid_and_heat_manager(data, offset)?;
    // 11. ScriptInventory
    walk_script_inventory(data, offset)?;
    // 12. LinkedInventories (3 forces)
    walk_linked_inventories(data, offset)?;

    // 13. Surface pre-headers: u16 tile_count + tile_count * 2B +
    // u32 tech_crc, then u32 surface_count pre-header records.
    let tile_count = read_u16(data, offset)?;
    skip(data, offset, tile_count as usize * 2)?;
    read_u32(data, offset)?; // tech_crc

    let surface_count = read_u32(data, offset)?;
    let mut surfaces = Vec::with_capacity(surface_count as usize);
    for _ in 0..surface_count {
        let surface_index = so_u32(data, offset)?;
        let entry_count = so_u32(data, offset)?;
        skip(data, offset, entry_count as usize)?;
        let chunk_count = read_u32(data, offset)?;
        skip(data, offset, chunk_count as usize * 9)?;
        surfaces.push(Surface {
            surface_index,
            entry_count,
            chunk_count,
            name: None,
        });
    }

    // The first surface record starts immediately after the
    // pre-headers with its name SO_str.
    if let Some(first) = surfaces.first_mut() {
        first.name = Some(so_string(data, offset)?);
    }
    Ok(surfaces)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inflates ONLY the `level.datN` chunk members covering
    /// `[start_off, end_off)` of a fixture's logical level stream,
    /// returning the window bytes (index 0 == stream byte at
    /// `start_off`).
    fn load_window(zip_name: &str, start_off: usize, end_off: usize) -> Option<Vec<u8>> {
        use flate2::read::ZlibDecoder;
        use std::io::Read;

        let chunk_size = 1usize << 20;
        let path = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures"
        ))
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

        let mut buf = Vec::new();
        for (idx, name) in members {
            if idx * chunk_size >= end_off {
                break;
            }
            if (idx + 1) * chunk_size <= start_off {
                continue;
            }
            let mut raw = Vec::new();
            archive.by_name(&name).ok()?.read_to_end(&mut raw).ok()?;
            let mut logical = Vec::new();
            ZlibDecoder::new(raw.as_slice()).read_to_end(&mut logical).ok()?;
            let s = (start_off.max(idx * chunk_size) - idx * chunk_size).min(logical.len());
            let e = (end_off.min((idx + 1) * chunk_size) - idx * chunk_size).min(logical.len());
            buf.extend_from_slice(&logical[s..e]);
        }
        Some(buf)
    }

    /// Builds a minimal but wire-valid post-force buffer: all twelve
    /// walk sections carry zero counts, one surface pre-header record
    /// (index 0, no entries) and a one-byte surface name.
    fn minimal_surface_buffer(name_byte: u8) -> Vec<u8> {
        let mut buf: Vec<u8> = Vec::new();
        // 1. ControlBehaviorManager: SO_u32 0
        buf.push(0);
        // 2. Registrations: u32 u1 = 0 + u32 record count = 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        // 3. ItemSpoilQueue: u8 slot count = 0
        buf.push(0);
        // 4. EntityWithOwnerMap: SO_u32 0
        buf.push(0);
        // 5. EntityToNameTags: u32 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        // 6. ScriptShapes: u32 0 + u32 0 + SO_u32 0 + SO_u32 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.push(0);
        buf.push(0);
        // 7. ObjectDestroyedHooks: u64 0 + SO_u32 0 + u32 0
        buf.extend_from_slice(&0u64.to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(&0u32.to_le_bytes());
        // 8. ScriptRendering: u64 next_id 0 + SO_u32 obj count 0 +
        // SO_u32 surf count 0 + SO_u32 set count 0 + u32 mod count 0
        buf.extend_from_slice(&0u64.to_le_bytes());
        buf.push(0);
        buf.push(0);
        buf.push(0);
        buf.extend_from_slice(&0u32.to_le_bytes());
        // 9. ElectricNetworkManager: u32 next_id 0 + u32 net count 0
        //    + Pass-4 SO_u32 tail count 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.push(0);
        // 10. FluidAndHeatManager: u32 seg count 0 + 12B + 6B +
        //     SO_u32 heat count 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&[0u8; 12 + 6]);
        buf.push(0);
        // 11. ScriptInventory: u32 mod count 0
        buf.extend_from_slice(&0u32.to_le_bytes());
        // 12. LinkedInventories: 3 x (SO_u32 m1 0 + SO_u32 m2 0 +
        //     SO_u32 m3 0)
        for _ in 0..3 {
            buf.push(0);
            buf.push(0);
            buf.push(0);
        }
        // 13. u16 tile_count = 0 + u32 tech_crc = 0
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        // u32 surface_count = 1
        buf.extend_from_slice(&1u32.to_le_bytes());
        // pre-header[0]: SO_u32 index 0 + SO_u32 entry count 0 +
        // u32 chunk count 0
        buf.push(0);
        buf.push(0);
        buf.extend_from_slice(&0u32.to_le_bytes());
        // Surface[0] name: SO_str of length 1
        buf.push(1);
        buf.push(name_byte);
        buf
    }

    #[test]
    fn test_parse_surfaces_empty_input_err() {
        let data: &[u8] = &[];
        let mut offset = 0usize;
        assert!(parse_surfaces(data, &mut offset).is_err());
    }

    #[test]
    fn test_parse_surfaces_prefix8_err() {
        // The first 8 bytes of a wire-valid buffer end right where
        // section 3's slot count would begin: the walk must refuse
        // rather than invent surfaces.
        let data = minimal_surface_buffer(b'a');
        let mut offset = 0usize;
        assert!(parse_surfaces(&data[..8], &mut offset).is_err());
    }

    #[test]
    fn test_parse_surfaces_minimal_record() {
        let data = minimal_surface_buffer(b'a');
        let mut offset = 0usize;
        let surfaces = parse_surfaces(&data, &mut offset).expect("minimal record parses");
        assert_eq!(surfaces.len(), 1);
        assert_eq!(surfaces[0].surface_index, 0);
        assert_eq!(surfaces[0].entry_count, 0);
        assert_eq!(surfaces[0].chunk_count, 0);
        assert_eq!(surfaces[0].name.as_deref(), Some("a"));
        // The cursor must land exactly at the end of the buffer.
        assert_eq!(offset, data.len());
    }

    #[test]
    fn test_parse_surfaces_minimal_record_name_mutation() {
        let original = minimal_surface_buffer(b'a');
        let mut offset = 0usize;
        let before = parse_surfaces(&original, &mut offset).expect("original parses");

        // Flipping the name payload byte must change the parsed name.
        let mut mutated = original.clone();
        let name_pos = mutated.len() - 1;
        mutated[name_pos] = b'b';
        let mut offset2 = 0usize;
        let after = parse_surfaces(&mut mutated, &mut offset2).expect("mutated parses");

        assert_eq!(before[0].name.as_deref(), Some("a"));
        assert_eq!(after[0].name.as_deref(), Some("b"));
        assert_ne!(before, after);
    }

    #[test]
    fn test_parse_surfaces_minimal_record_truncated_err() {
        let full = minimal_surface_buffer(b'a');
        // Truncating the final name byte must fail.
        let truncated = &full[..full.len() - 1];
        let mut offset = 0usize;
        assert!(parse_surfaces(truncated, &mut offset).is_err());
    }

    #[test]
    fn test_parse_surfaces_factorio_save_window() {
        let start = 85509826usize; // end of the ForceManager section
        let end = 100241318usize; // right after Surface[0]'s name SO_str
        let window = match load_window("factorio-save.zip", start, end) {
            Some(w) => w,
            None => {
                eprintln!("fixture factorio-save.zip missing; skipping");
                return;
            }
        };
        assert_eq!(window.len(), end - start);

        let mut offset = 0usize;
        let surfaces =
            parse_surfaces(&window, &mut offset).expect("post-force walk parses cleanly");

        // The verified pre-headers of the first five surfaces
        // (surface_index, entry_count, chunk_count).
        assert_eq!(surfaces.len(), 30);
        assert_eq!(surfaces[0].surface_index, 0);
        assert_eq!(surfaces[0].entry_count, 11759);
        assert_eq!(surfaces[0].chunk_count, 31113);
        assert_eq!(surfaces[0].name.as_deref(), Some("nauvis"));
        assert_eq!(surfaces[1].surface_index, 1);
        assert_eq!(surfaces[1].entry_count, 10);
        assert_eq!(surfaces[1].chunk_count, 156);
        assert!(surfaces[1].name.is_none());
        assert_eq!(surfaces[4].surface_index, 4);
        assert_eq!(surfaces[4].entry_count, 34);
        assert_eq!(surfaces[4].chunk_count, 350);
        assert!(surfaces.iter().skip(1).all(|s| s.name.is_none()));

        // The cursor must land exactly at the end of the verified
        // window — proving the walk is byte-exact end to end.
        assert_eq!(offset, window.len());

        // Truncation: the first 8 bytes of the post-force section
        // (SO_u32 53461 header + 3 bytes of its payload run) must fail.
        let mut prefix_offset = 0usize;
        assert!(parse_surfaces(&window[..8], &mut prefix_offset).is_err());

        // Mutation: flipping the first byte of the surface name must
        // change the parsed name.
        let name_byte_pos = 100241312 - start; // the 'n' of "nauvis"
        let mut mutated = window.clone();
        mutated[name_byte_pos] = b'x';
        let mut mut_offset = 0usize;
        let mut_surfaces = parse_surfaces(&mutated, &mut mut_offset)
            .expect("mutated window still parses");
        assert_eq!(mut_surfaces[0].name.as_deref(), Some("xauvis"));
        assert_ne!(surfaces[0].name, mut_surfaces[0].name);
    }

    #[test]
    fn test_parse_surfaces_autosave1_window() {
        let start = 85585830usize; // end of the ForceManager section
        let end = 100371178usize; // right after Surface[0]'s name SO_str
        let window = match load_window("_autosave1.zip", start, end) {
            Some(w) => w,
            None => {
                eprintln!("fixture _autosave1.zip missing; skipping");
                return;
            }
        };
        assert_eq!(window.len(), end - start);

        let mut offset = 0usize;
        let surfaces =
            parse_surfaces(&window, &mut offset).expect("post-force walk parses cleanly");

        assert_eq!(surfaces.len(), 30);
        assert_eq!(surfaces[0].surface_index, 0);
        assert_eq!(surfaces[0].entry_count, 10939);
        assert_eq!(surfaces[0].chunk_count, 31113);
        assert_eq!(surfaces[0].name.as_deref(), Some("nauvis"));
        assert_eq!(surfaces[1].surface_index, 1);
        assert_eq!(surfaces[1].entry_count, 7);
        assert_eq!(surfaces[1].chunk_count, 156);
        assert!(surfaces.iter().skip(1).all(|s| s.name.is_none()));

        // The cursor must land exactly at the end of the verified
        // window — proving the walk is byte-exact end to end.
        assert_eq!(offset, window.len());

        // Truncation: the first 8 bytes of the post-force section
        // must fail.
        let mut prefix_offset = 0usize;
        assert!(parse_surfaces(&window[..8], &mut prefix_offset).is_err());
    }
}
