//! Test binary for parsing factorio saves and showing metrics

use factorio_parser::FactorioParser;
use std::process;

fn main() {
    println!("Factorio Save File Parser Test");
    println!("===============================");
    
    // Try to parse the test fixture
    match FactorioParser::parse("../fixtures/factorio-save.zip") {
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
                println!("Production entries: {}", stats.produced_entries());
                println!("Consumption entries: {}", stats.consumed_entries());
            }
        }
        Err(e) => {
            eprintln!("Error parsing save file: {}", e);
            process::exit(1);
        }
    }
}