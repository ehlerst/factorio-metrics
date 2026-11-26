//! Metadata parsing for Factorio save files (`info.json`, `description.json`,
//! `level-init.dat`, `level.datmetadata`).
//!
//! Verified against `fixtures/factorio-save.zip` (Factorio 2.1.25 real save,
//! all members under a `<save-name>/` prefix — `_autosave5/` here):
//!
//! * `info.json` is the literal 5-byte payload `null\n` (Factorio ≥ 2.0 stores
//!   save info elsewhere; callers must treat it as optional/placeholder),
//! * `description.json` is a small JSON object (`order`,
//!   `multiplayer-compatible`, `is-main-game`, …) — parsed leniently as
//!   key/string/bool capture without a full JSON dependency,
//! * `level.datmetadata` is 8 bytes: a `u32` magic (`0x1884ff2c`) followed by
//!   a `u32` (declared total stream length / flags; `0` here — advisory),
//! * `level-init.dat` is an uncompressed binary blob (735,143 bytes for the
//!   fixture) laid out as:
//!     - 2 bytes: `0x0002` (u16 LE — matches the level stream version word),
//!     - 2 bytes: `0x0001` (u16 LE),
//!     - 1 byte:  section marker (`0x11` in level-init.dat, `0x18` in the
//!       decompressed level.dat stream — see `stream` crate),
//!     - 4 bytes zero,
//!     - `u8`-length-prefixed strings: `freeplay`, `base`,
//!     - a run of *feature-toggle* records: `[u8 kind][u8 1][marker][u32
//!       hash][u8 len][name]` where `kind ∈ {1, 2}`; a trailing `[u32 extra]`
//!       follows records whose hash payload is followed by 4 more bytes, the
//!       run ends with record `[2][1][marker][u32 hash]` + extra + the
//!       length-prefixed string `base`,
//!     - a *translation* block (message id → sprite path pairs, both
//!       `u8`-length-prefixed, separated by `u32 0`),
//!     - a *map-gen autoplace controls* block: `[u8 0][u8 count][then count
//!       entries of [u8 len][name][f32 f32 f32]]` (fixture: 28 entries,
//!       `aquilo_crude_oil` … `water`),
//!     - further typed sections (terrain numerics, `cliff` settings, …)
//!       followed by large name pools and a trailing u32 offset table —
//!       exposed here as raw bytes with offsets for downstream crates.
//!
//! All fixture-derived assertions live behind `feature = "fixture-tests"`
//! style runtime checks (test helpers skip silently when the gitignored
//! 106 MB save is absent).

pub mod description;
pub mod info;
pub mod level_init;

pub use description::{Description, DescriptionError};
pub use info::{InfoJson, InfoJsonError};
pub use level_init::{
    AutoplaceControl, FeatureToggle, LevelInit, LevelInitError, TranslationEntry,
};

use std::io::Read;

/// Errors that can occur while opening/reading archive members.
#[derive(Debug, thiserror::Error)]
pub enum MetadataError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("archive member not found: {0}")]
    MemberNotFound(String),
    #[error("level-init parse error: {0}")]
    LevelInit(#[from] level_init::LevelInitError),
    #[error("{0}")]
    Other(String),
}

/// Returns the directory prefix every member of the save archive lives under
/// (e.g. `_autosave5/`). Factorio nests all members under the save name.
pub fn archive_prefix<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
) -> Result<String, MetadataError> {
    if archive.len() == 0 {
        return Err(MetadataError::Other("empty archive".into()));
    }
    let mut names: Vec<String> = Vec::new();
    for i in 0..archive.len() {
        names.push(archive.by_index_raw(i)?.name().to_string());
    }
    // The prefix is the shared leading path of the members. All members share
    // the save-name directory; find it from the first member that has a slash.
    for n in &names {
        if let Some(pos) = n.find('/') {
            return Ok(n[..=pos].to_string());
        }
    }
    Ok(String::new())
}

/// Everything metadata-related extracted from one save archive.
#[derive(Debug, Clone, Default)]
pub struct SaveMetadata {
    /// Directory prefix members live under (with trailing `/`), e.g. `_autosave5/`.
    pub prefix: String,
    /// All member names as stored in the archive.
    pub members: Vec<String>,
    /// Parsed `description.json` (lenient — empty when absent/unparseable).
    pub description: Option<Description>,
    /// Raw `info.json` payload (usually `null\n` on Factorio ≥ 2.0).
    pub info_json_raw: Option<Vec<u8>>,
    /// Parsed view of the (placeholder) info.json.
    pub info_json: Option<InfoJson>,
    /// Raw `level.datmetadata` (8 bytes) when present.
    pub level_dat_metadata_raw: Option<Vec<u8>>,
    /// Parsed `level-init.dat` when present.
    pub level_init: Option<LevelInit>,
}

impl SaveMetadata {
    /// Extracts metadata from an open zip archive.
    pub fn from_archive<R: Read + std::io::Seek>(
        archive: &mut zip::ZipArchive<R>,
    ) -> Result<Self, MetadataError> {
        let prefix = archive_prefix(archive)?;
        let mut members = Vec::new();
        for i in 0..archive.len() {
            members.push(archive.by_index_raw(i)?.name().to_string());
        }

        let mut meta = SaveMetadata {
            prefix: prefix.clone(),
            members,
            ..Default::default()
        };

        let mut read_member = |name: &str| -> Result<Option<Vec<u8>>, MetadataError> {
            let full = format!("{prefix}{name}");
            match archive.by_name(&full) {
                Ok(mut f) => {
                    let mut buf = Vec::new();
                    f.read_to_end(&mut buf)?;
                    Ok(Some(buf))
                }
                Err(zip::result::ZipError::FileNotFound) => Ok(None),
                Err(e) => Err(e.into()),
            }
        };

        if let Some(raw) = read_member("info.json")? {
            meta.info_json = InfoJson::parse(&raw).ok();
            meta.info_json_raw = Some(raw);
        }
        if let Some(raw) = read_member("description.json")? {
            meta.description = Description::parse(&raw).ok();
        }
        meta.level_dat_metadata_raw = read_member("level.datmetadata")?;
        if let Some(raw) = read_member("level-init.dat")? {
            meta.level_init = Some(LevelInit::parse(&raw)?);
        }
        Ok(meta)
    }

    /// The `level.datN` chunk member names in archive order.
    pub fn level_dat_files(&self) -> Vec<&str> {
        self.members
            .iter()
            .map(|s| s.as_str())
            .filter(|n| {
                let base = n.strip_prefix(&self.prefix).unwrap_or(n);
                // level.datN chunks: "level.dat" followed by digits only —
                // excludes level.datmetadata (no dot: "datmetadata").
                base.strip_prefix("level.dat")
                    .map(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
                    .unwrap_or(false)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_path() -> Option<std::path::PathBuf> {
        // from crate dir: ../../fixtures/factorio-save.zip
        let cand = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/factorio-save.zip");
        if cand.exists() {
            Some(cand)
        } else {
            None
        }
    }

    #[test]
    fn test_fixture_metadata() {
        let path = match fixture_path() {
            Some(p) => p,
            None => {
                eprintln!("fixture save missing; skipping");
                return;
            }
        };
        let f = std::fs::File::open(&path).unwrap();
        let mut archive = zip::ZipArchive::new(f).unwrap();
        let meta = SaveMetadata::from_archive(&mut archive).unwrap();

        assert_eq!(meta.prefix, "_autosave5/");
        assert_eq!(meta.members.len(), 447);

        // info.json placeholder
        let raw = meta.info_json_raw.as_ref().unwrap();
        assert_eq!(raw, b"null\n");
        let info = meta.info_json.as_ref().unwrap();
        assert!(info.is_null);

        // description.json
        let desc = meta.description.as_ref().unwrap();
        assert_eq!(desc.order.as_deref(), Some("a"));
        assert_eq!(desc.multiplayer_compatible, Some(true));
        assert_eq!(desc.is_main_game, Some(true));

        // level.datmetadata magic
        let md = meta.level_dat_metadata_raw.as_ref().unwrap();
        assert_eq!(md.len(), 8);
        assert_eq!(
            u32::from_le_bytes([md[0], md[1], md[2], md[3]]),
            0x1884_ff2c
        );

        // level-init.dat
        let li = meta.level_init.as_ref().unwrap();
        assert_eq!(li.version_word, 2);
        assert_eq!(li.second_word, 1);
        assert_eq!(li.marker, 0x11);
        assert_eq!(li.lead_strings, vec!["freeplay".to_string(), "base".to_string()]);
        // first toggle: elevated-rails
        assert_eq!(li.toggles[0].name, "elevated-rails");
        assert_eq!(li.toggles[0].hash, 0x6cb5_5fea);
        assert!(li
            .toggles
            .iter()
            .any(|t| t.name == "enable-all-feature-flags"));
        assert!(li.toggles.iter().any(|t| t.name == "space-age"));

        // translation entries
        assert!(li
            .translations
            .iter()
            .any(|t| t.msg_id == "gui-game-finished.victory"
                && t.path.as_deref() == Some("__core__/graphics/victory.png")));

        // autoplace controls
        assert_eq!(li.autoplace.len(), 28);
        let coal = li
            .autoplace
            .iter()
            .find(|a| a.name == "coal")
            .unwrap();
        assert_eq!(coal.frequency, 2.0);
        assert_eq!(coal.size, 3.0);
        assert_eq!(coal.richness, 6.0);
        assert!(li.autoplace.iter().any(|a| a.name == "water"));

        // level.dat chunks
        let lds = meta.level_dat_files();
        assert_eq!(lds.len(), 393); // level.dat0 .. level.dat392
    }
}
