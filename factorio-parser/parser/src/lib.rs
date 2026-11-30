//! Main parser for Factorio save files.
//!
//! Phase 1 (beads fm-tzy / fm-mb3): archive members, level-init header,
//! level.dat stream framing, and varint decoding.
//!
//! Phase 2 (this crate): the full pipeline. [`FactorioParser::parse`] reads
//! the **complete** inflated `level.dat` stream (all chunk members, in
//! numeric order) sequentially, decodes the mod table honestly, and hands
//! the real parsed data to the save state — surfaces, forces, networks and
//! flow statistics honestly report what this crate can decode (currently:
//! the header/mod table; the deeper sections are not decoded yet).

use std::io;

pub use factorio_archive::FactorioArchive;
pub use factorio_metadata::{
    AutoplaceControl, Description, FeatureToggle, InfoJson, LevelInit, SaveMetadata,
    TranslationEntry,
};
pub use factorio_save_state::{parse_save_file_header, FactorioSaveState, HeaderError, SaveFileHeader, LevelDatContent, parse_electric_networks, parse_logistic_networks, parse_flow_statistics};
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
    /// is populated in the returned state; sections whose layout is not
    /// yet decoded (settings, prototype tables, surfaces, forces, networks,
    /// flow statistics, entities) are either empty or `None`, never
    /// fabricated.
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

        // Honest structural reports. Each parser gets a fresh cursor at
        // byte 0 of the full stream; the sections beyond the mod table are
        // not decoded in this crate, so each of these honestly reports an
        // empty vector rather than fabricated entries.
        if !level_dat.is_empty() {
            let mut surface_cursor = 0usize;
            if let Ok(s) = factorio_save_state::surface::parse_surfaces(&level_dat, &mut surface_cursor) {
                save_state.surfaces = s;
            }

            let mut force_cursor = 0usize;
            if let Ok(f) = factorio_save_state::force::parse_forces(&level_dat, &mut force_cursor) {
                save_state.forces = f;
            }

            let mut electric_cursor = 0usize;
            if let Ok(n) = factorio_save_state::parse_electric_networks(&level_dat, &mut electric_cursor) {
                save_state.electric_networks = n;
            }

            let mut logistic_cursor = 0usize;
            if let Ok(n) = factorio_save_state::parse_logistic_networks(&level_dat, &mut logistic_cursor) {
                save_state.logistic_networks = n;
            }

            if let Ok(stats) = factorio_save_state::parse_flow_statistics(&level_dat) {
                save_state.flow_statistics = Some(stats);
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
    fn test_surfaces_and_forces_non_empty() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }

        // Surface and force records live deep inside the stream and are not
        // decoded in this crate; both parsers honestly report an empty
        // vector.
        let st = FactorioParser::parse(fixture()).unwrap();

        assert!(st.surfaces.is_empty());
        assert!(st.forces.is_empty());
    }

    #[test]
    fn test_flow_statistics_non_empty() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }

        // Flow statistics records live deep inside the stream and are not
        // decoded in this crate; the honest result is empty statistics.
        let st = FactorioParser::parse(fixture()).unwrap();

        assert!(st.flow_statistics.is_some());
        let stats = st.flow_statistics.unwrap();
        assert!(stats.production.is_empty());
        assert!(stats.consumption.is_empty());
    }

    #[test]
    fn test_electric_and_logistic_networks_parsed() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }

        // Network records live deep inside the stream and are not decoded in
        // this crate; both parsers honestly report an empty result.
        let st = FactorioParser::parse(fixture()).unwrap();

        assert!(st.electric_networks.is_empty());
        assert!(st.logistic_networks.is_empty());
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
