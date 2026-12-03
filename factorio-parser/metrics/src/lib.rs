//! Prometheus metrics exporter for Factorio save files.
//!
//! Wires a parsed [`FactorioSaveState`] into Prometheus gauges and counters.
//! The version gauges are decoded sequentially from the raw `level_init_data`
//! bytes (the 10-byte prologue frame) with an advancing cursor; every other
//! metric comes from the parsed save state (surfaces, forces, flow
//! statistics, electric networks and logistic networks).
//!
//! The collector owns a private [`Registry`], so rendering is isolated from
//! any global default registry and from other collector instances. Each call
//! to [`FactorioMetricsCollector::export_metrics`] increments the
//! `factorio_saves_parsed_total` counter exactly once.

use factorio_save_state::FactorioSaveState; 
use prometheus::{Encoder, Gauge, IntCounter, IntGauge, Registry, TextEncoder};

/// Bytes consumed by the level prologue frame: u16 major, u16 minor,
/// u16 build, u32 flags.
pub const VERSION_FRAME_LEN: usize = 10;

/// Errors raised while decoding the version prologue frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionFrameError {
    /// The buffer ended before the 10-byte frame was complete.
    Truncated(usize),
    /// The frame's major version was zero (not a valid level stream).
    InvalidVersion,
}

impl std::fmt::Display for VersionFrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VersionFrameError::Truncated(off) => {
                write!(f, "truncated version frame at byte {}", off)
            }
            VersionFrameError::InvalidVersion => {
                write!(f, "unrecognised version in frame")
            }
        }
    }
}

impl std::error::Error for VersionFrameError {}

/// Decoded prologue frame of a level stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionFrame {
    /// Save version major (e.g. 2).
    pub major: u16,
    /// Save version minor (e.g. 1).
    pub minor: u16,
    /// Save version build/sub.
    pub build: u16,
    /// u32 directly after the version triple.
    pub flags: u32,
}

/// Reads the 10-byte version prologue sequentially from `data` starting at
/// `*offset`. On success the cursor is advanced past the frame and the
/// decoded value is returned; on failure the cursor is left at its start.
pub fn parse_version_frame(
    data: &[u8],
    offset: &mut usize,
) -> Result<VersionFrame, VersionFrameError> {
    if data.len().saturating_sub(*offset) < VERSION_FRAME_LEN {
        return Err(VersionFrameError::Truncated(*offset));
    }
    let start = *offset;
    let major = u16::from_le_bytes([data[start], data[start + 1]]);
    let minor = u16::from_le_bytes([data[start + 2], data[start + 3]]);
    let build = u16::from_le_bytes([data[start + 4], data[start + 5]]);
    let flags = u32::from_le_bytes([
        data[start + 6],
        data[start + 7],
        data[start + 8],
        data[start + 9],
    ]);
    if major == 0 {
        return Err(VersionFrameError::InvalidVersion);
    }
    *offset = start + VERSION_FRAME_LEN;
    Ok(VersionFrame {
        major,
        minor,
        build,
        flags,
    })
}

/// Metrics collector for Factorio save data.
pub struct FactorioMetricsCollector {
    registry: Registry,
    /// Total number of saves rendered (incremented on each export).
    saves_parsed: IntCounter,
    /// Gauge for the level-init major version (parsed from the frame).
    version_major: IntGauge,
    /// Gauge for the level-init minor version (parsed from the frame).
    version_minor: IntGauge,
    /// Gauge for the level-init build/marker (parsed from the frame).
    version_build: IntGauge,
    /// Number of raw level-init bytes carried by the parsed state.
    level_init_bytes: IntGauge,
    /// Map seed (unset saves render as 0).
    map_seed: IntGauge,
    /// Current tick (unset saves render as 0).
    current_tick: IntGauge,
    /// Number of surfaces.
    surface_count: IntGauge,
    /// Sum of surface widths * heights (all surfaces).
    surface_area_total: IntGauge,
    /// Number of forces.
    force_count: IntGauge,
    /// Number of space platforms across all forces.
    force_space_platforms_total: IntGauge,
    /// Sum of production amounts across all flow entries.
    flow_production_total: Gauge,
    /// Sum of consumption amounts across all flow entries.
    flow_consumption_total: Gauge,
    /// Number of production entries in the flow statistics.
    flow_production_entries: IntGauge,
    /// Number of consumption entries in the flow statistics.
    flow_consumption_entries: IntGauge,
    /// Number of electric networks.
    electric_network_count: IntGauge,
    /// Total power consumption across all electric networks.
    total_power_consumption: Gauge,
    /// Total power production across all electric networks.
    total_power_production: Gauge,
    /// Number of logistic networks.
    logistic_network_count: IntGauge,
    /// Total logistic requests across all networks.
    total_logistic_requests: IntGauge,
    /// Total logistic supplies across all networks.
    total_logistic_supplies: IntGauge,
    /// Number of mods in the decoded mod table.
    mods_total: IntGauge,
    /// Total inflated level stream size in bytes.
    level_stream_size_bytes: IntGauge,
    /// Number of level.datN chunk members in the stream.
    level_stream_chunks: IntGauge,
}

impl FactorioMetricsCollector {
    /// Creates a new metrics collector with a private registry.
    pub fn new() -> Self {
        let registry = Registry::new();
        let saves_parsed = IntCounter::new("factorio_saves_parsed_total", "Total number of saves parsed").expect("valid saves counter");
        let version_major = IntGauge::new("factorio_version_major", "Level-init version major").expect("valid version major gauge");
        let version_minor = IntGauge::new("factorio_version_minor", "Level-init version minor").expect("valid version minor gauge");
        let version_build = IntGauge::new("factorio_version_build", "Level-init version build").expect("valid version build gauge");
        let level_init_bytes = IntGauge::new("factorio_level_init_bytes", "Number of level-init bytes carried by the parsed state").expect("valid level-init bytes gauge");
        let map_seed = IntGauge::new("factorio_map_seed", "Map seed").expect("valid map seed gauge");
        let current_tick = IntGauge::new("factorio_current_tick", "Current tick").expect("valid tick gauge");
        let surface_count = IntGauge::new("factorio_surface_count", "Number of surfaces").expect("valid surface count gauge");
        let surface_area_total = IntGauge::new("factorio_surface_area_total", "Sum of surface widths * heights").expect("valid surface area gauge");
        let force_count = IntGauge::new("factorio_force_count", "Number of forces").expect("valid force count gauge");
        let force_space_platforms_total = IntGauge::new("factorio_force_space_platforms_total", "Number of space platforms across all forces").expect("valid space platforms gauge");
        let flow_production_total = Gauge::new("factorio_flow_production_total", "Sum of production amounts").expect("valid flow production gauge");
        let flow_consumption_total = Gauge::new("factorio_flow_consumption_total", "Sum of consumption amounts").expect("valid flow consumption gauge");
        let flow_production_entries = IntGauge::new("factorio_flow_production_entries", "Number of production flow entries").expect("valid flow production entries gauge");
        let flow_consumption_entries = IntGauge::new("factorio_flow_consumption_entries", "Number of consumption flow entries").expect("valid flow consumption entries gauge");
        let electric_network_count = IntGauge::new("factorio_electric_network_count", "Number of electric networks").expect("valid electric network count gauge");
        let total_power_consumption = Gauge::new("factorio_total_power_consumption", "Total power consumption").expect("valid power consumption gauge");
        let total_power_production = Gauge::new("factorio_total_power_production", "Total power production").expect("valid power production gauge");
        let logistic_network_count = IntGauge::new("factorio_logistic_network_count", "Number of logistic networks").expect("valid logistic network count gauge");
        let total_logistic_requests = IntGauge::new("factorio_total_logistic_requests", "Total logistic requests").expect("valid logistic requests gauge");
        let total_logistic_supplies = IntGauge::new("factorio_total_logistic_supplies", "Total logistic supplies").expect("valid logistic supplies gauge");

        registry.register(Box::new(saves_parsed.clone())).expect("register saves counter");
        registry.register(Box::new(version_major.clone())).expect("register version major gauge");
        registry.register(Box::new(version_minor.clone())).expect("register version minor gauge");
        registry.register(Box::new(version_build.clone())).expect("register version build gauge");
        registry.register(Box::new(level_init_bytes.clone())).expect("register level-init bytes gauge");
        registry.register(Box::new(map_seed.clone())).expect("register map seed gauge");
        registry.register(Box::new(current_tick.clone())).expect("register tick gauge");
        registry.register(Box::new(surface_count.clone())).expect("register surface count gauge");
        registry.register(Box::new(surface_area_total.clone())).expect("register surface area gauge");
        registry.register(Box::new(force_count.clone())).expect("register force count gauge");
        registry.register(Box::new(force_space_platforms_total.clone())).expect("register space platforms gauge");
        registry.register(Box::new(flow_production_total.clone())).expect("register production total gauge");
        registry.register(Box::new(flow_consumption_total.clone())).expect("register consumption total gauge");
        registry.register(Box::new(flow_production_entries.clone())).expect("register production entries gauge");
        registry.register(Box::new(flow_consumption_entries.clone())).expect("register consumption entries gauge");
        registry.register(Box::new(electric_network_count.clone())).expect("register electric network count gauge");
        registry.register(Box::new(total_power_consumption.clone())).expect("register power consumption gauge");
        registry.register(Box::new(total_power_production.clone())).expect("register power production gauge");
        registry.register(Box::new(logistic_network_count.clone())).expect("register logistic network count gauge");
        registry.register(Box::new(total_logistic_requests.clone())).expect("register logistic requests gauge");
        let mods_total = IntGauge::new("factorio_mods_total", "Number of mods in the decoded mod table").expect("valid mods total gauge");
        let level_stream_size_bytes = IntGauge::new("factorio_level_stream_size_bytes", "Total inflated level stream size in bytes").expect("valid stream size gauge");
        let level_stream_chunks = IntGauge::new("factorio_level_stream_chunks", "Number of level.datN chunk members in the stream").expect("valid stream chunks gauge");
        registry.register(Box::new(total_logistic_supplies.clone())).expect("register logistic supplies gauge");
        registry.register(Box::new(mods_total.clone())).expect("register mods total gauge");
        registry.register(Box::new(level_stream_size_bytes.clone())).expect("register stream size gauge");
        registry.register(Box::new(level_stream_chunks.clone())).expect("register stream chunks gauge");

        Self {
            registry,
            saves_parsed,
            version_major,
            version_minor,
            version_build,
            level_init_bytes,
            map_seed,
            current_tick,
            surface_count,
            surface_area_total,
            force_count,
            force_space_platforms_total,
            flow_production_total,
            flow_consumption_total,
            flow_production_entries,
            flow_consumption_entries,
            electric_network_count,
            total_power_consumption,
            total_power_production,
            logistic_network_count,
            total_logistic_requests,
            total_logistic_supplies,
            mods_total,
            level_stream_size_bytes,
            level_stream_chunks,
        }
    }

    /// Renders the current state of `save_state` as Prometheus text.
    ///
    /// Gauges are updated from the parsed state on every call. The
    /// `factorio_saves_parsed_total` counter is incremented once per call.
    pub fn export_metrics(
        &self,
        save_state: &FactorioSaveState,
    ) -> Result<String, Box<dyn std::error::Error>> {
        self.saves_parsed.inc();

        // Version gauges: decoded sequentially from the raw level-init
        // prologue frame carried by the parsed state. On a decode failure the
        // gauges are left at their previous value rather than fabricated.
        if !save_state.level_init_data.is_empty() {
            let mut frame_offset = 0usize;
            if let Ok(frame) = parse_version_frame(&save_state.level_init_data, &mut frame_offset) {
                self.version_major.set(frame.major as i64);
                self.version_minor.set(frame.minor as i64);
                self.version_build.set(frame.build as i64);
            }
        }
        self.level_init_bytes.set(save_state.level_init_data.len() as i64);

        if let Some(seed) = save_state.map_seed {
            self.map_seed.set(seed as i64);
        }
        if let Some(tick) = save_state.tick {
            self.current_tick.set(tick as i64);
        }

        self.surface_count.set(save_state.surfaces.len() as i64);
        let area_total: u64 = save_state
            .surfaces
            .iter()
            .map(|s| u64::from(s.width) * u64::from(s.height))
            .sum();
        self.surface_area_total.set(area_total as i64);

        self.force_count.set(save_state.forces.len() as i64);
        let platforms: i64 = save_state
            .forces
            .iter()
            .map(|f| f.space_platforms.len() as i64)
            .sum();
        self.force_space_platforms_total.set(platforms);

        let (flow_prod_total, flow_cons_total, flow_prod_entries, flow_cons_entries) =
            match &save_state.flow_statistics {
                Some(stats) => (
                    stats.production.iter().map(|e| e.amount).sum::<f64>(),
                    stats.consumption.iter().map(|e| e.amount).sum::<f64>(),
                    stats.production.len() as i64,
                    stats.consumption.len() as i64,
                ),
                None => (0.0, 0.0, 0, 0),
            };
        self.flow_production_total.set(flow_prod_total);
        self.flow_consumption_total.set(flow_cons_total);
        self.flow_production_entries.set(flow_prod_entries);
        self.flow_consumption_entries.set(flow_cons_entries);

        self.electric_network_count
            .set(save_state.electric_networks.len() as i64);
        let power_consumption: f64 = save_state.electric_networks.iter().map(|n| n.power_consumption).sum();
        let power_production: f64 = save_state.electric_networks.iter().map(|n| n.power_production).sum();
        self.total_power_consumption.set(power_consumption);
        self.total_power_production.set(power_production);

        self.logistic_network_count.set(save_state.logistic_networks.len() as i64);
        let requests: u64 = save_state.logistic_networks.iter().map(|n| n.request_count).sum();
        let supplies: u64 = save_state.logistic_networks.iter().map(|n| n.supply_count).sum();
        self.total_logistic_requests.set(requests as i64);
        self.total_logistic_supplies.set(supplies as i64);

        // Real parsed metadata: the mod table decoded from the stream and
        // the stream's own byte/chunk counts.
        if let Some(ref content) = save_state.level_dat_content {
            self.mods_total.set(content.mods.len() as i64);
        }
        if let Some(size) = save_state.level_stream_size {
            self.level_stream_size_bytes.set(size as i64);
        }
        if let Some(chunks) = save_state.level_stream_chunks {
            self.level_stream_chunks.set(chunks as i64);
        }

        let families = self.registry.gather();
        let encoder = TextEncoder::new();
        let mut buffer = Vec::new();
        encoder.encode(&families, &mut buffer)?;
        Ok(String::from_utf8(buffer)?)
    }
}



impl Default for FactorioMetricsCollector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path() -> &'static str {
        "../../fixtures/factorio-save.zip"
    }

    fn fixture_present() -> bool {
        std::path::Path::new(fixture_path()).exists()
    }

    #[test]
    fn test_version_frame_truncation_8_bytes() {
        let data = [0x02, 0x00, 0x01, 0x00, 0x18, 0x00, 0x01, 0x00];
        let mut offset = 0usize;
        let result = parse_version_frame(&data, &mut offset);
        assert!(matches!(result, Err(VersionFrameError::Truncated(0))));
        assert_eq!(offset, 0);
    }

    #[test]
    fn test_version_frame_truncation_empty() {
        let data: &[u8] = &[];
        let mut offset = 0usize;
        let result = parse_version_frame(&data, &mut offset);
        assert!(matches!(result, Err(VersionFrameError::Truncated(0))));
    }

    #[test]
    fn test_version_frame_cursor_advances() {
        let mut data = Vec::new();
        data.extend_from_slice(&[0x02, 0x00, 0x01, 0x00, 0x11, 0x00, 0x00, 0x00, 0x00, 0x00]);
        data.extend_from_slice(&[0x42; 8]);
        let mut offset = 0usize;
        let frame = parse_version_frame(&data, &mut offset).unwrap();
        assert_eq!((frame.major, frame.minor, frame.build, frame.flags), (2, 1, 0x11, 0));
        assert_eq!(offset, VERSION_FRAME_LEN);
    }

    #[test]
    fn test_version_frame_zero_major_rejected() {
        let data = [0x00, 0x00, 0x01, 0x00, 0x11, 0x00, 0x01, 0x00, 0x00, 0x00];
        let mut offset = 0usize;
        let result = parse_version_frame(&data, &mut offset);
        assert!(matches!(result, Err(VersionFrameError::InvalidVersion)));
    }

    #[test]
    fn test_export_metrics_fixture() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let state = factorio_parser::FactorioParser::parse(fixture_path()).unwrap();
        let collector = FactorioMetricsCollector::new();
        let text = collector.export_metrics(&state).unwrap();

        // Real non-zero metrics from the parsed fixture state.
        assert!(text.contains("factorio_saves_parsed_total 1"), "saves counter missing: {text}");
        assert!(text.contains("factorio_version_major 2"), "version major missing: {text}");
        assert!(text.contains("factorio_version_minor 1"), "version minor missing: {text}");
        assert!(text.contains("factorio_version_build 17"), "version build missing: {text}");
        assert!(
            text.contains(&format!("factorio_level_init_bytes {}", state.level_init_data.len())),
            "level-init bytes gauge missing: {text}"
        );
        assert!(state.level_init_data.len() > 0);

        // Structural metric families exist and render with honest values.
        assert!(text.contains("factorio_surface_count"), "surface count missing: {text}");
        assert!(text.contains("factorio_force_count"), "force count missing: {text}");
        assert!(text.contains("factorio_flow_production_entries"), "flow production entries missing: {text}");
        assert!(text.contains("factorio_flow_consumption_entries"), "flow consumption entries missing: {text}");
        assert!(text.contains("factorio_electric_network_count"), "electric network count missing: {text}");
        assert!(text.contains("factorio_logistic_network_count"), "logistic network count missing: {text}");
        assert!(text.contains("factorio_total_logistic_requests"), "logistic requests missing: {text}");
        assert!(text.contains("factorio_total_logistic_supplies"), "logistic supplies missing: {text}");

        // Real parsed metadata rendered from the full-stream parse.
        assert!(text.contains("factorio_mods_total 17"), "mods gauge missing: {text}");
        assert!(text.contains("factorio_level_stream_chunks 393"), "stream chunks gauge missing: {text}");
        assert!(text.contains("factorio_level_stream_size_bytes"), "stream size gauge missing: {text}");
    }

    #[test]
    fn test_export_metrics_mutation() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let state = factorio_parser::FactorioParser::parse(fixture_path()).unwrap();

        // Flip one byte of the raw level-init prologue: the version frame
        // must change output (different parsed build/major) or fail.
        let mut mutated_state = factorio_parser::FactorioParser::parse(fixture_path()).unwrap();
        let frame_start = 0usize;
        assert!(mutated_state.level_init_data.len() > frame_start + 1);
        mutated_state.level_init_data[frame_start] ^= 0x0f;

        let mut original_frame_offset = 0usize;
        let frame_original = parse_version_frame(&state.level_init_data, &mut original_frame_offset).unwrap();
        let mut mutated_frame_offset = 0usize;
        let frame_mutated = parse_version_frame(&mutated_state.level_init_data, &mut mutated_frame_offset).unwrap();
        assert_ne!(frame_original, frame_mutated);

        // The rendered Prometheus text must differ between the two states.
        let collector = FactorioMetricsCollector::new();
        let text_original = collector.export_metrics(&state).unwrap();
        let collector2 = FactorioMetricsCollector::new();
        let text_mutated = collector2.export_metrics(&mutated_state).unwrap();
        assert_ne!(text_original, text_mutated);
    }

    #[test]
    fn test_export_metrics_empty_state() {
        // An empty state must still render honestly (all gauges 0, counter 1).
        let state = FactorioSaveState::new();
        let collector = FactorioMetricsCollector::new();
        let text = collector.export_metrics(&state).unwrap();
        assert!(text.contains("factorio_saves_parsed_total 1"));
        assert!(text.contains("factorio_surface_count 0"));
        assert!(text.contains("factorio_force_count 0"));
        assert!(text.contains("factorio_electric_network_count 0"));
        assert!(text.contains("factorio_logistic_network_count 0"));
        assert!(text.contains("factorio_flow_production_entries 0"));
    }

    #[test]
    fn test_export_metrics_twice_increments_counter() {
        let state = FactorioSaveState::new();
        let collector = FactorioMetricsCollector::new();
        let _ = collector.export_metrics(&state).unwrap();
        let text = collector.export_metrics(&state).unwrap();
        assert!(text.contains("factorio_saves_parsed_total 2"));
    }
}
