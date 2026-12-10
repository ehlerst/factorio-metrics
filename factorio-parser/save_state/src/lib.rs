//! Save state parsing for Factorio save files

pub mod level_init;
pub mod level_dat;
pub mod surface;
pub mod force;
pub mod network; pub mod flow_statistics;
pub use level_init::{parse_save_file_header, HeaderError, SaveFileHeader};
pub use level_dat::{
    parse_applied_migrations, parse_map_tail_sections, parse_prototype_tables,
    ActiveEntitiesSummary, AppliedMigration, AppliedMigrations, AutoplaceControlEntry,
    CircuitCondition, CircuitRhsValue, GameFinishedInfo, LevelDatContent, LevelDatError,
    LocalisedString, MapCounts, MapGenSettingsInfo, MapMetadata, MapModSetting, MapModSettings,
    MapPosition, MapSettingsInfo, MapTailSections, ModSettingValue, Planets, PROTOTYPE_TABLE_LAYOUT,
    PrototypeEntry, PrototypeGroup, PrototypeTable, PrototypeTables, PropertyValue,
    PropertyExpressionName, RailPath, RailPathWaypoint, RailSegment, RandomGeneratorState,
    ScheduleInterrupt, ScheduleRecord, Schedulable, SettingsEntry, SignalIdWithQuality,
    StartupSettings, Train, TrainController, TrainManager, TrainSignalLogic, WaitCondition,
};
pub use surface::{Surface, SurfaceError};
pub use force::{Force, ForceError, ForceManager, SpacePlatform};
pub use network::parse_electric_networks;
pub use flow_statistics::{
    parse_flow_record, FlowKey, FlowMapEntry, FlowMaps, FlowStatistics, FlowStatisticsError,
    ForceFlowStatistics, SurfaceFlowStatistics,
};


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
    /// Logistic network data, decoded from each ForceData record's
    /// LogisticNetworkManager section (bead `fm-ucr`): every network's
    /// id plus the counts of its LogisticSupply and request entries,
    /// aggregated across all forces in stream order.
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

