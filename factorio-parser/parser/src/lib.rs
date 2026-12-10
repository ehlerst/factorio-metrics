//! Main parser for Factorio save files.
//!
//! Phase 1 (beads fm-tzy / fm-mb3): archive members, level-init header,
//! level.dat stream framing, and varint decoding.
//!
//! Phase 2 (this crate): the full pipeline. [`FactorioParser::parse`] reads
//! the **complete** inflated `level.dat` stream (all chunk members, in
//! numeric order) sequentially, decodes the mod table honestly, and hands
//! the real parsed data to the save state — the settings table, prototype
//! tables, `Map::save` tail, the ForceManager section (all ForceData
//! records) and the post-force walk into the Surface pre-headers &
//! Surface[0] name are decoded; the per-surface FlowStatistics
//! (production/consumption ID maps) are decoded from the ForceData
//! records themselves (bead fm-28l); the electric networks (the
//! ElectricNetworkManager section) are decoded from the post-force walk
//! (bead fm-co9) and the logistic networks (each ForceData record's
//! LogisticNetworkManager section) are decoded from the ForceManager
//! section (bead fm-ucr).

use std::io;

pub use factorio_archive::FactorioArchive;
pub use factorio_metadata::{
    AutoplaceControl, Description, FeatureToggle, InfoJson, LevelInit, SaveMetadata,
    TranslationEntry,
};
pub use factorio_save_state::{parse_save_file_header, FactorioSaveState, HeaderError, SaveFileHeader, LevelDatContent, LogisticNetwork, parse_electric_networks};
pub use factorio_stream::{
    decode_space_optimized_varint_sequence, inflate_chunk,
    parse_level_dat_metadata, read_full_level_stream, ChunkedLevelStream,
};

/// Main parser for Factorio save files
pub struct FactorioParser;

impl FactorioParser {
    /// Parses a Factorio save file from a path into a complete save state.
    ///
    /// The full inflated `level.dat` stream (every `level.datN` member, in
    /// numeric order) is read sequentially. Only data this crate can decode
    /// is populated in the returned state; the per-surface FlowStatistics
    /// ID maps are decoded from the ForceData records (bead fm-28l), and
    /// sections whose layout is not yet decoded (networks, entities) are
    /// either empty or `None`, never fabricated.
    pub fn parse<P: AsRef<std::path::Path>>(
        path: P,
    ) -> Result<FactorioSaveState, Box<dyn std::error::Error>> {
        let mut archive = FactorioArchive::open(path)?;

        let level_init_data = archive.get_level_init_dat()?;

        // Read the FULL inflated level.dat stream sequentially — all chunk
        // members, not a prefix.
        let files = archive.get_level_dat_files();
        let chunk_count = files.len() as u32;
        let level_dat = {
            let mut archive = archive;
            let files = files;
            read_full_level_stream(|i| -> io::Result<Vec<u8>> {
                let name = files
                    .get(i)
                    .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "eof"))?;
                // The fetch closure yields the raw zlib-compressed member
                // bytes; ChunkedLevelStream inflates each chunk itself.
                archive
                    .read_member(name)
                    .map_err(|e| io::Error::other(e.to_string()))
            })?
        };

        let mut save_state = FactorioSaveState::new();
        save_state.level_init_data = level_init_data;
        save_state.level_stream_size = Some(level_dat.len() as u64);
        save_state.level_stream_chunks = Some(chunk_count);

        // Version: honest decode from the raw level-init.dat frame (which
        // is the real version record carried by the save), falling back to
        // the level.dat stream frame.
        save_state.version = Self::decode_version(&save_state.level_init_data, &level_dat);

        // Level dat content: the mod table, the startup settings table, the
        // map-metadata section and the 42 prototype ID-mapping tables are
        // all decoded structurally from the stream.
        if !level_dat.is_empty() {
            if let Ok(content) = factorio_save_state::level_dat::parse_level_dat_content(&level_dat) {
                save_state.level_dat_content = Some(content);
            }
        }

        // Honest structural reports. The ForceManager section
        // (including the per-surface FlowStatistics records, bead
        // fm-28l, AND the LogisticNetworkManager sections carrying the
        // real LogisticNetwork objects, bead fm-ucr) and the post-force
        // walk — which decodes the Surface pre-headers AND the
        // ElectricNetworkManager section (bead fm-co9) — are decoded
        // from their verified offsets.
        if !level_dat.is_empty() {
            // ForceManager: the ForceData records begin exactly where
            // the `Map::save` tail section ended (`offset_after` from the
            // level.dat walk — offset 388480 in factorio-save.zip and
            // offset 392034 in _autosave1.zip). When the tail section was
            // not decoded there is no verified start offset, so the
            // forces (and, behind them, the surfaces) are honestly left
            // empty.
            let force_start = save_state
                .level_dat_content
                .as_ref()
                .and_then(|content| content.map_tail_sections.as_ref())
                .map_or(0usize, |tail| tail.offset_after);
            if force_start > 0 {
                let mut force_cursor = force_start;
                if let Ok(manager) =
                    factorio_save_state::force::parse_force_manager(&level_dat, &mut force_cursor)
                {
                    // Flow statistics decoded from the ForceData records
                    // themselves (bead fm-28l): the per-surface
                    // item/fluid/entity FlowStatistics ID maps.
                    save_state.flow_statistics = Some(
                        factorio_save_state::FlowStatistics {
                            forces: manager
                                .forces
                                .iter()
                                .map(|f| {
                                    factorio_save_state::ForceFlowStatistics {
                                        force_name: f.name.clone(),
                                        surfaces: f.flow_statistics.clone(),
                                    }
                                })
                                .collect(),
                        },
                    );
                    // Logistic networks decoded from each ForceData
                    // record's LogisticNetworkManager section (bead
                    // fm-ucr): every network across all forces, in
                    // stream order, into the flat state-level list.
                    save_state.logistic_networks = manager
                        .forces
                        .iter()
                        .flat_map(|f| f.logistic_networks.iter().cloned())
                        .collect();
                    save_state.forces = manager.forces;

                    // Surface section: the 13-step post-force walk
                    // starts at the first byte after the ForceManager
                    // section (`manager.offset_after` — offset
                    // 85509826 in factorio-save.zip, offset 85585830
                    // in _autosave1.zip) and lands on Surface[0]'s
                    // name SO_str (offset 100241311 / 100371171).
                    let mut surface_cursor = manager.offset_after;
                    if let Ok(walk) =
                        factorio_save_state::surface::parse_surfaces(&level_dat, &mut surface_cursor)
                    {
                        save_state.surfaces = walk.surfaces;
                        // The ElectricNetworkManager section (section 9
                        // of the post-force walk) is decoded along the
                        // walk: each network carries its produced /
                        // consumed power from its flow-statistics maps
                        // (bead fm-co9).
                        save_state.electric_networks = walk.electric_networks;
                    }
                }
            }
        }

        Ok(save_state)
    }

    /// Parses the `level-init.dat` header of a save.
    pub fn parse_level_init_header<P: AsRef<std::path::Path>>(
        path: P,
    ) -> Result<SaveFileHeader, Box<dyn std::error::Error>> {
        let mut archive = FactorioArchive::open(path)?;
        let data = archive.get_level_init_dat()?;
        Ok(parse_save_file_header(&data)?)
    }

    /// Parses the `level.dat0` header (prologue of the logical level stream).
    pub fn parse_level_header<P: AsRef<std::path::Path>>(
        path: P,
    ) -> Result<SaveFileHeader, Box<dyn std::error::Error>> {
        let (bytes, _) = Self::inflate_level_chunks(path.as_ref(), Some(1))?;
        if bytes.is_empty() {
            return Err("empty level stream".into());
        }
        Ok(parse_save_file_header(&bytes)?)
    }

    /// Decodes the save's version string from the raw level-init.dat
    /// (the real version record) with the level.dat stream frame as fallback.
    fn decode_version(level_init_data: &[u8], level_dat: &[u8]) -> Option<String> {
        if let Ok(li) = factorio_metadata::LevelInit::parse(level_init_data) {
            return Some(format!("{}.{}.{}", li.version_word, li.second_word, li.marker));
        }
        if let Ok(h) = parse_save_file_header(level_dat) {
            return Some(format!("{}.{}.{}", h.major, h.minor, h.build));
        }
        None
    }

    /// Inflates the first N chunk members of the level stream from a save,
    /// returning the concatenated logical bytes plus the chunk count.
    ///
    /// Chunks are ordered numerically by the `level.datN` extension digits.
    /// `None` reads the whole stream. Kept as a helper for tests and callers
    /// that deliberately want a prefix; [`FactorioParser::parse`] always
    /// reads the full stream.
    pub fn inflate_level_chunks<P: AsRef<std::path::Path>>(
        path: P,
        max_chunks: Option<usize>,
    ) -> io::Result<(Vec<u8>, usize)> {
        let mut archive =
            FactorioArchive::open(path).map_err(|e| io::Error::other(e.to_string()))?;
        let files = archive.get_level_dat_files();
        let limit = max_chunks.unwrap_or(usize::MAX);
        let mut out = Vec::new();
        let mut count = 0usize;
        for name in files.into_iter().take(limit) {
            let raw = archive
                .read_member(&name)
                .map_err(|e| io::Error::other(e.to_string()))?;
            let logical = factorio_stream::inflate_chunk(&raw)?;
            out.extend_from_slice(&logical);
            count += 1;
        }
        Ok((out, count))
    }

    /// Inflates the first N chunk members of the level stream from an archive,
    /// returning the concatenated logical bytes plus the chunk count.
    ///
    /// Chunks are ordered numerically by the `level.datN` extension digits.
    pub fn inflate_level_chunks_from_archive(archive: &mut FactorioArchive, max_chunks: Option<usize>) -> io::Result<(Vec<u8>, usize)> {
        let files = archive.get_level_dat_files();
        let limit = max_chunks.unwrap_or(usize::MAX);
        let mut out = Vec::new();
        let mut count = 0usize;
        for name in files.into_iter().take(limit) {
            let raw = archive
                .read_member(&name)
                .map_err(|e| io::Error::other(e.to_string()))?;
            let logical = factorio_stream::inflate_chunk(&raw)?;
            out.extend_from_slice(&logical);
            count += 1;
        }
        Ok((out, count))
    }

    /// Reads the declared total decompressed stream size from
    /// `level.datmetadata`.
    pub fn read_level_stream_size<P: AsRef<std::path::Path>>(
        path: P,
    ) -> io::Result<u32> {
        let mut archive =
            FactorioArchive::open(path).map_err(|e| io::Error::other(e.to_string()))?;
        let md = archive
            .get_level_dat_metadata()
            .map_err(|e| io::Error::other(e.to_string()))?;
        let (magic, _) = parse_level_dat_metadata(&md)
            .map_err(|e| io::Error::other(e.to_string()))?;
        Ok(magic)
    }

    /// Extracts the full metadata bundle (`description.json`, `info.json`,
    /// `level.datmetadata`, structured `level-init.dat`) from a save.
    pub fn save_metadata<P: AsRef<std::path::Path>>(
        path: P,
    ) -> Result<SaveMetadata, Box<dyn std::error::Error>> {
        let file = std::fs::File::open(path)?;
        let mut archive = zip::ZipArchive::new(file)?;
        let metadata = SaveMetadata::from_archive(&mut archive)?;

        if let Some(ref bytes) = metadata.level_init {
            // Structured level-init.dat parse is best-effort; failure does
            // not invalidate the metadata bundle.
            let _ = factorio_metadata::LevelInit::parse(bytes);
        }

        Ok(metadata)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> &'static str {
        "../../fixtures/factorio-save.zip"
    }

    fn fixture_present() -> bool {
        std::path::Path::new(fixture()).exists()
    }

    #[test]
    fn test_parse_fixture() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let st = FactorioParser::parse(fixture()).unwrap();
        assert!(!st.level_init_data.is_empty());
        assert!(st.version.is_some());
    }

    #[test]
    fn test_parse_level_init_header_fixture() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let h = FactorioParser::parse_level_init_header(fixture()).unwrap();
        assert_eq!((h.major, h.minor, h.build), (2, 1, 0x11));
        assert_eq!(h.scenario, "freeplay");
        assert_eq!(h.base_mod, "base");
    }

    #[test]
    fn test_parse_level_header_fixture() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let h = FactorioParser::parse_level_header(fixture()).unwrap();
        assert_eq!((h.major, h.minor, h.build), (2, 1, 0x18));
        assert_eq!(h.flags, 1);
        assert_eq!(h.scenario, "freeplay");
        assert_eq!(h.base_mod, "base");
    }

    #[test]
    fn test_inflate_first_two_chunks() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let (bytes, count) = FactorioParser::inflate_level_chunks(fixture(), Some(2)).unwrap();
        assert_eq!(count, 2);
        assert_eq!(bytes.len(), 2 * (1 << 20));
    }

    #[test]
    fn test_read_level_stream_size() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let size = FactorioParser::read_level_stream_size(fixture()).unwrap();
        assert_eq!(size, 392 * (1 << 20) + 327468);
    }

    #[test]
    fn test_save_metadata_fixture() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let meta = FactorioParser::save_metadata(fixture()).unwrap();
        assert_eq!(meta.prefix, "_autosave5/");
        let desc = meta.description.as_ref().unwrap();
        assert_eq!(desc.order.as_deref(), Some("a"));
        let info = meta.info_json.as_ref().unwrap();
        assert!(info.is_null);
        assert!(meta.level_init.is_some());
        assert_eq!(meta.level_dat_files().len(), 393);
    }

    #[test]
    fn test_level_dat_content_integration() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }

        // The mod table is decoded honestly from the full stream: the
        // fixture carries 17 mods, the first of which is the base mod.
        let (bytes, _count) = FactorioParser::inflate_level_chunks(fixture(), None).unwrap();
        let mut offset = 0usize;
        let mods = factorio_save_state::level_dat::parse_header_and_mods(&bytes, &mut offset).unwrap();
        assert!(!mods.is_empty());
        assert_eq!(mods[0], "base");
        assert_eq!(mods.len(), 17);

        // The full content parse yields the mods, the startup settings and
        // the decoded 42 prototype ID-mapping tables.
        let st = FactorioParser::parse(fixture()).unwrap();
        let content = st.level_dat_content.as_ref().unwrap();
        assert_eq!(content.mods.len(), 17);
        assert_eq!(content.mods[0], "base");
        let tables = content
            .prototype_tables
            .as_ref()
            .expect("prototype tables should be decoded");
        assert_eq!(tables.tables.len(), 42);
        assert_eq!(tables.offset_after, 161651);
        assert_eq!(
            tables.table_named("ItemPrototype").unwrap().total_entries(),
            466
        );

        // The startup settings table is now decoded honestly: 56 entries
        // landing the cursor on the first byte of the PrototypeList tables.
        let settings = content.settings.as_ref().expect("settings should be decoded");
        assert_eq!(settings.entries.len(), 56);
        assert_eq!(settings.offset_after, 3811);
        assert!(settings.entries[0].key.starts_with("heroturrets-"));
    }

    #[test]
    fn test_surfaces_and_forces_decoded() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }

        // The ForceManager section IS decoded: all 3 ForceData records
        // (player/enemy/neutral) with their wire indices and the
        // player's 25 space platforms. The 13-step post-force walk
        // decodes the 30 surface pre-header records plus Surface[0]'s
        // name.
        let st = FactorioParser::parse(fixture()).unwrap();

        assert_eq!(st.surfaces.len(), 30);
        assert_eq!(st.surfaces[0].name.as_deref(), Some("nauvis"));
        assert_eq!(st.surfaces[0].surface_index, 0);
        assert!(st.surfaces[1].name.is_none());
        assert_eq!(st.forces.len(), 3);
        assert_eq!(st.forces[0].name, "player");
        assert_eq!(st.forces[0].force_index, 1);
        assert_eq!(st.forces[0].space_platforms.len(), 25);
        assert_eq!(st.forces[1].name, "enemy");
        assert_eq!(st.forces[1].force_index, 2);
        assert_eq!(st.forces[2].name, "neutral");
        assert_eq!(st.forces[2].force_index, 3);
    }

    #[test]
    fn test_flow_statistics_decoded_from_forcedata() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }

        // The FlowStatistics ID maps are decoded from the ForceData
        // records (bead fm-28l). Ground truth on the player force's
        // surface 0 (Nauvis) in fixtures/factorio-save.zip: 771
        // produced entries summing to 6,840,113,753 and 645 consumed
        // entries summing to 6,725,887,461.
        let st = FactorioParser::parse(fixture()).unwrap();

        let stats = st
            .flow_statistics
            .as_ref()
            .expect("flow statistics must be decoded from the ForceData records");
        assert_eq!(stats.forces.len(), 3);
        let player = &stats.forces[0];
        assert_eq!(player.force_name, "player");
        assert_eq!(player.surfaces.len(), 30);

        let item_flow = player
            .surfaces[0]
            .item_flow
            .as_ref()
            .expect("player surface 0 carries item flow");
        assert_eq!(item_flow.produced.len(), 771);
        assert_eq!(
            item_flow.produced.iter().map(|e| e.value).sum::<u64>(),
            6_840_113_753
        );
        assert_eq!(item_flow.consumed.len(), 645);
        assert_eq!(
            item_flow.consumed.iter().map(|e| e.value).sum::<u64>(),
            6_725_887_461
        );

        // Fluid flow on surface 0 is present and non-empty.
        let fluid_flow = player
            .surfaces[0]
            .fluid_flow
            .as_ref()
            .expect("player surface 0 carries fluid flow");
        assert!(!fluid_flow.produced.is_empty());
        assert!(!fluid_flow.consumed.is_empty());

        // The save-level helpers sum the item-flow produced/consumed
        // maps over every force and surface.
        assert!(stats.total_produced() > 0);
        assert!(stats.total_consumed() > 0);
        assert!(stats.produced_entries() >= 771);
        assert!(stats.consumed_entries() >= 645);
    }

    #[test]
    fn test_electric_and_logistic_networks_parsed() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }

        // The ElectricNetworkManager section (section 9 of the post-force
        // walk) IS decoded: factorio-save.zip carries 96 electric
        // networks, of which 33 carry non-empty produced/consumed
        // flow-statistics maps (bead fm-co9). The logistic networks
        // (each ForceData record's LogisticNetworkManager section) are
        // decoded from the ForceManager section (bead fm-ucr).
        let st = FactorioParser::parse(fixture()).unwrap();

        assert_eq!(st.electric_networks.len(), 96);
        let nonzero = st
            .electric_networks
            .iter()
            .filter(|n| n.power_production > 0.0 || n.power_consumption > 0.0)
            .count();
        assert_eq!(nonzero, 33);
        assert!(
            st.electric_networks
                .iter()
                .any(|n| n.power_production > 0.0),
            "at least one electric network must carry non-zero production"
        );
        // The player force's LogisticNetworkManager records carry the
        // real networks (bead fm-ucr): managers 0,5,8,11,16 are present
        // with 6,5,2,2,1 networks respectively => 16 total.
        assert_eq!(st.forces[0].logistic_networks.len(), 16);
        // The flat state-level list aggregates every force's networks
        // in stream order.
        let expected_total: usize =
            st.forces.iter().map(|f| f.logistic_networks.len()).sum();
        assert_eq!(st.logistic_networks.len(), expected_total);
        assert!(!st.logistic_networks.is_empty());
        // The fixture's big "main" network (id 4) carries a large
        // supply + request set.
        let main = st
            .logistic_networks
            .iter()
            .find(|n| n.id == 4)
            .expect("the fixture's main logistic network (id 4) is decoded");
        assert_eq!(main.supply_count, 869);
        assert_eq!(main.request_count, 143);
    }

    #[test]
    fn test_parse_reads_full_stream() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }

        // The parse must read the whole inflated stream: every one of the
        // fixture's 393 chunk members must be inflated (~392 MiB + tail).
        let st = FactorioParser::parse(fixture()).unwrap();
        let size = st.level_stream_size.unwrap() as usize;
        assert!(size > 390 * (1 << 20), "expected the full stream, got only {} bytes", size);
        let chunks = st.level_stream_chunks.unwrap() as usize;
        assert_eq!(chunks, 393);
        // The last chunk is a partial tail (< 1 MiB).
        let full_chunks = 392 * (1 << 20);
        assert!(size > full_chunks);
        assert!(size - full_chunks < (1 << 20));
    }
}
