//! Prometheus metrics exporter for Factorio save files

use prometheus::{IntGauge, TextEncoder, Encoder, IntCounter};
use factorio_save_state::FactorioSaveState;

/// Metrics collector for Factorio save data
pub struct FactorioMetricsCollector {
    /// Number of saves parsed
    saves_parsed: IntCounter,
    
    /// Game version gauge
    game_version: IntGauge,
    
    /// Map seed gauge
    map_seed: IntGauge,
    
    /// Current tick counter
    current_tick: IntGauge,
    
    /// Surface count gauge
    surface_count: IntGauge,
    
    /// Force count gauge
    force_count: IntGauge,
    
    /// Electric network count gauge
    electric_network_count: IntGauge,
    
    /// Logistic network count gauge
    logistic_network_count: IntGauge,
}

impl FactorioMetricsCollector {
    /// Creates a new metrics collector
    pub fn new() -> Self {
        // Create metrics with proper labels
        let saves_parsed = IntCounter::new("factorio_saves_parsed_total", "Total number of saves parsed").unwrap();
        let game_version = IntGauge::new("factorio_game_version", "Game version").unwrap();
        let map_seed = IntGauge::new("factorio_map_seed", "Map seed").unwrap();
        let current_tick = IntGauge::new("factorio_current_tick", "Current tick").unwrap();
        let surface_count = IntGauge::new("factorio_surface_count", "Number of surfaces").unwrap();
        let force_count = IntGauge::new("factorio_force_count", "Number of forces").unwrap();
        let electric_network_count = IntGauge::new("factorio_electric_network_count", "Number of electric networks").unwrap();
        let logistic_network_count = IntGauge::new("factorio_logistic_network_count", "Number of logistic networks").unwrap();
        
        Self {
            saves_parsed,
            game_version,
            map_seed,
            current_tick,
            surface_count,
            force_count,
            electric_network_count,
            logistic_network_count,
        }
    }

    /// Export metrics in Prometheus format
    pub fn export_metrics(&self, save_state: &FactorioSaveState) -> Result<String, Box<dyn std::error::Error>> {
        let encoder = TextEncoder::new();
        
        // Update metrics with actual data from the save state
        if let Some(_version) = &save_state.version {
            // For simplicity, we'll use a simple version gauge (would need more parsing)
            // In a real implementation this would be parsed properly
        }
        
        if let Some(map_seed) = save_state.map_seed {
            self.map_seed.set(map_seed as i64);
        }
        
        if let Some(tick) = save_state.tick {
            self.current_tick.set(tick as i64);
        }
        
        self.surface_count.set(save_state.surfaces.len() as i64);
        self.force_count.set(save_state.forces.len() as i64);
        self.electric_network_count.set(save_state.electric_networks.len() as i64);
        self.logistic_network_count.set(save_state.logistic_networks.len() as i64);
        
        // Collect all metrics
        let mut buffer = Vec::new();
        let families = prometheus::gather();
        encoder.encode(&families, &mut buffer)?;
        Ok(String::from_utf8(buffer)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metrics_collector_creation() {
        let _collector = FactorioMetricsCollector::new();
        assert!(true); // Just testing that it can be created
    }
}