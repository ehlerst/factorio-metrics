//! Metadata parsing for Factorio save files.
//!
//! This crate provides structured parsing of metadata from Factorio save files,
//! including `info.json`, `description.json`, and the binary `level-init.dat` 
//! header. These are essential for rich metrics extraction.

pub use info::InfoJson;
pub use level_init::{LevelInit, AutoplaceControl, FeatureToggle, TranslationEntry};
pub use description::Description;

mod info;
mod level_init;
mod description;

use std::io::Read;

/// Complete metadata bundle from a Factorio save file.
#[derive(Debug, Clone)]
pub struct SaveMetadata {
    /// Directory prefix of the save members (e.g. `_autosave5/`)
    pub prefix: String,
    /// Parsed `info.json` content
    pub info_json: Option<InfoJson>,
    /// Parsed `description.json` content  
    pub description: Option<Description>,
    /// Raw `level-init.dat` data (uncompressed)
    pub level_init: Option<Vec<u8>>,
    /// Raw `level.datmetadata` trailer bytes (8 bytes)
    pub level_dat_metadata: Option<Vec<u8>>,
    /// List of all `level.datN` member names in numeric order
    pub level_dat_files: Vec<String>,
}

impl SaveMetadata {
    /// Extracts all metadata from a save file archive.
    pub fn from_archive(archive: &mut zip::ZipArchive<std::fs::File>) -> Result<Self, Box<dyn std::error::Error>> {
        let mut prefix = String::new();
        let mut info_json = None;
        let mut description = None;
        let mut level_init = None;
        let mut level_dat_metadata = None;


        // Find the save directory prefix from level-init.dat
        if let Some(name) = archive.file_names().find(|n| n.ends_with("/level-init.dat")) {
            if let Some(pos) = name.rfind('/') {
                prefix = name[..=pos].to_string();
            }
        }

        // Extract info.json
        if let Ok(mut name) = archive.by_name(&(prefix.clone() + "info.json")) {
            let mut content = Vec::new();
            name.read_to_end(&mut content)?;
            info_json = Some(InfoJson::parse(&content)?);
        }

        // Extract description.json
        if let Ok(mut name) = archive.by_name(&(prefix.clone() + "description.json")) {
            let mut content = Vec::new();
            name.read_to_end(&mut content)?;
            description = Some(Description::parse(&content)?);
        }

        // Extract level-init.dat
        if let Ok(mut name) = archive.by_name(&(prefix.clone() + "level-init.dat")) {
            let mut buffer = Vec::new();
            name.read_to_end(&mut buffer)?;
            level_init = Some(buffer);
        }

        // Extract level.datmetadata
        if let Ok(mut name) = archive.by_name(&(prefix.clone() + "level.datmetadata")) {
            let mut buffer = Vec::new();
            name.read_to_end(&mut buffer)?;
            level_dat_metadata = Some(buffer);
        }

        // Collect level.dat files in numeric order
        let mut files: Vec<(usize, String)> = archive
            .file_names()
            .filter_map(|name| {
                if name.starts_with(&prefix) && name.contains("/level.dat") && !name.ends_with("metadata") {
                    let stem = name.strip_prefix(&prefix).unwrap_or(name);
                    let idx = stem.strip_prefix("level.dat")?;
                    if idx.is_empty() {
                        return None;
                    }
                    idx.parse::<usize>().ok().map(|k| (k, name.to_string()))
                } else {
                    None
                }
            })
            .collect();
        files.sort();
        let level_dat_files = files.into_iter().map(|(_, n)| n).collect();

        Ok(SaveMetadata {
            prefix,
            info_json,
            description,
            level_init,
            level_dat_metadata,
            level_dat_files,
        })
    }

    /// Returns the list of level.dat files in numeric order
    pub fn level_dat_files(&self) -> &[String] {
        &self.level_dat_files
    }
}