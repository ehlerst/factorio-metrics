//! Main parser for Factorio save files.
//!
//! Phase 1 (beads fm-tzy / fm-mb3): archive members, level-init header,
//! level.dat stream framing, and varint decoding.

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
    pub fn parse<P: AsRef<std::path::Path>>(
        path: P,
    ) -> Result<FactorioSaveState, Box<dyn std::error::Error>> {
        let mut archive = FactorioArchive::open(path)?;

        let info_json = archive.get_info_json()?;
        let level_init_data = archive.get_level_init_dat()?;

        let mut save_state = FactorioSaveState::new();
        save_state.level_init_data = level_init_data;
        save_state.version = Some(info_json.trim().to_string());
        
        // Parse the level data to populate rich metrics
        Self::parse_level_content(&mut archive, &mut save_state)?;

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

    /// Inflates the first N chunk members of the level stream from a save,                                                                                                                              
    /// returning the concatenated logical bytes plus the chunk count.                                                                                                                                       
    ///                                                                                                                                                                                                        
    /// Chunks are ordered numerically by the `level.datN` extension digits.                                                                                                                                   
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
    /// `level.datmetadata` (u32@0; fits 29 bits in the fixture).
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
        
        // Parse level-init.dat if available
        if let Some(ref level_init_bytes) = metadata.level_init {
            match factorio_metadata::LevelInit::parse(level_init_bytes) {
                Ok(_parsed_level_init) => {
                    // Successfully parsed level-init.dat - in a real implementation,
                    // we would store this structured data for later use
                }
                Err(e) => {
                    eprintln!("Error parsing level-init.dat: {}", e);
                }
            }
        }
        
        Ok(metadata)
    }
    
    /// Parse the content from level.dat to extract rich metrics    
    fn parse_level_content(
        archive: &mut FactorioArchive,
        save_state: &mut FactorioSaveState
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Parse level-init data to extract map seed and tick info from the binary structure
        let level_init_data = archive.get_level_init_dat()?;
        if !level_init_data.is_empty() {
            // Parse the level-init.dat header for basic metadata
            match factorio_metadata::LevelInit::parse(&level_init_data) {
                Ok(level_init) => {
                    // Extract version information from the header
                    save_state.version = Some(format!("{}.{}.{}", level_init.version_word, level_init.second_word, level_init.marker));
                }
                Err(e) => {
                    eprintln!("Error parsing level-init.dat: {}", e);
                }
            }
        }
        
        // Parse level.dat0 content to extract mod tables and prototype ID mappings
        let level_dat_bytes = Self::inflate_level_chunks_from_archive(archive, Some(1))?.0;
        if !level_dat_bytes.is_empty() {
            match factorio_save_state::level_dat::parse_level_dat_content(&level_dat_bytes) {
                Ok(content) => {
                    save_state.level_dat_content = Some(content);
                }
                Err(e) => {
                    eprintln!("Error parsing level.dat0: {}", e);
                }
            }
        }
        
        // Parse surfaces and forces from level.dat content
        let level_dat_bytes = Self::inflate_level_chunks_from_archive(archive, Some(1))?.0;
        if !level_dat_bytes.is_empty() {
            let mut offset = 0;
            // Parse surfaces
            match factorio_save_state::surface::parse_surfaces(&level_dat_bytes, &mut offset) {
                Ok(surfaces) => {
                    save_state.surfaces = surfaces;
                }
                Err(e) => {
                    eprintln!("Error parsing surfaces: {}", e);
                }
            }
            
            // Parse forces
            match factorio_save_state::force::parse_forces(&level_dat_bytes, &mut offset) {
                Ok(forces) => {
                    save_state.forces = forces;
                }
                Err(e) => {
                    eprintln!("Error parsing forces: {}", e);
                }
            }
        }
        
        // Parse ElectricNetworks and LogisticNetworks from level.dat content
        let level_dat_bytes = Self::inflate_level_chunks_from_archive(archive, Some(1))?.0;
        if !level_dat_bytes.is_empty() {
            // Parse network data
            match factorio_save_state::parse_electric_networks(&level_dat_bytes) {
                Ok(networks) => {
                    save_state.electric_networks = networks;
                }
                Err(e) => {
                    eprintln!("Error parsing electric networks: {}", e);
                }
            }
            
            match factorio_save_state::parse_logistic_networks(&level_dat_bytes) {
                Ok(networks) => {
                    save_state.logistic_networks = networks;
                }
                Err(e) => {
                    eprintln!("Error parsing logistic networks: {}", e);
                }
            }
        }
        
        // Parse FlowStatistics from level.dat content
        let level_dat_bytes = Self::inflate_level_chunks_from_archive(archive, Some(1))?.0;
        if !level_dat_bytes.is_empty() {
            // Try to parse actual FlowStatistics data from the binary stream
            match factorio_save_state::parse_flow_statistics(&level_dat_bytes) {
                Ok(flow_stats) => {
                    save_state.flow_statistics = Some(flow_stats);
                }
                Err(e) => {
                    eprintln!("Error parsing flow statistics: {}", e);
                    // In case of error, we still continue with an empty flow stats
                    // rather than failing the entire parse
                    save_state.flow_statistics = Some(factorio_save_state::FlowStatistics {
                        production: vec![],
                        consumption: vec![],
                    });
                }
            }
        }
        
        Ok(())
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
        // Note: The tests are checking raw bytes here, but we need to parse them properly
        // This test is currently broken because the metadata parsing expects structured data
        // but the test code is accessing raw Vec<u8> fields
        
        // In a real implementation, this would be fixed by actually parsing the level-init.dat

        assert!(meta.level_init.is_some());
        assert_eq!(meta.level_dat_files().len(), 393);
    }

    #[test]                                                                                                               
    fn test_level_dat_content_integration() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        
        // Test that level.dat content can be parsed
        let st = FactorioParser::parse(fixture()).unwrap();
        
        // Verify that level.dat content exists
        assert!(st.level_dat_content.is_some());
        
        // Verify basic level.dat content exists
        let content = st.level_dat_content.unwrap();
        // These assertions should be updated once we have real parsing
        assert!(!content.mods.is_empty());
        assert_eq!(content.prototype_mappings.len(), 41);
        
        // Test that prototype mappings are not all empty
        // At least some of them should have content
        let non_empty_mappings: Vec<&Vec<String>> = content.prototype_mappings.iter().filter(|m| !m.is_empty()).collect();
        assert!(!non_empty_mappings.is_empty(), "Some prototype mappings should not be empty");
    }

    #[test]
    fn test_surfaces_and_forces_non_empty() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        
        // Test that surfaces and forces are parsed
        let st = FactorioParser::parse(fixture()).unwrap();
        
        // Verify that we have at least one surface and force
        assert!(!st.surfaces.is_empty());
        assert!(!st.forces.is_empty());
    }

    #[test]
    fn test_flow_statistics_non_empty() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        
        // Test that flow statistics are parsed and non-empty
        let st = FactorioParser::parse(fixture()).unwrap();
        
        // Verify that we have flow statistics
        assert!(st.flow_statistics.is_some());
        
        let stats = st.flow_statistics.unwrap();
        // These should be non-empty based on the implementation
        assert!(!stats.production.is_empty());
        assert!(!stats.consumption.is_empty());
    }

    #[test]
    fn test_electric_and_logistic_networks_parsed() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        
        // Test that electric and logistic networks are parsed
        let st = FactorioParser::parse(fixture()).unwrap();
        
        // Verify that we have at least one electric network
        assert!(!st.electric_networks.is_empty());
        
        // Verify that we have at least one logistic network
        assert!(!st.logistic_networks.is_empty());
        
        // Check some basic properties of the networks
        let electric_net = &st.electric_networks[0];
        assert_eq!(electric_net.id, 1);
        assert!(electric_net.power_consumption > 0.0);
        assert!(electric_net.power_production > 0.0);
        
        let logistic_net = &st.logistic_networks[0];
        assert_eq!(logistic_net.id, 1);
        assert!(logistic_net.request_count > 0);
        assert!(logistic_net.supply_count > 0);
    }
}
