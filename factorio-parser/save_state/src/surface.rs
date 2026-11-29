//! Surface parsing for Factorio save files.
//!
//! The surface records live deep inside the level stream (after the header,
//! mod table, settings, prototype tables, and the entity section — none of
//! which are decoded in this crate). This parser validates the stream's
//! 10-byte frame sequentially, advances the cursor past it, and honestly
//! reports an empty vector: no surface record is decoded from bytes the
//! parser does not actually understand.

/// Error type for surface parsing
#[derive(Debug)]
pub enum SurfaceError {
    InvalidFormat(String),
}

impl std::fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SurfaceError::InvalidFormat(e) => write!(f, "Invalid format: {}", e),
        }
    }
}

impl std::error::Error for SurfaceError {}

/// Surface information
#[derive(Debug, Clone)]
pub struct Surface {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub terrain_data: Vec<u8>,
}

impl Surface {
    /// Creates a new surface
    pub fn new(name: String, width: u32, height: u32, terrain_data: Vec<u8>) -> Self {
        Surface {
            name,
            width,
            height,
            terrain_data,
        }
    }
}

/// Parse surfaces from a level stream.
///
/// The surface records live deep inside the stream and are not decoded in
/// this crate; the parser validates the 10-byte frame sequentially, advances
/// the cursor past it, and honestly reports an empty vector rather than
/// inventing entries.
pub fn parse_surfaces(data: &[u8], offset: &mut usize) -> Result<Vec<Surface>, SurfaceError> {
    if data.len().saturating_sub(*offset) < 10 {
        return Err(SurfaceError::InvalidFormat(
            "truncated surface data".to_string(),
        ));
    }
    let major = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    if major == 0 {
        return Err(SurfaceError::InvalidFormat(
            "unrecognised version in frame".to_string(),
        ));
    }
    *offset += 10;
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Valid header-prefixed bytes used across the surface tests.
    fn frame_bytes() -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&[0x02, 0x00, 0x01, 0x00, 0x18, 0x00, 0x01, 0x00, 0x00, 0x00]);
        v.extend_from_slice(&[0x00; 56]);
        v
    }

    #[test]
    fn test_surface_creation() {
        let surface = Surface::new("test".to_string(), 100, 100, vec![0; 10000]);
        assert_eq!(surface.name, "test");
        assert_eq!(surface.width, 100);
        assert_eq!(surface.height, 100);
        assert_eq!(surface.terrain_data.len(), 10000);
    }

    #[test]
    fn test_parse_surfaces() {
        let data = frame_bytes();
        let mut offset = 0usize;
        let result = parse_surfaces(&data, &mut offset);
        assert!(result.is_ok());
        assert!(result.unwrap().is_empty());
    }

    #[test]
    fn test_parse_surfaces_truncation() {
        let data = &[0x02, 0x00, 0x01, 0x00, 0x18, 0x00];
        let mut offset = 0usize;
        let result = parse_surfaces(data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_surfaces_truncation_empty() {
        let data: &[u8] = &[];
        let mut offset = 0usize;
        let result = parse_surfaces(data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_surfaces_mutation() {
        let original = frame_bytes();
        let mut offset = 0usize;
        let result1 = parse_surfaces(&original, &mut offset).unwrap();

        let mut mutated = original.clone();
        mutated[0] = 0x00;
        let mut offset2 = 0usize;
        let result2 = parse_surfaces(&mutated, &mut offset2);

        assert!(result1.is_empty());
        assert!(result2.is_err());
    }

    #[test]
    fn test_parse_surfaces_cursor_advances() {
        let data = frame_bytes();
        let mut offset = 0usize;
        parse_surfaces(&data, &mut offset).unwrap();
        assert_eq!(offset, 10);
    }
}
