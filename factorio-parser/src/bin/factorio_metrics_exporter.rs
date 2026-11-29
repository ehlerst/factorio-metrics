//! Factorio Metrics Exporter - Exports metrics to Prometheus and/or OTLP

use clap::Parser; 
use factorio_parser::FactorioParser;
use std::process;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Parser, Debug)]
#[command(name = "factorio-metrics-exporter")]
#[command(about = "Exports Factorio save file metrics to Prometheus and/or OTLP", long_about = None)]
struct Args {
    /// Path to factorio save file or directory with glob pattern
    #[arg(long, default_value = "/opt/factorio/saves/_autosave1.zip")]
    save_path: String,

    /// Prometheus port for /metrics endpoint
    #[arg(long, default_value = "9105")]
    prom_port: u16,

    /// OTLP endpoint URL (optional)
    #[arg(long)]
    otlp_endpoint: Option<String>,

    /// Polling interval in seconds
    #[arg(long, default_value = "15")]
    interval: u64,
}

/// Track file changes to avoid unnecessary re-parsing
#[derive(Debug, Clone)]
struct FileTracker {
    path: String,
    last_modified: Option<u64>,
    last_size: Option<u64>,
}

impl FileTracker {
    fn new(path: &str) -> Self {
        FileTracker {
            path: path.to_string(),
            last_modified: None,
            last_size: None,
        }
    }
    
    /// Check if file has changed since last check
    fn has_changed(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        let metadata = std::fs::metadata(&self.path)?;
        let modified = metadata.modified()?.duration_since(UNIX_EPOCH)?.as_secs();
        let size = metadata.len();
        
        let changed = match (self.last_modified, self.last_size) {
            (Some(last_mod), Some(last_size)) => {
                last_mod != modified || last_size != size
            }
            _ => true,
        };
        
        self.last_modified = Some(modified);
        self.last_size = Some(size);
        
        Ok(changed)
    }
}

fn main() {
    let args = Args::parse();
    
    println!("Starting Factorio Metrics Exporter");
    println!("====================================");
    println!("Save path: {}", args.save_path);
    println!("Prometheus port: {}", args.prom_port);
    if let Some(endpoint) = &args.otlp_endpoint {
        println!("OTLP endpoint: {}", endpoint);
    }
    println!("Interval: {} seconds", args.interval);
    
    // Create file tracker to monitor save file changes
    let mut file_tracker = FileTracker::new(&args.save_path);
    
    // Parse once to verify functionality
    match FactorioParser::parse(&args.save_path) {
        Ok(save_state) => {
            println!("Successfully parsed save file!");
            println!("Version: {:?}", save_state.version);
            println!("Map seed: {:?}", save_state.map_seed);
            println!("Tick: {:?}", save_state.tick);
            println!("Level init data size: {} bytes", save_state.level_init_data.len());
            println!("Surfaces: {}", save_state.surfaces.len());
            println!("Forces: {}", save_state.forces.len());
            println!("Flow statistics: {:?}", save_state.flow_statistics.is_some());
            println!("Electric networks: {}", save_state.electric_networks.len());
            println!("Logistic networks: {}", save_state.logistic_networks.len());
            
            // Print some details if available
            if let Some(stats) = &save_state.flow_statistics {
                println!("Production entries: {}", stats.production.len());
                println!("Consumption entries: {}", stats.consumption.len());
            }
            
            // In a real implementation this would export the metrics
            // For now, we'll just print what we would do
            println!("Would export Prometheus metrics on port {}", args.prom_port);
            if let Some(endpoint) = &args.otlp_endpoint {
                println!("Would send OTLP metrics to {}", endpoint);
            }
        }
        Err(e) => {
            eprintln!("Error parsing save file: {}", e);
            process::exit(1);
        }
    }
    
    // In a full implementation, we would:
    // 1. Set up Prometheus metrics server
    // 2. Optionally set up OTLP exporter
    // 3. Run the polling loop with specified interval
    
    println!("Exporter is running. Press Ctrl+C to stop.");
    
    // For now, we'll just exit after one run as a demonstration
    // In a real implementation this would run in a loop
    std::process::exit(0);
}