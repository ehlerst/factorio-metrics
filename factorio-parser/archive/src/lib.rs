//! Archive reading functionality for Factorio save files.
//!
//! Factorio save ZIP members live under a save-name directory (e.g.
//! `_autosave5/level-init.dat`), so member lookup uses a suffix scan rather
//! than bare names.

use std::fs::File;
use std::io::Read;
use zip::ZipArchive;

/// Reads and parses a Factorio save file archive
pub struct FactorioArchive {
    /// The underlying ZIP archive
    archive: ZipArchive<File>,
    /// Directory prefix of the save members (e.g. `_autosave5/`), empty if none
    prefix: String,
}

impl FactorioArchive {
    /// Opens a Factorio save file from a path
    pub fn open<P: AsRef<std::path::Path>>(path: P) -> Result<Self, Box<dyn std::error::Error>> {
        let file = File::open(path)?;
        let archive = ZipArchive::new(file)?;
        // Detect the save-member directory from level-init.dat if present.
        let prefix = archive
            .file_names()
            .find(|n| n.ends_with("/level-init.dat"))
            .and_then(|n| n.rfind('/').map(|i| &n[..=i]))
            .unwrap_or("")
            .to_string();
        Ok(FactorioArchive { archive, prefix })
    }

    /// Directory prefix under which the save members live (`""` if at root).
    pub fn member_prefix(&self) -> &str {
        &self.prefix
    }

    /// Finds a member whose name ends with `/suffix` (or equals it).
    pub fn find_member(&self, suffix: &str) -> Result<String, Box<dyn std::error::Error>> {
        self.archive
            .file_names()
            .find(|n| n == &suffix || n.ends_with(&format!("/{}", suffix)))
            .map(|s| s.to_string())
            .ok_or_else(|| format!("{} not found in archive", suffix).into())
    }

    /// Gets the info.json content
    pub fn get_info_json(&mut self) -> Result<String, Box<dyn std::error::Error>> {
        // Note: The actual info.json in our test file seems to be just "null\n"
        // This may be a placeholder or deprecated field
        let name = self.find_member("info.json")?;
        let mut file = self.archive.by_name(&name)?;
        let mut content = String::new();
        file.read_to_string(&mut content)?;
        Ok(content)
    }

    /// Gets the level-init.dat content
    pub fn get_level_init_dat(&mut self) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let name = self.find_member("level-init.dat")?;
        let mut file = self.archive.by_name(&name)?;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;
        Ok(buffer)
    }

    /// Gets the script.dat content (Lua game-script state, ~2.9 MB here)
    pub fn get_script_dat(&mut self) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let name = self.find_member("script.dat")?;
        let mut file = self.archive.by_name(&name)?;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;
        Ok(buffer)
    }

    /// Gets the description.json content
    pub fn get_description_json(&mut self) -> Result<String, Box<dyn std::error::Error>> {
        let name = self.find_member("description.json")?;
        let mut file = self.archive.by_name(&name)?;
        let mut content = String::new();
        file.read_to_string(&mut content)?;
        Ok(content)
    }

    /// Gets the level.datmetadata content (8-byte trailer; see
    /// `factorio_stream::parse_level_dat_metadata`).
    pub fn get_level_dat_metadata(&mut self) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let name = self.find_member("level.datmetadata")?;
        let mut file = self.archive.by_name(&name)?;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;
        Ok(buffer)
    }

    /// Lists locale member paths (e.g. `_autosave5/locale/en/freeplay.cfg`).
    pub fn list_locale_files(&mut self) -> Vec<String> {
        self.archive
            .file_names()
            .filter(|n| n.contains("/locale/") && n.ends_with(".cfg"))
            .map(|s| s.to_string())
            .collect()
    }

    /// Lists the level.dat chunk members in **numeric** chunk order
    /// (`level.dat0`, `level.dat1`, … `level.dat392`). Excludes
    /// `level.datmetadata`.
    pub fn get_level_dat_files(&mut self) -> Vec<String> {
        let prefix = self.prefix.clone();
        let mut files: Vec<(usize, String)> = self
            .archive
            .file_names()
            .filter_map(|name| {
                let stem = name.strip_prefix(&prefix)?;
                let idx = stem.strip_prefix("level.dat")?;
                if idx.is_empty() {
                    return None; // excludes level.datmetadata
                }
                idx.parse::<usize>().ok().map(|k| (k, name.to_string()))
            })
            .collect();
        files.sort();
        files.into_iter().map(|(_, n)| n).collect()
    }

    /// Reads one member's raw (still-compressed-in-zip sense) bytes by name.
    pub fn read_member(&mut self, name: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut file = self.archive.by_name(name)?;
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)?;
        Ok(buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> &'static str {
        "../../fixtures/factorio-save.zip"
    }

    fn fixture_present() -> bool {
        std::path::Path::new(fixture()).exists()
    }

    #[test]
    fn test_archive_open() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let archive = FactorioArchive::open(fixture());
        assert!(archive.is_ok());
    }

    #[test]
    fn test_member_prefix_detected() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let mut a = FactorioArchive::open(fixture()).unwrap();
        assert_eq!(a.member_prefix(), "_autosave5/");
        assert_eq!(a.get_level_dat_files().len(), 393);
    }

    #[test]
    fn test_get_level_init_dat() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let mut archive = FactorioArchive::open(fixture()).unwrap();
        let data = archive.get_level_init_dat().unwrap();
        assert_eq!(data.len(), 735143);
        assert_eq!(
            &data[0..10],
            &[0x02, 0x00, 0x01, 0x00, 0x11, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn test_get_script_dat() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let mut archive = FactorioArchive::open(fixture()).unwrap();
        let data = archive.get_script_dat().unwrap();
        assert_eq!(data.len(), 2922181);
    }

    #[test]
    fn test_get_description_json() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let mut archive = FactorioArchive::open(fixture()).unwrap();
        let d = archive.get_description_json().unwrap();
        assert!(d.contains("\"is-main-game\": true"));
    }

    #[test]
    fn test_get_level_dat_metadata() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let mut archive = FactorioArchive::open(fixture()).unwrap();
        let md = archive.get_level_dat_metadata().unwrap();
        assert_eq!(md.len(), 8);
        assert_eq!(md[0], 0x2c);
    }

    #[test]
    fn test_list_locale_files() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let mut archive = FactorioArchive::open(fixture()).unwrap();
        assert_eq!(archive.list_locale_files().len(), 48);
    }

    #[test]
    fn test_level_dat_files_numeric_order() {
        if !fixture_present() {
            eprintln!("fixture missing; skipping");
            return;
        }
        let mut archive = FactorioArchive::open(fixture()).unwrap();
        let files = archive.get_level_dat_files();
        assert_eq!(files[0], "_autosave5/level.dat0");
        assert_eq!(files[1], "_autosave5/level.dat1");
        assert_eq!(files[10], "_autosave5/level.dat10");
        assert_eq!(files[392], "_autosave5/level.dat392");
    }
}
