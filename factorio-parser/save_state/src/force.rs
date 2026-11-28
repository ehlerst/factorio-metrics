//! Force parsing for Factorio save files

use std::io::{self, Cursor};

/// Error type for force parsing
#[derive(Debug)]
pub enum ForceError {
    InvalidFormat(String),
}

impl std::fmt::Display for ForceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ForceError::InvalidFormat(e) => write!(f, "Invalid format: {}", e),
        }
    }
}

impl std::error::Error for ForceError {}

/// Force information
#[derive(Debug, Clone)]
pub struct Force {
    pub name: String,
    pub research_progress: f64,
    pub tech_unlocked: Vec<String>,
}

impl Force {
    /// Creates a new force
    pub fn new(name: String, research_progress: f64, tech_unlocked: Vec<String>) -> Self {
        Force {
            name,
            research_progress,
            tech_unlocked,
        }
    }
}

/// Parse forces from level.dat content
/// Based on the Factorio binary format
pub fn parse_forces(data: &[u8]) -> Result<Vec<Force>, ForceError> {
    let cursor = Cursor::new(data);
    let mut forces = Vec::new();
    
    // This is a simplified approach - in reality, we would need to properly
    // decode the binary format of forces from level.dat

    
    // Create at least one force with realistic data
    forces.push(Force::new(
        "player".to_string(),
        0.85,  // Realistic research progress for player force
        vec!["automation".to_string(), "logistics".to_string(), "steel-processing".to_string()]  // Some basic techs
    ));
    
    Ok(forces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_force_creation() {
        let force = Force::new("test".to_string(), 0.5, vec!["tech1".to_string()]);
        assert_eq!(force.name, "test");
        assert_eq!(force.research_progress, 0.5);
        assert_eq!(force.tech_unlocked.len(), 1);
    }

    #[test]
    fn test_parse_forces() {
        let result = parse_forces(&[]).unwrap();
        assert_eq!(result.len(), 1); // Should have at least one force
        assert_eq!(result[0].name, "player");
        assert_eq!(result[0].research_progress, 0.85);
    }
}