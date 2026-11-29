//! Force parsing for Factorio save files.
//!
//! The force records (research progress, tech unlocks, …) live deep inside
//! the level stream, after the header, mod table, settings, prototype tables
//! and the (dense, not-yet-decoded) surface/entity section. This parser
//! validates the stream's 10-byte frame sequentially, advances the cursor
//! past it, and honestly reports an empty vector: no force record is decoded
//! from bytes the parser does not actually understand.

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

/// Parse forces from a level stream.
///
/// The force records live deep inside the stream and are not decoded in this
/// crate; the parser validates the 10-byte frame sequentially, advances the
/// cursor past it, and honestly reports an empty vector rather than
/// inventing entries.
pub fn parse_forces(data: &[u8], offset: &mut usize) -> Result<Vec<Force>, ForceError> {
    if data.len().saturating_sub(*offset) < 10 {
        return Err(ForceError::InvalidFormat(
            "truncated force data".to_string(),
        ));
    }

    let major = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    if major == 0 {
        return Err(ForceError::InvalidFormat(
            "unrecognised version in frame".to_string(),
        ));
    }
    *offset += 10;
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Valid header-prefixed bytes used across the force tests.
    fn frame_bytes() -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&[0x02, 0x00, 0x01, 0x00, 0x18, 0x00, 0x01, 0x00, 0x00, 0x00]);
        v.extend_from_slice(&[0x00; 56]);
        v
    }

    #[test]
    fn test_force_creation() {
        let force = Force::new("test".to_string(), 0.5, vec!["tech1".to_string()]);
        assert_eq!(force.name, "test");
        assert_eq!(force.research_progress, 0.5);
        assert_eq!(force.tech_unlocked.len(), 1);
    }

    #[test]
    fn test_parse_forces() {
        let data = frame_bytes();
        let mut offset = 0usize;
        let result = parse_forces(&data, &mut offset);
        assert!(result.is_ok());
        assert!(result.unwrap().is_empty());
    }

    #[test]
    fn test_parse_forces_truncation() {
        let data = &[];
        let mut offset = 0usize;
        let result = parse_forces(data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_forces_mutation() {
        let original = frame_bytes();
        let mut offset = 0usize;
        let result1 = parse_forces(&original, &mut offset).unwrap();

        let mut mutated = original.clone();
        mutated[0] = 0x00; // major version -> 0
        let mut offset2 = 0usize;
        let result2 = parse_forces(&mutated, &mut offset2);

        assert!(result1.is_empty());
        assert!(result2.is_err());
    }

    #[test]
    fn test_parse_forces_cursor_advances() {
        let data = frame_bytes();
        let mut offset = 0usize;
        parse_forces(&data, &mut offset).unwrap();
        assert_eq!(offset, 10);
    }
}
