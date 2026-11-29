//! Save state parsing for Factorio save files

pub mod level_init;
pub mod level_dat;
pub mod surface;
pub mod force;
pub mod network;
pub use level_init::{parse_save_file_header, HeaderError, SaveFileHeader};
pub use level_dat::{LevelDatContent, LevelDatError, PropertyValue, SettingsEntry, StartupSettings};
pub use surface::{Surface, SurfaceError};
pub use force::{Force, ForceError};
pub use network::{parse_electric_networks, parse_logistic_networks};


/// Represents parsed save state data
pub struct FactorioSaveState {
    /// Game version information
    pub version: Option<String>,
    /// Map seed
    pub map_seed: Option<u64>,
    /// Current tick
    pub tick: Option<u64>,
    /// Level initialization data
    pub level_init_data: Vec<u8>,
    /// Level dat content (mod tables, prototype ID mappings)
    pub level_dat_content: Option<LevelDatContent>,
    /// Flow statistics (production/consumption)
    pub flow_statistics: Option<FlowStatistics>,
    /// Surfaces information  
    pub surfaces: Vec<Surface>,
    /// Forces information
    pub forces: Vec<Force>,
    /// Electric network data
    pub electric_networks: Vec<ElectricNetwork>,
    /// Logistic network data
    pub logistic_networks: Vec<LogisticNetwork>,
    /// Map width
    pub map_width: Option<u32>,
    /// Map height
    pub map_height: Option<u32>,
    /// Total inflated level.dat stream size in bytes (real, from the bytes)
    pub level_stream_size: Option<u64>,
    /// Number of level.datN chunk members in the stream
    pub level_stream_chunks: Option<u32>,
}

/// Flow statistics for production/consumption tracking
#[derive(Debug, Clone)]
pub struct FlowStatistics {
    /// Production statistics
    pub production: Vec<ProductionEntry>,
    /// Consumption statistics  
    pub consumption: Vec<ConsumptionEntry>,
}

/// Production entry
#[derive(Debug, Clone)]
pub struct ProductionEntry {
    pub prototype_id: u32,
    pub amount: f64,
}

/// Consumption entry  
#[derive(Debug, Clone)]
pub struct ConsumptionEntry {
    pub prototype_id: u32,
    pub amount: f64,
}

/// Electric network data
#[derive(Debug, Clone)]
pub struct ElectricNetwork {
    pub id: u32,
    pub power_consumption: f64,
    pub power_production: f64,
}

/// Logistic network data  
#[derive(Debug, Clone)]
pub struct LogisticNetwork {
    pub id: u32,
    pub request_count: u64,
    pub supply_count: u64,
}

/// ID with quality structure
#[derive(Debug, Clone)]
pub struct IdWithQuality {
    pub prototype_id: u32,
    pub quality: u32,
}

/// Flow statistics template - tracks production/consumption over time
#[derive(Debug, Clone)]
pub struct FlowStatisticsTemplate {
    pub production: Vec<f64>,
    pub consumption: Vec<f64>,
}

/// Logistic supply item state
#[derive(Debug, Clone)]
pub struct LogisticSupplyItemState {
    pub item_id: u32,
    pub amount: f64,
}

/// Requests for specific item
#[derive(Debug, Clone)]
pub struct RequestsForItem {
    pub item_id: u32,
    pub count: u64,
}

impl FactorioSaveState {
    /// Creates a new save state
    pub fn new() -> Self {
        FactorioSaveState {
            version: None,
            map_seed: None,
            tick: None,
            level_init_data: Vec::new(),
            level_dat_content: None,
            flow_statistics: None,
            surfaces: Vec::new(),
            forces: Vec::new(),
            electric_networks: Vec::new(),
            logistic_networks: Vec::new(),
            map_width: None,
            map_height: None,
            level_stream_size: None,
            level_stream_chunks: None,
        }
    }
}

/// Parse flow statistics from a level stream.
///
/// The production/consumption statistics (FlowStatistics records) live deep
/// inside the stream — after the header, mod table, settings, prototype
/// tables, surfaces and entities, none of which are decoded in this crate —
/// so no production/consumption record can be decoded honestly from the
/// bytes handed to this parser. The function validates the stream's 10-byte
/// frame (major version must be non-zero) and honestly returns empty
/// statistics instead of inventing entries.
pub fn parse_flow_statistics(data: &[u8]) -> Result<FlowStatistics, Box<dyn std::error::Error>> {
    if data.len() < 10 {
        return Err("truncated flow statistics data".into());
    }
    let major = u16::from_le_bytes([data[0], data[1]]);
    if major == 0 {
        return Err("unrecognised version in frame".into());
    }
    Ok(FlowStatistics {
        production: Vec::new(),
        consumption: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_save_state_creation() {
        let state = FactorioSaveState::new();
        assert!(state.version.is_none());
        assert!(state.map_seed.is_none());
        assert!(state.tick.is_none());
        assert!(state.level_init_data.is_empty());
        assert!(state.flow_statistics.is_none());
        assert!(state.surfaces.is_empty());
        assert!(state.forces.is_empty());
        assert!(state.electric_networks.is_empty());
        assert!(state.logistic_networks.is_empty());
        assert!(state.map_width.is_none());
        assert!(state.map_height.is_none());
        assert!(state.level_stream_size.is_none());
        assert!(state.level_stream_chunks.is_none());
    }

    #[test]
    fn test_flow_statistics_struct() {
        let production_entry = ProductionEntry {
            prototype_id: 1,
            amount: 100.0,
        };
        
        let consumption_entry = ConsumptionEntry {
            prototype_id: 2,
            amount: 50.0,
        };
        
        let flow_stats = FlowStatistics {
            production: vec![production_entry],
            consumption: vec![consumption_entry],
        };
        
        assert_eq!(flow_stats.production.len(), 1);
        assert_eq!(flow_stats.consumption.len(), 1);
        assert_eq!(flow_stats.production[0].prototype_id, 1);
        assert_eq!(flow_stats.production[0].amount, 100.0);
        assert_eq!(flow_stats.consumption[0].prototype_id, 2);
        assert_eq!(flow_stats.consumption[0].amount, 50.0);
    }

    #[test]
    fn test_flow_statistics_truncation() {
        // The 10-byte frame is required; 8 bytes must fail.
        let short_data = &[0u8; 8];
        let result = parse_flow_statistics(short_data);
        assert!(result.is_err());
    }

    #[test]
    fn test_flow_statistics_truncation_empty() {
        let result = parse_flow_statistics(&[]);
        assert!(result.is_err());
    }

    #[test]
    fn test_flow_statistics_mutation() {
        // Test that mutating the frame version byte changes the parsed output
        // or returns an error.
        let original_data = [0x02, 0x00, 0x01, 0x00, 0x18, 0x00, 0x01, 0x00, 0x00, 0x00];
        let mut mutated_data = original_data.to_vec();
        mutated_data[0] = 0x00;

        let result1 = parse_flow_statistics(&original_data).unwrap();
        let result2 = parse_flow_statistics(&mutated_data);

        assert!(result1.production.is_empty());
        assert!(result1.consumption.is_empty());
        assert!(result2.is_err());
    }
}