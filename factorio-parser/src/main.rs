//! Main entry point for Factorio save file parser

use factorio_parser::FactorioParser;
use std::process;

fn main() {
    println!("Factorio Save File Parser");
    println!("========================");
    
    // Try to parse the test fixture
    match FactorioParser::parse("../fixtures/factorio-save.zip") {
        Ok(save_state) => {
            println!("Successfully parsed save file!");
            println!("Level init data size: {} bytes", save_state.level_init_data.len());
            // In a real implementation, we would parse more details here
        }
        Err(e) => {
            eprintln!("Error parsing save file: {}", e);
            process::exit(1);
        }
    }
}