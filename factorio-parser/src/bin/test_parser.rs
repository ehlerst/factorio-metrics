//! Test binary for Factorio parser functionality

use factorio_parser::FactorioParser;
use std::process;

fn main() {
    println!("Testing Factorio Save File Parser");
    println!("=================================");
    
    // Test parsing the fixture
    match FactorioParser::parse("../fixtures/factorio-save.zip") {
        Ok(save_state) => {
            println!("✓ Successfully parsed save file!");
            println!("✓ Level init data size: {} bytes", save_state.level_init_data.len());
            println!("✓ Save state parsed successfully");
        }
        Err(e) => {
            eprintln!("✗ Error parsing save file: {}", e);
            process::exit(1);
        }
    }
    
    println!("✓ All tests passed!");
}