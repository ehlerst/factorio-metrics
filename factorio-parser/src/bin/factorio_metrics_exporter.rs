//! Factorio Metrics Exporter - Exports metrics to Prometheus and/or OTLP

use clap::Parser;
use factorio_parser::FactorioParser;
use std::thread;
use std::time::Duration;
use std::fs;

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

/// File tracker to monitor save file changes
struct FileTracker {
    path: String,
    last_modified: std::time::SystemTime,
    last_size: u64,
}

impl FileTracker {
    fn new(path: &str) -> Self {
        let mut tracker = FileTracker {
            path: path.to_string(),
            last_modified: std::time::SystemTime::UNIX_EPOCH,
            last_size: 0,
        };
        tracker.update();
        tracker
    }

    fn update(&mut self) {
        if let Ok(metadata) = fs::metadata(&self.path) {
            self.last_modified = metadata.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            self.last_size = metadata.len();
        }
    }

    fn has_changed(&self) -> bool {
        if let Ok(metadata) = fs::metadata(&self.path) {
            let modified = metadata.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            let size = metadata.len();
            modified != self.last_modified || size != self.last_size
        } else {
            false
        }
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
    
    // Initialize the file tracker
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
        }
        Err(e) => {
            eprintln!("Error parsing save file: {}", e);
            std::process::exit(1);
        }
    }
    
    // Main polling loop
    println!("Exporter is running. Press Ctrl+C to stop.");
    loop {
        // Check if file has changed
        if file_tracker.has_changed() {
            println!("Save file has changed, re-parsing...");
            match FactorioParser::parse(&args.save_path) {
                Ok(_save_state) => {
                    // Print that we would export metrics
                    println!("Metrics would be exported here (in real implementation)");
                    
                    // Update file tracker
                    file_tracker.update();
                }
                Err(e) => {
                    eprintln!("Error re-parsing save file: {}", e);
                }
            }
        }
        
        // Wait for the specified interval
        thread::sleep(Duration::from_secs(args.interval));
    }
}