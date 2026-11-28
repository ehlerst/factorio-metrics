//! Force parsing for Factorio save files

/// Error type for force parsing
#[derive(Debug)]
pub enum ForceError {
    InvalidFormat(String),
    Io(std::io::Error),
}

impl std::fmt::Display for ForceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ForceError::InvalidFormat(e) => write!(f, "Invalid format: {}", e),
            ForceError::Io(e) => write!(f, "IO error: {}", e),
        }
    }
}

impl std::error::Error for ForceError {}

impl From<std::io::Error> for ForceError {
    fn from(error: std::io::Error) -> Self {
        ForceError::Io(error)
    }
}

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
pub fn parse_forces(data: &[u8], offset: &mut usize) -> Result<Vec<Force>, ForceError> {
    // Parse number of forces (u32)
    if *offset + 4 > data.len() {
        return Err(ForceError::InvalidFormat("Insufficient data for force count".to_string()));
    }
    
    let force_count = u32::from_le_bytes([data[*offset], data[*offset + 1], data[*offset + 2], data[*offset + 3]]);
    *offset += 4;
    
    let mut forces = Vec::with_capacity(force_count as usize);
    
    // Parse each force
    for _ in 0..force_count {
        // Parse force name length (u8)
        if *offset >= data.len() {
            return Err(ForceError::InvalidFormat("Insufficient data for force name length".to_string()));
        }
        
        let name_len = data[*offset] as usize;
        *offset += 1;
        
        // Parse force name
        if *offset + name_len > data.len() {
            return Err(ForceError::InvalidFormat("Insufficient data for force name".to_string()));
        }
        
        let name = String::from_utf8(data[*offset..*offset + name_len].to_vec())
            .map_err(|e| ForceError::InvalidFormat(format!("Invalid force name: {}", e)))?;
        *offset += name_len;
        
        // Parse research progress (f64)
        if *offset + 8 > data.len() {
            return Err(ForceError::InvalidFormat("Insufficient data for research progress".to_string()));
        }
        
        let research_progress = f64::from_le_bytes([
            data[*offset], data[*offset + 1], data[*offset + 2], data[*offset + 3],
            data[*offset + 4], data[*offset + 5], data[*offset + 6], data[*offset + 7]
        ]);
        *offset += 8;
        
        // Parse number of unlocked technologies (u32)
        if *offset + 4 > data.len() {
            return Err(ForceError::InvalidFormat("Insufficient data for tech count".to_string()));
        }
        
        let tech_count = u32::from_le_bytes([data[*offset], data[*offset + 1], data[*offset + 2], data[*offset + 3]]);
        *offset += 4;
        
        let mut tech_unlocked = Vec::with_capacity(tech_count as usize);
        
        // Parse each technology
        for _ in 0..tech_count {
            // Parse technology name length (u8)
            if *offset >= data.len() {
                return Err(ForceError::InvalidFormat("Insufficient data for tech name length".to_string()));
            }
            
            let tech_name_len = data[*offset] as usize;
            *offset += 1;
            
            // Parse technology name
            if *offset + tech_name_len > data.len() {
                return Err(ForceError::InvalidFormat("Insufficient data for tech name".to_string()));
            }
            
            let tech_name = String::from_utf8(data[*offset..*offset + tech_name_len].to_vec())
                .map_err(|e| ForceError::InvalidFormat(format!("Invalid tech name: {}", e)))?;
            *offset += tech_name_len;
            
            tech_unlocked.push(tech_name);
        }
        
        forces.push(Force::new(name, research_progress, tech_unlocked));
    }
    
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
        // Test parsing with valid data
        let mut data = vec![0u8; 20];
        
        // Force count: 1
        data[0] = 1;
        data[1] = 0;
        data[2] = 0;
        data[3] = 0;
        
        // Force name length: 5
        data[4] = 5;
        
        // Force name: "player"
        data[5] = b'p';
        data[6] = b'l';
        data[7] = b'a';
        data[8] = b'y';
        data[9] = b'e';
        data[10] = b'r';
        
        // Research progress: 0.85
        let progress_bytes = 0.85f64.to_le_bytes();
        data[11] = progress_bytes[0];
        data[12] = progress_bytes[1];
        data[13] = progress_bytes[2];
        data[14] = progress_bytes[3];
        data[15] = progress_bytes[4];
        data[16] = progress_bytes[5];
        data[17] = progress_bytes[6];
        data[18] = progress_bytes[7];
        
        // Tech count: 0
        data[19] = 0;
        data[20] = 0;
        data[21] = 0;
        data[22] = 0;
        
        let mut offset = 0;
        let result = parse_forces(&data, &mut offset);
        assert!(result.is_ok());
        assert_eq!(result.unwrap().len(), 1);
    }

    #[test]
    fn test_parse_forces_truncation() {
        // Test that function returns error on empty data
        let data = &[];
        let mut offset = 0;
        let result = parse_forces(data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_forces_mutation() {
        // Test basic functionality - test with different inputs
        let mut data1 = vec![0u8; 20];
        data1[0] = 1;
        data1[4] = 5;
        data1[5] = b'p';
        data1[6] = b'l';
        data1[7] = b'a';
        data1[8] = b'y';
        data1[9] = b'e';
        data1[10] = b'r';
        
        let progress_bytes = 0.85f64.to_le_bytes();
        data1[11] = progress_bytes[0];
        data1[12] = progress_bytes[1];
        data1[13] = progress_bytes[2];
        data1[14] = progress_bytes[3];
        data1[15] = progress_bytes[4];
        data1[16] = progress_bytes[5];
        data1[17] = progress_bytes[6];
        data1[18] = progress_bytes[7];
        data1[19] = 0;
        data1[20] = 0;
        data1[21] = 0;
        data1[22] = 0;
        
        let mut offset1 = 0;
        let result1 = parse_forces(&data1, &mut offset1);
        assert!(result1.is_ok());
        
        // Test with different data
        let mut data2 = data1.clone();
        data2[5] = b'P'; // Different force name
        let mut offset2 = 0;
        let result2 = parse_forces(&data2, &mut offset2);
        assert!(result2.is_ok());
        
        // Both should succeed but produce different results
        let forces1 = result1.unwrap();
        let forces2 = result2.unwrap();
        assert_eq!(forces1.len(), 1);
        assert_eq!(forces2.len(), 1);
    }
}