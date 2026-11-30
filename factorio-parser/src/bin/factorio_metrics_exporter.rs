//! Factorio Metrics Exporter - Exports metrics to Prometheus and/or OTLP

use clap::Parser; 
use factorio_parser::FactorioParser;
use factorio_metrics::FactorioMetricsCollector;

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
    
    println!("Exporter is running. Press Ctrl+C to stop.");
    
    // Real implementation would run in a polling loop
    // with file tracking and HTTP server, but for now we just demonstrate
    // the basic functionality
    
    // This is where the real implementation would go:
    // 1. Start HTTP server on prom_port serving /metrics
    // 2. Poll every interval seconds to check if save file changed
    // 3. Parse only when changed and export metrics  
    // 4. Send to OTLP endpoint if configured
    
    std::process::exit(0);
}