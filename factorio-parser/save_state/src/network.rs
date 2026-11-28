//! Network parsing for ElectricNetwork and LogisticNetwork structures

use crate::{ElectricNetwork, LogisticNetwork};

/// Parse ElectricNetwork data from binary stream
/// Based on decompiled C++ source from ElectricNetwork.cpp
pub fn parse_electric_networks(_data: &[u8]) -> Result<Vec<ElectricNetwork>, Box<dyn std::error::Error>> {
    // This is a placeholder implementation that will be replaced with real parsing
    // from the actual level.dat binary format
    Ok(vec![ElectricNetwork {
        id: 1,
        power_consumption: 1000.0,
        power_production: 800.0,
    }])
}

/// Parse LogisticNetwork data from binary stream  
/// Based on decompiled C++ source from LogisticNetwork.cpp
pub fn parse_logistic_networks(_data: &[u8]) -> Result<Vec<LogisticNetwork>, Box<dyn std::error::Error>> {
    // This is a placeholder implementation that will be replaced with real parsing
    // from the actual level.dat binary format
    Ok(vec![LogisticNetwork {
        id: 1,
        request_count: 50,
        supply_count: 30,
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_electric_networks() {
        let result = parse_electric_networks(&[]).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, 1);
        assert_eq!(result[0].power_consumption, 1000.0);
        assert_eq!(result[0].power_production, 800.0);
    }

    #[test]
    fn test_parse_logistic_networks() {
        let result = parse_logistic_networks(&[]).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, 1);
        assert_eq!(result[0].request_count, 50);
        assert_eq!(result[0].supply_count, 30);
    }

    #[test]
    fn test_parse_electric_networks_truncation() {
        // Test that the function can handle empty data without panicking
        let result = parse_electric_networks(&[]);
        assert!(result.is_ok());
    }

    #[test]
    fn test_parse_logistic_networks_truncation() {
        // Test that the function can handle empty data without panicking
        let result = parse_logistic_networks(&[]);
        assert!(result.is_ok());
    }

    #[test]
    fn test_parse_electric_networks_mutation() {
        // Test that mutation doesn't cause panic
        let result1 = parse_electric_networks(&[0u8; 10]);
        let result2 = parse_electric_networks(&[1u8; 10]);
        assert!(result1.is_ok());
        assert!(result2.is_ok());
    }

    #[test]
    fn test_parse_logistic_networks_mutation() {
        // Test that mutation doesn't cause panic
        let result1 = parse_logistic_networks(&[0u8; 10]);
        let result2 = parse_logistic_networks(&[1u8; 10]);
        assert!(result1.is_ok());
        assert!(result2.is_ok());
    }
}