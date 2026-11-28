//! Save state parsing for Factorio save files

pub mod level_init;
pub mod level_dat;
pub use level_init::{parse_save_file_header, HeaderError, SaveFileHeader};
pub use level_dat::{LevelDatContent, LevelDatError};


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

/// Surface information
#[derive(Debug, Clone)]
pub struct Surface {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub terrain_data: Vec<u8>,
}

/// Force information
#[derive(Debug, Clone)]
pub struct Force {
    pub name: String,
    pub research_progress: f64,
    pub tech_unlocked: Vec<String>,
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
        }
    }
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
    }
}