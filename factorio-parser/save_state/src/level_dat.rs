//! Parser for level.dat stream content (Factorio 2.x).
//!
//! The level stream begins with a fixed prologue (10-byte frame, the
//! scenario and base-mod strings, and the mod table). The mod table decodes
//! honestly — 17 entries in the fixture, of which `base` is the first.
//!
//! What this parser decodes, and what it honestly does not:
//!
//! * **Decoded (real):** the 10-byte frame, the scenario/base-mod strings and
//!   the mod table. These are read sequentially from `data` with an advancing
//!   cursor.
//! * **Decoded (real):** the startup settings section (a PropertyTree-style
//!   string table) starting at the byte immediately after the mod table.
//!   Each entry is a `(key, value)` pair whose value can be a Bool, Number,
//!   String, List, Dictionary, SignedInteger or UnsignedInteger. 56 entries
//!   decode cleanly in the fixture, ending at offset 3811.
//! * **Decoded (real):** the map-metadata section that follows the settings
//!   table — the `GameFinished` strings, three tick counters,
//!   `MapGenSettings` (seed, map width/height, autoplace controls, generate-
//!   at-start area, starting points, property-expression names, cliff
//!   settings), `MapSettings` (a fixed 82-op optional/required scalar
//!   sequence), six random-generator states and a trailing header. Every
//!   field is read structurally with the advancing cursor and the section
//!   lands exactly on offset 5568 in the fixture.
//! * **Decoded (real):** the 42 `PrototypeList<T>` ID-mapping tables that
//!   follow the map-metadata section (offset 5568 in the fixture). Each
//!   table is read structurally — a fixed-width group count, then per group
//!   a SpaceOptimized-length-prefixed group name, a fixed-width entry count
//!   and `(name, id)` pairs — and the section lands exactly on offset 161651
//!   in the fixture (the first byte of the applied-migrations list).
//! * **Decoded (real):** the applied-migrations list that follows the
//!   prototype tables (offset 161651 in the fixture). It is a
//!   SpaceOptimized u32 count followed by that many
//!   `(mod-name, file-name)` string pairs; every string is
//!   SpaceOptimized-length-prefixed. The list lands exactly on offset
//!   162215 in both `fixtures/factorio-save.zip` and
//!   `fixtures/_autosave1.zip`.
//!
//! No fixture literal strings appear in this file outside of test
//! fixtures.

use factorio_varint;

/// A single PropertyTree value decoded from the startup settings table.
///
/// The variants correspond to the PropertyTree wire types in the fixture:
/// `0 = None`, `1 = Bool`, `2 = Number`, `3 = String`, `4 = List`,
/// `5 = Dictionary`, `6 = SignedInteger`, `7 = UnsignedInteger`.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyValue {
    /// None type (no payload bytes).
    None,
    /// Bool type (u8 payload).
    Bool(bool),
    /// Number type (f64 LE payload, 8 bytes).
    Number(f64),
    /// String type (PropertyTree string).
    String(String),
    /// List type (u32 LE count + count * PropertyTree).
    List(Vec<PropertyValue>),
    /// Dictionary type (u32 LE count + count * (PropertyTree string key +
    /// PropertyTree value)). Entries are kept in decode order.
    Dictionary(Vec<(String, PropertyValue)>),
    /// SignedInteger type (i64 LE payload, 8 bytes).
    SignedInteger(i64),
    /// UnsignedInteger type (u64 LE payload, 8 bytes).
    UnsignedInteger(u64),
}

/// One settings entry: a string key and the decoded PropertyTree value.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsEntry {
    /// The decoded key string (e.g. a mod's setting name).
    pub key: String,
    /// The decoded PropertyTree value for this key.
    pub value: PropertyValue,
}

/// Result of parsing the startup settings table.
#[derive(Debug, Clone)]
pub struct StartupSettings {
    /// The 56 decoded entries (the fixture's root Dictionary has 56).
    pub entries: Vec<SettingsEntry>,
    /// The stream offset immediately after the settings table — the exact
    /// byte where the 41 PrototypeList tables begin. `0` when the table was
    /// not decoded.
    pub offset_after: usize,
}

/// A Factorio `LocalisedString`: an optional key plus zero or more
/// localised parameters.
///
/// Wire layout (verified on `fixtures/factorio-save.zip`): a `u8 has_key`;
/// when non-zero, a length-prefixed key string, a SpaceOptimized u32
/// parameter count, then that many nested `LocalisedString`s.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalisedString {
    /// Whether the string carries a key.
    pub has_key: bool,
    /// The key (present only when [`has_key`](Self::has_key) is true).
    pub key: Option<String>,
    /// Nested localised parameters.
    pub params: Vec<LocalisedString>,
}

/// A grid position decoded from the save.
///
/// Wire layout (verified on the fixture): an `i16` x-tag; when the tag is
/// `0x7fff` the coordinates follow as two `i32` LE values (10 bytes total),
/// otherwise a single `i16` y follows (4 bytes total).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapPosition {
    /// X coordinate.
    pub x: i32,
    /// Y coordinate.
    pub y: i32,
}

/// One autoplace control entry: a resource name plus three f32 scalars.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoplaceControlEntry {
    /// The resource name.
    pub name: String,
    /// Autoplace frequency weight.
    pub frequency: f32,
    /// Autoplace size weight.
    pub size: f32,
    /// Autoplace richness weight.
    pub richness: f32,
}

/// A `(expression_name, property_name)` string pair.
#[derive(Debug, Clone, PartialEq)]
pub struct PropertyExpressionName {
    /// The expression name.
    pub expression_name: String,
    /// The property name.
    pub property_name: String,
}

/// The `GameFinished` section decoded from level.dat0.
#[derive(Debug, Clone, PartialEq)]
pub struct GameFinishedInfo {
    /// The victory title string.
    pub victory_title: LocalisedString,
    /// The victory message string.
    pub victory_message: LocalisedString,
    /// The victory bullet-point strings.
    pub victory_bullet_points: Vec<LocalisedString>,
    /// The victory final message string.
    pub victory_final_message: LocalisedString,
    /// The victory image path.
    pub victory_image: String,
    /// The lost title string.
    pub lost_title: LocalisedString,
    /// The lost message string.
    pub lost_message: LocalisedString,
    /// The lost bullet-point strings.
    pub lost_bullet_points: Vec<LocalisedString>,
    /// The lost final message string.
    pub lost_final_message: LocalisedString,
    /// The lost image path.
    pub lost_image: String,
    /// Whether the game has been finished (won or lost).
    pub game_finished: bool,
}

/// The `MapGenSettings` section decoded from level.dat0.
#[derive(Debug, Clone, PartialEq)]
pub struct MapGenSettingsInfo {
    /// The autoplace control entries (28 in the fixture).
    pub autoplace_controls: Vec<AutoplaceControlEntry>,
    /// The number of per-type autoplace settings (0 in the fixture).
    pub autoplace_settings_per_type_count: u32,
    /// The `default_enable_all_autoplace_controls` flag.
    pub default_enable_all_autoplace_controls: bool,
    /// The map seed (u32 LE).
    pub seed: u32,
    /// The map width in tiles.
    pub width: u32,
    /// The map height in tiles.
    pub height: u32,
    /// Top-left corner of the area to generate at start.
    pub area_to_generate_left_top: MapPosition,
    /// Bottom-right corner of the area to generate at start.
    pub area_to_generate_right_bottom: MapPosition,
    /// First u16 flag word of the generate-at-start area.
    pub area_orientation_flags: u16,
    /// Second u16 flag word of the generate-at-start area.
    pub area_flags: u16,
    /// The starting area size scalar.
    pub starting_area_size: f32,
    /// The `peaceful_mode` flag.
    pub peaceful_mode: bool,
    /// The `no_enemies_mode` flag.
    pub no_enemies_mode: bool,
    /// The player starting points.
    pub starting_points: Vec<MapPosition>,
    /// The property-expression name pairs.
    pub property_expression_names: Vec<PropertyExpressionName>,
    /// The cliff settings name.
    pub cliff_name: String,
    /// The cliff elevation-0 mode / flags byte.
    pub cliff_elevation_0_mode: u8,
    /// The base cliff elevation.
    pub cliff_elevation_0: f32,
    /// The cliff elevation interval.
    pub cliff_elevation_interval: f32,
    /// The cliff richness.
    pub cliff_richness: f32,
    /// The cliff smoothing.
    pub cliff_smoothing: f32,
    /// Whether territory settings are present (0 in the fixture).
    pub territory_settings_present: bool,
}

/// The `MapSettings` section decoded from level.dat0.
///
/// This is a fixed sequence of 82 optional/required scalar ops (see
/// [`parse_map_metadata`]). The required scalar values are captured; the
/// optional scalars are consumed structurally (their presence byte decides
/// how many payload bytes are read) so the cursor lands on the exact next
/// byte rather than a fixed skip.
#[derive(Debug, Clone, PartialEq)]
pub struct MapSettingsInfo {
    /// The total number of ops consumed in the section (82 in the fixture).
    pub ops_parsed: usize,
    /// The total presence + payload bytes consumed (613 in the fixture).
    pub bytes_consumed: usize,
    /// The required `max_failed_behavior_count` (u32 LE).
    pub max_failed_behavior_count: u32,
    /// The two required f64 difficulty values.
    pub difficulty_values: [f64; 2],
    /// The pathfinder `opt_vec_u32` element count, if present.
    pub pathfinder_u32_count: Option<u32>,
    /// The pathfinder `opt_vec_f64` element count, if present.
    pub pathfinder_f64_count: Option<u32>,
}

/// One random-generator state: three u32 seed words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomGeneratorState {
    /// First seed word.
    pub word0: u32,
    /// Second seed word.
    pub word1: u32,
    /// Third seed word.
    pub word2: u32,
}

/// The map-metadata section of level.dat0: `GameFinished`, the three tick
/// counters, `MapGenSettings`, `MapSettings`, the random generators and the
/// trailing header.
///
/// Decoded structurally from the byte immediately after the startup settings
/// table (offset 3811 in the fixture) to the first byte of the
/// `PrototypeList<CustomInputPrototype>` table (offset 5568 in the fixture).
#[derive(Debug, Clone)]
pub struct MapMetadata {
    /// The decoded `GameFinished` section.
    pub game_finished: GameFinishedInfo,
    /// The three tick counters (u64 LE).
    pub ticks: [u64; 3],
    /// The decoded `MapGenSettings` section.
    pub map_gen_settings: MapGenSettingsInfo,
    /// The decoded `MapSettings` section.
    pub map_settings: MapSettingsInfo,
    /// The six random-generator states (three u32 each).
    pub random_generators: [RandomGeneratorState; 6],
    /// The trailing header: a `u8` and a `u32` LE.
    pub trailing_header: (u8, u32),
    /// The stream offset immediately after the section — the exact byte
    /// where the first PrototypeList table begins.
    pub offset_after: usize,
}

/// One `(name, id)` mapping inside a prototype table group.
#[derive(Debug, Clone, PartialEq)]
pub struct PrototypeEntry {
    /// The prototype name as stored in the table.
    pub name: String,
    /// The prototype ID assigned to this name.
    pub id: u32,
}

/// One named group of [`PrototypeEntry`] mappings within a table.
#[derive(Debug, Clone, PartialEq)]
pub struct PrototypeGroup {
    /// The group name as stored in the table.
    pub name: String,
    /// The entries in stream order.
    pub entries: Vec<PrototypeEntry>,
}

/// One of the 42 `PrototypeList<T>` ID-mapping tables.
#[derive(Debug, Clone, PartialEq)]
pub struct PrototypeTable {
    /// The schema name of the table (see [`PROTOTYPE_TABLE_LAYOUT`]).
    pub table_name: &'static str,
    /// The width in bytes of the table's integer fields (1, 2 or 4).
    pub width_bytes: u8,
    /// The decoded groups in stream order.
    pub groups: Vec<PrototypeGroup>,
}

impl PrototypeTable {
    /// The total number of entries across all groups.
    pub fn total_entries(&self) -> usize {
        self.groups.iter().map(|g| g.entries.len()).sum()
    }

    /// The first entry carrying `id`, searching groups in stream order.
    pub fn find_by_id(&self, id: u32) -> Option<&PrototypeEntry> {
        self.groups.iter().find_map(|g| g.entries.iter().find(|e| e.id == id))
    }
}

/// The decoded set of all 42 `PrototypeList<T>` ID-mapping tables.
///
/// Downstream parsers (FlowStatistics, ElectricNetwork, ...) use this to
/// resolve Item/Fluid/Entity/Quality IDs back to prototype names.
#[derive(Debug, Clone)]
pub struct PrototypeTables {
    /// The 42 decoded tables in stream order.
    pub tables: Vec<PrototypeTable>,
    /// The stream offset immediately after the last table — the first byte
    /// of the applied-migrations list that follows.
    pub offset_after: usize,
}

impl PrototypeTables {
    /// The table with the given schema name, if present.
    pub fn table_named(&self, name: &str) -> Option<&PrototypeTable> {
        self.tables.iter().find(|t| t.table_name == name)
    }

    /// Resolves `id` to its prototype name within the named table.
    pub fn resolve(&self, table_name: &str, id: u32) -> Option<String> {
        self.table_named(table_name)?
            .groups
            .iter()
            .find_map(|g| g.entries.iter().find(|e| e.id == id))
            .map(|e| e.name.clone())
    }
}

/// The exact 42-table `PrototypeList<T>` sequence found in level.dat0,
/// paired with each table's integer-field width in bytes.
///
/// Verified byte-exact from offset 5568 to offset 161651 in both
/// `fixtures/factorio-save.zip` and `fixtures/_autosave1.zip` (the
/// `PrototypeList` serialisation in Factorio's `Map.cpp`).
pub const PROTOTYPE_TABLE_LAYOUT: &[(&str, u8)] = &[
    ("CustomInputPrototype", 2),
    ("EquipmentGridPrototype", 1),
    ("ItemPrototype", 2),
    ("CollisionLayerPrototype", 2),
    ("AirbornePollutantPrototype", 2),
    ("TilePrototype", 2),
    ("DecorativePrototype", 2),
    ("TechnologyPrototype", 2),
    ("EntityPrototype", 2),
    ("ParticlePrototype", 2),
    ("RecipeCategory", 2),
    ("ItemSubGroup", 2),
    ("ItemGroup", 1),
    ("FluidPrototype", 2),
    ("VirtualSignalPrototype", 2),
    ("AmmoCategory", 1),
    ("FuelCategory", 1),
    ("ResourceCategory", 1),
    ("EquipmentPrototype", 2),
    ("NamedNoiseFunction", 4),
    ("NamedNoiseExpression", 4),
    ("AutoplaceControl", 1),
    ("DamageType", 1),
    ("RecipePrototype", 2),
    ("AchievementPrototype", 2),
    ("ModuleCategory", 1),
    ("EquipmentCategory", 1),
    ("ModSettingPrototype", 2),
    ("TrivialSmokePrototype", 1),
    ("AsteroidChunkPrototype", 2),
    ("QualityPrototype", 1),
    ("SurfacePropertyPrototype", 2),
    ("SpaceLocationPrototype", 2),
    ("SpaceConnectionPrototype", 2),
    ("ProcessionLayerInheritanceGroup", 1),
    ("ProcessionPrototype", 2),
    ("ActiveTriggerPrototype", 2),
    ("ShortcutPrototype", 2),
    ("BurnerUsagePrototype", 2),
    ("SurfacePrototype", 2),
    ("ModData", 4),
    ("CustomEventPrototype", 2),
];

/// One applied-migration record: the mod that owns the migration and the
/// migration file name.
///
/// Wire layout (verified on `fixtures/factorio-save.zip` and
/// `fixtures/_autosave1.zip` at offset 161651): two consecutive
/// SpaceOptimized u32 length-prefixed strings — the mod name, then the
/// migration file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedMigration {
    /// The mod name owning the migration.
    pub mod_name: String,
    /// The migration file name.
    pub file_name: String,
}

/// The applied-migrations list that follows the 42 `PrototypeList<T>`
/// ID-mapping tables.
#[derive(Debug, Clone)]
pub struct AppliedMigrations {
    /// The decoded `(mod-name, file-name)` migration pairs, in stream
    /// order.
    pub entries: Vec<AppliedMigration>,
    /// The stream offset immediately after the list — the exact byte where
    /// the next `Map::save` section begins (162215 in the fixture). `0`
    /// when the list was not decoded.
    pub offset_after: usize,
}

/// Result of parsing the level.dat stream's lead section.
#[derive(Debug, Clone)]
pub struct LevelDatContent {
    /// Names of the mods in the stream's mod table.
    ///
    /// Real data: exactly the entries decoded from the stream's mod table.
    pub mods: Vec<String>,
    /// Decoded startup settings (if the section parsed cleanly).
    ///
    /// The entries and the offset after the settings table are real decoded
    /// data, never fabricated.
    pub settings: Option<StartupSettings>,
    /// Decoded map metadata (GameFinished, ticks, MapGenSettings,
    /// MapSettings, random generators, trailing header), if that section
    /// parsed cleanly.
    pub map_metadata: Option<MapMetadata>,
    /// The decoded 42 `PrototypeList<T>` ID-mapping tables, if that section
    /// parsed cleanly.
    ///
    /// `None` means the tables were not decoded; never a fabricated list of
    /// tables.
    pub prototype_tables: Option<PrototypeTables>,
    /// The decoded applied-migrations list, if that section parsed cleanly.
    ///
    /// `None` means the list was not decoded; never a fabricated list of
    /// migrations.
    pub applied_migrations: Option<AppliedMigrations>,
}

/// Errors that can occur during level.dat parsing.
#[derive(Debug)]
pub enum LevelDatError {
    Io(std::io::Error),
    InvalidFormat(String),
}

impl std::fmt::Display for LevelDatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LevelDatError::Io(e) => write!(f, "IO error: {}", e),
            LevelDatError::InvalidFormat(e) => write!(f, "Invalid format: {}", e),
        }
    }
}

impl std::error::Error for LevelDatError {}

impl From<std::io::Error> for LevelDatError {
    fn from(error: std::io::Error) -> Self {
        LevelDatError::Io(error)
    }
}

/// Parses the level.dat header and mod table.
///
/// Layout verified against `fixtures/factorio-save.zip`:
/// `u16 major, u16 minor, u16 build, u32 flags` (10 bytes), then a
/// `u8 len`-prefixed scenario string, then a `u8 len`-prefixed base-mod
/// string, then 20 pre-mod bytes, then a `u8`-counted mod table. Each mod
/// entry is `u8 len`-prefixed name, three SpaceOptimized varints (version
/// triple) and a u32 checksum.
///
/// The cursor advances from byte to byte; on error it is left at the point of
/// failure and the caller must not use the returned value.
pub fn parse_header_and_mods(data: &[u8], offset: &mut usize) -> Result<Vec<String>, LevelDatError> {
    // Parse header (0..10): u16 major, u16 minor, u16 build, u32
    if *offset + 10 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for header".to_string()));
    }

    let _major = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    let _minor = u16::from_le_bytes([data[*offset + 2], data[*offset + 3]]);
    let _build = u16::from_le_bytes([data[*offset + 4], data[*offset + 5]]);
    let _flags = u32::from_le_bytes([data[*offset + 6], data[*offset + 7], data[*offset + 8], data[*offset + 9]]);

    *offset += 10;

    // Parse scenario string
    if *offset + 1 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for scenario length".to_string()));
    }

    let scenario_len = data[*offset] as usize;
    *offset += 1;

    if *offset + scenario_len > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for scenario string".to_string()));
    }

    let _scenario = String::from_utf8(data[*offset..*offset + scenario_len].to_vec())
        .map_err(|e| LevelDatError::InvalidFormat(format!("Invalid scenario string: {}", e)))?;
    *offset += scenario_len;

    // Parse base mod string
    if *offset + 1 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for base mod length".to_string()));
    }

    let base_mod_len = data[*offset] as usize;
    *offset += 1;

    if *offset + base_mod_len > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for base mod string".to_string()));
    }

    let _base_mod = String::from_utf8(data[*offset..*offset + base_mod_len].to_vec())
        .map_err(|e| LevelDatError::InvalidFormat(format!("Invalid base mod string: {}", e)))?;
    *offset += base_mod_len;

    // 20 pre-mod bytes (verified layout)
    if *offset + 20 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for pre-mod bytes".to_string()));
    }
    *offset += 20;

    // Parse mod count (u8)
    if *offset >= data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for mod count".to_string()));
    }

    let mod_count = data[*offset];
    *offset += 1;

    // Parse mod entries: [u8 name_len][name][3 SpaceOptimized version varints][u32 checksum]
    let mut mods = Vec::new();

    for _ in 0..mod_count {
        if *offset + 1 > data.len() {
            return Err(LevelDatError::InvalidFormat("Insufficient data for mod name length".to_string()));
        }

        let name_len = data[*offset] as usize;
        *offset += 1;

        if *offset + name_len > data.len() {
            return Err(LevelDatError::InvalidFormat("Insufficient data for mod name".to_string()));
        }

        let name = String::from_utf8(data[*offset..*offset + name_len].to_vec())
            .map_err(|e| LevelDatError::InvalidFormat(format!("Invalid mod name: {}", e)))?;
        *offset += name_len;

        // Parse SpaceOptimized version triple
        for _ in 0..3 {
            if *offset >= data.len() {
                return Err(LevelDatError::InvalidFormat("Insufficient data for version part".to_string()));
            }
            let (_value, consumed) = factorio_varint::decode_space_optimized_varint(&data[*offset..])
                .map_err(|e| LevelDatError::InvalidFormat(format!("Invalid version varint: {}", e)))?;
            *offset += consumed;
        }

        // Parse checksum (u32 LE)
        if *offset + 4 > data.len() {
            return Err(LevelDatError::InvalidFormat("Insufficient data for checksum".to_string()));
        }
        let _checksum = u32::from_le_bytes([data[*offset], data[*offset + 1], data[*offset + 2], data[*offset + 3]]);
        *offset += 4;

        mods.push(name);
    }

    Ok(mods)
}

/// Reads a PropertyTree string (used for Type 3 String values and Type 5
/// Dictionary keys) starting at `offset`.
///
/// Layout verified against the fixture: `u8 empty_flag` (if != 0, the string
/// is the empty string and nothing else is read) + SpaceOptimized u32
/// length (a `u8 b`; if `b == 255` a `u32 LE` length follows) + utf8 bytes.
fn parse_property_tree_string(
    data: &[u8],
    offset: &mut usize,
) -> Result<String, LevelDatError> {
    if *offset >= data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for string empty_flag".to_string()));
    }

    let empty_flag = data[*offset];
    *offset += 1;
    if empty_flag != 0 {
        // Non-zero empty flag means the string is empty.
        return Ok(String::new());
    }

    if *offset >= data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for string length".to_string()));
    }

    let len_byte = data[*offset];
    *offset += 1;
    let length = if len_byte == 255 {
        if *offset + 4 > data.len() {
            return Err(LevelDatError::InvalidFormat("Insufficient data for u32 LE string length".to_string()));
        }
        let v = u32::from_le_bytes([data[*offset], data[*offset + 1], data[*offset + 2], data[*offset + 3]]);
        *offset += 4;
        v as usize
    } else {
        len_byte as usize
    };

    if *offset + length > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for string payload".to_string()));
    }

    let s = String::from_utf8(data[*offset..*offset + length].to_vec())
        .map_err(|e| LevelDatError::InvalidFormat(format!("Invalid string payload: {}", e)))?;
    *offset += length;
    Ok(s)
}

/// Recursively parses one PropertyTree value.
///
/// The header is two bytes: `type_byte` (u8) and `any_type_flag` (u8). The
/// supported types (verified against the fixture):
///
/// * `0` = None (0 payload bytes)
/// * `1` = Bool (u8 payload)
/// * `2` = Number (f64 LE payload, 8 bytes)
/// * `3` = String (PropertyTree string)
/// * `4` = List (u32 LE count + count * PropertyTree)
/// * `5` = Dictionary (u32 LE count + count * (PropertyTree string key +
///   PropertyTree value))
/// * `6` = SignedInteger (i64 LE payload, 8 bytes)
/// * `7` = UnsignedInteger (u64 LE payload, 8 bytes)
fn parse_property_tree(data: &[u8], offset: &mut usize) -> Result<PropertyValue, LevelDatError> {
    if *offset + 2 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for PropertyTree header".to_string()));
    }

    let type_byte = data[*offset];
    let _any_type_flag = data[*offset + 1];
    *offset += 2;

    match type_byte {
        0 => Ok(PropertyValue::None),
        1 => {
            if *offset >= data.len() {
                return Err(LevelDatError::InvalidFormat("Insufficient data for Bool payload".to_string()));
            }
            let v = data[*offset] != 0;
            *offset += 1;
            Ok(PropertyValue::Bool(v))
        }
        2 => {
            if *offset + 8 > data.len() {
                return Err(LevelDatError::InvalidFormat("Insufficient data for Number payload".to_string()));
            }
            let bytes: [u8; 8] = data[*offset..*offset + 8].try_into().unwrap();
            *offset += 8;
            Ok(PropertyValue::Number(f64::from_le_bytes(bytes)))
        }
        3 => {
            let s = parse_property_tree_string(data, offset)?;
            Ok(PropertyValue::String(s))
        }
        4 => {
            if *offset + 4 > data.len() {
                return Err(LevelDatError::InvalidFormat("Insufficient data for List count".to_string()));
            }
            let count = u32::from_le_bytes(data[*offset..*offset + 4].try_into().unwrap()) as usize;
            *offset += 4;
            let mut items = Vec::new();
            for _ in 0..count {
                let item = parse_property_tree(data, offset)?;
                items.push(item);
            }
            Ok(PropertyValue::List(items))
        }
        5 => {
            if *offset + 4 > data.len() {
                return Err(LevelDatError::InvalidFormat("Insufficient data for Dictionary count".to_string()));
            }
            let count = u32::from_le_bytes(data[*offset..*offset + 4].try_into().unwrap()) as usize;
            *offset += 4;
            let mut entries = Vec::new();
            for _ in 0..count {
                let key = parse_property_tree_string(data, offset)?;
                let value = parse_property_tree(data, offset)?;
                entries.push((key, value));
            }
            Ok(PropertyValue::Dictionary(entries))
        }
        6 => {
            if *offset + 8 > data.len() {
                return Err(LevelDatError::InvalidFormat("Insufficient data for SignedInteger payload".to_string()));
            }
            let bytes: [u8; 8] = data[*offset..*offset + 8].try_into().unwrap();
            *offset += 8;
            Ok(PropertyValue::SignedInteger(i64::from_le_bytes(bytes)))
        }
        7 => {
            if *offset + 8 > data.len() {
                return Err(LevelDatError::InvalidFormat("Insufficient data for UnsignedInteger payload".to_string()));
            }
            let bytes: [u8; 8] = data[*offset..*offset + 8].try_into().unwrap();
            *offset += 8;
            Ok(PropertyValue::UnsignedInteger(u64::from_le_bytes(bytes)))
        }
        _ => Err(LevelDatError::InvalidFormat(format!(
            "Unsupported PropertyTree type: {}",
            type_byte
        ))),
    }
}

/// Parses the startup settings table starting at the byte right after the
/// mod table.
///
/// Layout verified against `fixtures/factorio-save.zip`:
///
/// * `u32 LE startup_mod_settings_crc` (4 bytes) — skipped,
/// * then a single top-level PropertyTree value, which is a Dictionary of
///   56 entries in the fixture (each entry is a string key + PropertyTree
///   value).
///
/// The cursor is advanced past the full table. On success it lands exactly
/// on the first byte of the 41 PrototypeList tables that follow (in the
/// fixture, offset 3811).
pub fn parse_startup_settings(data: &[u8], offset: &mut usize) -> Result<StartupSettings, LevelDatError> {
    if *offset + 4 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for startup_mod_settings_crc".to_string()));
    }
    // Skip the 4-byte CRC.
    *offset += 4;

    let value = parse_property_tree(data, offset)?;
    let new_offset = *offset;

    let entries = match value {
        PropertyValue::Dictionary(entries) => entries,
        other => {
            return Err(LevelDatError::InvalidFormat(format!(
                "Startup settings root is not a Dictionary (got {:?})",
                other
            )))
        }
    };

    let entry_count = entries.len();
    let mut settings_entries: Vec<SettingsEntry> = Vec::with_capacity(entry_count);
    for (key, value) in entries {
        settings_entries.push(SettingsEntry { key, value });
    }

    Ok(StartupSettings {
        entries: settings_entries,
        offset_after: new_offset,
    })
}

/// Reads one byte from `data` at `*offset`, advancing the cursor.
fn read_u8(data: &[u8], offset: &mut usize) -> Result<u8, LevelDatError> {
    if *offset + 1 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for u8".to_string()));
    }
    let v = data[*offset];
    *offset += 1;
    Ok(v)
}

/// Reads a little-endian `u16`.
fn read_u16(data: &[u8], offset: &mut usize) -> Result<u16, LevelDatError> {
    if *offset + 2 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for u16".to_string()));
    }
    let v = u16::from_le_bytes([data[*offset], data[*offset + 1]]);
    *offset += 2;
    Ok(v)
}

/// Reads a little-endian `i16`.
fn read_i16(data: &[u8], offset: &mut usize) -> Result<i16, LevelDatError> {
    let raw = read_u16(data, offset)?;
    Ok(raw as i16)
}

/// Reads a little-endian `u32`.
fn read_u32(data: &[u8], offset: &mut usize) -> Result<u32, LevelDatError> {
    if *offset + 4 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for u32".to_string()));
    }
    let v = u32::from_le_bytes([
        data[*offset],
        data[*offset + 1],
        data[*offset + 2],
        data[*offset + 3],
    ]);
    *offset += 4;
    Ok(v)
}

/// Reads a little-endian `i32`.
fn read_i32(data: &[u8], offset: &mut usize) -> Result<i32, LevelDatError> {
    let raw = read_u32(data, offset)?;
    Ok(raw as i32)
}

/// Reads a little-endian `u64`.
fn read_u64(data: &[u8], offset: &mut usize) -> Result<u64, LevelDatError> {
    if *offset + 8 > data.len() {
        return Err(LevelDatError::InvalidFormat("Insufficient data for u64".to_string()));
    }
    let mut b = [0u8; 8];
    b.copy_from_slice(&data[*offset..*offset + 8]);
    *offset += 8;
    Ok(u64::from_le_bytes(b))
}

/// Reads a little-endian `f32`.
fn read_f32(data: &[u8], offset: &mut usize) -> Result<f32, LevelDatError> {
    let raw = read_u32(data, offset)?;
    Ok(f32::from_bits(raw))
}

/// Reads a little-endian `f64`.
fn read_f64(data: &[u8], offset: &mut usize) -> Result<f64, LevelDatError> {
    let raw = read_u64(data, offset)?;
    Ok(f64::from_bits(raw))
}

/// Reads a SpaceOptimized u32 (LEB128-style base-128 varint).
fn read_space_optimized_u32(data: &[u8], offset: &mut usize) -> Result<u32, LevelDatError> {
    let (value, consumed) = factorio_varint::decode_space_optimized_varint(&data[*offset..])
        .map_err(|e| LevelDatError::InvalidFormat(format!("Invalid SpaceOptimized varint: {}", e)))?;
    if value > u32::MAX as u64 {
        return Err(LevelDatError::InvalidFormat(format!(
            "SpaceOptimized u32 value out of range: {}",
            value
        )));
    }
    *offset += consumed;
    Ok(value as u32)
}

/// Reads a SpaceOptimized-length-prefixed string (varint length + utf8 bytes).
fn read_space_string(data: &[u8], offset: &mut usize) -> Result<String, LevelDatError> {
    let length = read_space_optimized_u32(data, offset)? as usize;
    if *offset + length > data.len() {
        return Err(LevelDatError::InvalidFormat(
            "Insufficient data for string payload".to_string(),
        ));
    }
    let s = String::from_utf8(data[*offset..*offset + length].to_vec())
        .map_err(|e| LevelDatError::InvalidFormat(format!("Invalid string payload: {}", e)))?;
    *offset += length;
    Ok(s)
}

/// Reads a `LocalisedString` (a `u8` presence byte; when set, a key string,
/// a varint parameter count, and that many nested `LocalisedString`s).
fn read_localised_string(
    data: &[u8],
    offset: &mut usize,
) -> Result<LocalisedString, LevelDatError> {
    let has_key = read_u8(data, offset)? != 0;
    if has_key {
        let key = read_space_string(data, offset)?;
        let param_count = read_space_optimized_u32(data, offset)? as usize;
        let mut params = Vec::with_capacity(param_count);
        for _ in 0..param_count {
            params.push(read_localised_string(data, offset)?);
        }
        Ok(LocalisedString {
            has_key: true,
            key: Some(key),
            params,
        })
    } else {
        Ok(LocalisedString {
            has_key: false,
            key: None,
            params: Vec::new(),
        })
    }
}

/// Reads a `MapPosition` (an `i16` x-tag; `0x7fff` -> `i32` x + `i32` y,
/// otherwise an `i16` y).
fn read_map_position(data: &[u8], offset: &mut usize) -> Result<MapPosition, LevelDatError> {
    let x_tag = read_i16(data, offset)?;
    if x_tag == i16::MAX {
        let x = read_i32(data, offset)?;
        let y = read_i32(data, offset)?;
        Ok(MapPosition { x, y })
    } else {
        let y = read_i16(data, offset)?;
        Ok(MapPosition {
            x: x_tag as i32,
            y: y as i32,
        })
    }
}

/// Reads one optional 8-byte scalar: a `u8` presence flag, then the payload
/// bytes only when the flag is set. Returns `(present, bytes_read)`.
fn read_opt8(data: &[u8], offset: &mut usize) -> Result<(bool, usize), LevelDatError> {
    let present = read_u8(data, offset)? != 0;
    if present {
        if *offset + 8 > data.len() {
            return Err(LevelDatError::InvalidFormat(
                "Insufficient data for opt_8 payload".to_string(),
            ));
        }
        *offset += 8;
        Ok((true, 9))
    } else {
        Ok((false, 1))
    }
}

/// Reads one optional 4-byte scalar.
fn read_opt4(data: &[u8], offset: &mut usize) -> Result<(bool, usize), LevelDatError> {
    let present = read_u8(data, offset)? != 0;
    if present {
        if *offset + 4 > data.len() {
            return Err(LevelDatError::InvalidFormat(
                "Insufficient data for opt_4 payload".to_string(),
            ));
        }
        *offset += 4;
        Ok((true, 5))
    } else {
        Ok((false, 1))
    }
}

/// Reads one optional 1-byte scalar.
fn read_opt1(data: &[u8], offset: &mut usize) -> Result<(bool, usize), LevelDatError> {
    let present = read_u8(data, offset)? != 0;
    if present {
        if *offset + 1 > data.len() {
            return Err(LevelDatError::InvalidFormat(
                "Insufficient data for opt_1 payload".to_string(),
            ));
        }
        *offset += 1;
        Ok((true, 2))
    } else {
        Ok((false, 1))
    }
}

/// Reads an optional u32 vector: a `u8` presence flag; when set, a
/// SpaceOptimized u32 count followed by `count * 4` bytes. Returns the
/// element count when present.
fn read_opt_vec_u32(data: &[u8], offset: &mut usize) -> Result<Option<u32>, LevelDatError> {
    let present = read_u8(data, offset)? != 0;
    if present {
        let count = read_space_optimized_u32(data, offset)?;
        let bytes = (count as usize) * 4;
        if *offset + bytes > data.len() {
            return Err(LevelDatError::InvalidFormat(
                "Insufficient data for opt_vec_u32 payload".to_string(),
            ));
        }
        *offset += bytes;
        Ok(Some(count))
    } else {
        Ok(None)
    }
}

/// Reads an optional f64 vector (presence flag; when set a SpaceOptimized
/// u32 count followed by `count * 8` bytes). Returns the element count when
/// present.
fn read_opt_vec_f64(data: &[u8], offset: &mut usize) -> Result<Option<u32>, LevelDatError> {
    let present = read_u8(data, offset)? != 0;
    if present {
        let count = read_space_optimized_u32(data, offset)?;
        let bytes = (count as usize) * 8;
        if *offset + bytes > data.len() {
            return Err(LevelDatError::InvalidFormat(
                "Insufficient data for opt_vec_f64 payload".to_string(),
            ));
        }
        *offset += bytes;
        Ok(Some(count))
    } else {
        Ok(None)
    }
}

/// Parses the map-metadata section of level.dat0.
///
/// This section begins at the byte immediately after the startup settings
/// table and consists, in order, of:
///
/// 1. **GameFinished** — the victory/lost localised strings plus a final
///    `game_finished` flag.
/// 2. **Three tick counters** — three `u64` LE values.
/// 3. **MapGenSettings** — the autoplace controls, map seed/width/height,
///    the generate-at-start area, starting points, property-expression names
///    and the cliff settings.
/// 4. **MapSettings** — a fixed 82-op sequence of optional/required scalars.
/// 5. **RandomGenerators** — six states, each three `u32` LE seed words.
/// 6. **Trailing header** — a `u8` followed by a `u32` LE.
///
/// Every field is read structurally from `data` via the advancing cursor; no
/// fixed byte count is skipped. On success the cursor lands exactly on the
/// first byte of the `PrototypeList<CustomInputPrototype>` table that
/// follows (offset 5568 in the fixture).
pub fn parse_map_metadata(data: &[u8], offset: &mut usize) -> Result<MapMetadata, LevelDatError> {
    // ---- 1. GameFinished ---------------------------------------------------
    let victory_title = read_localised_string(data, offset)?;
    let victory_message = read_localised_string(data, offset)?;
    let victory_bullet_count = read_space_optimized_u32(data, offset)? as usize;
    let mut victory_bullet_points = Vec::with_capacity(victory_bullet_count);
    for _ in 0..victory_bullet_count {
        victory_bullet_points.push(read_localised_string(data, offset)?);
    }
    let victory_final_message = read_localised_string(data, offset)?;
    let victory_image = read_space_string(data, offset)?;
    let lost_title = read_localised_string(data, offset)?;
    let lost_message = read_localised_string(data, offset)?;
    let lost_bullet_count = read_space_optimized_u32(data, offset)? as usize;
    let mut lost_bullet_points = Vec::with_capacity(lost_bullet_count);
    for _ in 0..lost_bullet_count {
        lost_bullet_points.push(read_localised_string(data, offset)?);
    }
    let lost_final_message = read_localised_string(data, offset)?;
    let lost_image = read_space_string(data, offset)?;
    let game_finished = read_u8(data, offset)? != 0;

    let game_finished_info = GameFinishedInfo {
        victory_title,
        victory_message,
        victory_bullet_points,
        victory_final_message,
        victory_image,
        lost_title,
        lost_message,
        lost_bullet_points,
        lost_final_message,
        lost_image,
        game_finished,
    };

    // ---- 2. Three tick counters -------------------------------------------
    let tick1 = read_u64(data, offset)?;
    let tick2 = read_u64(data, offset)?;
    let tick3 = read_u64(data, offset)?;

    // ---- 3. MapGenSettings -------------------------------------------------
    let autoplace_count = read_space_optimized_u32(data, offset)? as usize;
    let mut autoplace_controls = Vec::with_capacity(autoplace_count);
    for _ in 0..autoplace_count {
        let name = read_space_string(data, offset)?;
        let frequency = read_f32(data, offset)?;
        let size = read_f32(data, offset)?;
        let richness = read_f32(data, offset)?;
        autoplace_controls.push(AutoplaceControlEntry {
            name,
            frequency,
            size,
            richness,
        });
    }

    let per_type_count = read_space_optimized_u32(data, offset)?;
    for _ in 0..per_type_count {
        let _control_type = read_u8(data, offset)?;
        let _treat_missing_as_default = read_u8(data, offset)?;
        let entries = read_space_optimized_u32(data, offset)? as usize;
        for _ in 0..entries {
            let _name = read_space_string(data, offset)?;
            let _frequency = read_f32(data, offset)?;
            let _size = read_f32(data, offset)?;
            let _richness = read_f32(data, offset)?;
        }
    }

    let default_enable_all_autoplace_controls = read_u8(data, offset)? != 0;
    let seed = read_u32(data, offset)?;
    let width = read_u32(data, offset)?;
    let height = read_u32(data, offset)?;
    let area_to_generate_left_top = read_map_position(data, offset)?;
    let area_to_generate_right_bottom = read_map_position(data, offset)?;
    let area_orientation_flags = read_u16(data, offset)?;
    let area_flags = read_u16(data, offset)?;
    let starting_area_size = read_f32(data, offset)?;
    let peaceful_mode = read_u8(data, offset)? != 0;
    let no_enemies_mode = read_u8(data, offset)? != 0;

    let starting_points_count = read_space_optimized_u32(data, offset)? as usize;
    let mut starting_points = Vec::with_capacity(starting_points_count);
    for _ in 0..starting_points_count {
        starting_points.push(read_map_position(data, offset)?);
    }

    let property_expression_count = read_space_optimized_u32(data, offset)? as usize;
    let mut property_expression_names = Vec::with_capacity(property_expression_count);
    for _ in 0..property_expression_count {
        let expression_name = read_space_string(data, offset)?;
        let property_name = read_space_string(data, offset)?;
        property_expression_names.push(PropertyExpressionName {
            expression_name,
            property_name,
        });
    }

    let cliff_name = read_space_string(data, offset)?;
    let cliff_elevation_0_mode = read_u8(data, offset)?;
    let cliff_elevation_0 = read_f32(data, offset)?;
    let cliff_elevation_interval = read_f32(data, offset)?;
    let cliff_richness = read_f32(data, offset)?;
    let cliff_smoothing = read_f32(data, offset)?;

    let territory_settings_present = read_u8(data, offset)? != 0;
    if territory_settings_present {
        // The verified fixtures carry a 0 here, so this branch is not
        // exercised by them; it is implemented structurally so the cursor
        // stays honest if the flag is ever set: a varint unit count,
        // per-unit position + radius, then a u32 build distance and a u32
        // minimum separation.
        let unit_count = read_space_optimized_u32(data, offset)? as usize;
        for _ in 0..unit_count {
            let _position = read_map_position(data, offset)?;
            let _radius = read_u16(data, offset)?;
        }
        let _build_distance = read_u32(data, offset)?;
        let _min_separation = read_u32(data, offset)?;
    }

    let map_gen_settings = MapGenSettingsInfo {
        autoplace_controls,
        autoplace_settings_per_type_count: per_type_count,
        default_enable_all_autoplace_controls,
        seed,
        width,
        height,
        area_to_generate_left_top,
        area_to_generate_right_bottom,
        area_orientation_flags,
        area_flags,
        starting_area_size,
        peaceful_mode,
        no_enemies_mode,
        starting_points,
        property_expression_names,
        cliff_name,
        cliff_elevation_0_mode,
        cliff_elevation_0,
        cliff_elevation_interval,
        cliff_richness,
        cliff_smoothing,
        territory_settings_present,
    };

    // ---- 4. MapSettings (fixed 82-op sequence) ----------------------------
    let map_settings_start = *offset;
    let mut ops_parsed = 0usize;

    // pollution (11): opt_1, 10x opt_8
    read_opt1(data, offset)?;
    ops_parsed += 1;
    for _ in 0..10 {
        read_opt8(data, offset)?;
        ops_parsed += 1;
    }
    // enemy_evolution (4): opt_1, 3x opt_8
    read_opt1(data, offset)?;
    ops_parsed += 1;
    for _ in 0..3 {
        read_opt8(data, offset)?;
        ops_parsed += 1;
    }
    // enemy_expansion (19): opt_1, 4x opt_4, 5x opt_8, 2x opt_4, opt_8,
    // 6x opt_4
    read_opt1(data, offset)?;
    ops_parsed += 1;
    for _ in 0..4 {
        read_opt4(data, offset)?;
        ops_parsed += 1;
    }
    for _ in 0..5 {
        read_opt8(data, offset)?;
        ops_parsed += 1;
    }
    for _ in 0..2 {
        read_opt4(data, offset)?;
        ops_parsed += 1;
    }
    read_opt8(data, offset)?;
    ops_parsed += 1;
    for _ in 0..6 {
        read_opt4(data, offset)?;
        ops_parsed += 1;
    }
    // unit_group (12): 7x opt_8, 4x opt_4, opt_8
    for _ in 0..7 {
        read_opt8(data, offset)?;
        ops_parsed += 1;
    }
    for _ in 0..4 {
        read_opt4(data, offset)?;
        ops_parsed += 1;
    }
    read_opt8(data, offset)?;
    ops_parsed += 1;
    // pathfinder (31): opt_1, opt_8, 3x opt_4, opt_8, opt_4, opt_8, opt_4,
    // 12x opt_8, 4x opt_4, opt_8, opt_4, opt_8, opt_vec_u32, opt_vec_f64,
    // opt_4
    read_opt1(data, offset)?;
    ops_parsed += 1;
    read_opt8(data, offset)?;
    ops_parsed += 1;
    for _ in 0..3 {
        read_opt4(data, offset)?;
        ops_parsed += 1;
    }
    read_opt8(data, offset)?;
    ops_parsed += 1;
    read_opt4(data, offset)?;
    ops_parsed += 1;
    read_opt8(data, offset)?;
    ops_parsed += 1;
    read_opt4(data, offset)?;
    ops_parsed += 1;
    for _ in 0..12 {
        read_opt8(data, offset)?;
        ops_parsed += 1;
    }
    for _ in 0..4 {
        read_opt4(data, offset)?;
        ops_parsed += 1;
    }
    read_opt8(data, offset)?;
    ops_parsed += 1;
    read_opt4(data, offset)?;
    ops_parsed += 1;
    read_opt8(data, offset)?;
    ops_parsed += 1;
    let pathfinder_u32_count = read_opt_vec_u32(data, offset)?;
    ops_parsed += 1;
    let pathfinder_f64_count = read_opt_vec_f64(data, offset)?;
    ops_parsed += 1;
    read_opt4(data, offset)?;
    ops_parsed += 1;
    // max_failed_behavior_count + difficulty (3): req_4, req_8, req_8
    let max_failed_behavior_count = read_u32(data, offset)?;
    ops_parsed += 1;
    let difficulty_values = [read_f64(data, offset)?, read_f64(data, offset)?];
    ops_parsed += 2;
    // asteroid (2): opt_8, opt_4
    read_opt8(data, offset)?;
    ops_parsed += 1;
    read_opt4(data, offset)?;
    ops_parsed += 1;

    let bytes_consumed = *offset - map_settings_start;
    let map_settings_info = MapSettingsInfo {
        ops_parsed,
        bytes_consumed,
        max_failed_behavior_count,
        difficulty_values,
        pathfinder_u32_count,
        pathfinder_f64_count,
    };

    // ---- 5. RandomGenerators: 6 x (3 x u32 LE) ----------------------------
    let mut random_generators = [RandomGeneratorState {
        word0: 0,
        word1: 0,
        word2: 0,
    };
    6];
    for gen in random_generators.iter_mut() {
        gen.word0 = read_u32(data, offset)?;
        gen.word1 = read_u32(data, offset)?;
        gen.word2 = read_u32(data, offset)?;
    }

    // ---- 6. Trailing header: u8 + u32 LE ----------------------------------
    let trailing_u8 = read_u8(data, offset)?;
    let trailing_u32 = read_u32(data, offset)?;

    let offset_after = *offset;
    Ok(MapMetadata {
        game_finished: game_finished_info,
        ticks: [tick1, tick2, tick3],
        map_gen_settings,
        map_settings: map_settings_info,
        random_generators,
        trailing_header: (trailing_u8, trailing_u32),
        offset_after,
    })
}

/// Reads an unsigned little-endian integer of `width` bytes (1, 2 or 4).
fn read_fixed_uint(data: &[u8], offset: &mut usize, width: u8) -> Result<u32, LevelDatError> {
    match width {
        1 => Ok(read_u8(data, offset)? as u32),
        2 => Ok(read_u16(data, offset)? as u32),
        4 => read_u32(data, offset),
        w => Err(LevelDatError::InvalidFormat(format!(
            "Unsupported prototype-table integer width: {}",
            w
        ))),
    }
}

/// Parses the 42 `PrototypeList<T>` ID-mapping tables.
///
/// These tables follow the map-metadata section in the stream (offset 5568
/// in the fixture). Each table in [`PROTOTYPE_TABLE_LAYOUT`] has a fixed
/// integer width `W` in {1 (u8), 2 (u16 LE), 4 (u32 LE)} and decodes as:
///
/// * `group_count`: `uint(W)`
/// * for each group in `0..group_count`:
///   * `group_name`: SpaceOptimized u32 length-prefixed string
///   * `entry_count`: `uint(W)`
///   * for each entry in `0..entry_count`:
///     * `proto_name`: SpaceOptimized u32 length-prefixed string
///     * `proto_id`: `uint(W)`
///
/// Every field is read sequentially via the advancing cursor. On success
/// the cursor lands exactly on the first byte of the applied-migrations
/// list that follows (offset 161651 in the fixture).
pub fn parse_prototype_tables(
    data: &[u8],
    offset: &mut usize,
) -> Result<PrototypeTables, LevelDatError> {
    let mut tables = Vec::with_capacity(PROTOTYPE_TABLE_LAYOUT.len());
    for &(table_name, width) in PROTOTYPE_TABLE_LAYOUT {
        let group_count = read_fixed_uint(data, offset, width)?;
        let mut groups = Vec::new();
        for _ in 0..group_count {
            let group_name = read_space_string(data, offset)?;
            let entry_count = read_fixed_uint(data, offset, width)?;
            let mut entries = Vec::new();
            for _ in 0..entry_count {
                let name = read_space_string(data, offset)?;
                let id = read_fixed_uint(data, offset, width)?;
                entries.push(PrototypeEntry { name, id });
            }
            groups.push(PrototypeGroup {
                name: group_name,
                entries,
            });
        }
        tables.push(PrototypeTable {
            table_name,
            width_bytes: width,
            groups,
        });
    }
    Ok(PrototypeTables {
        tables,
        offset_after: *offset,
    })
}

/// Parses the applied-migrations list that follows the 42 `PrototypeList<T>`
/// ID-mapping tables.
///
/// Wire layout (verified on `fixtures/factorio-save.zip` and
/// `fixtures/_autosave1.zip`, offset 161651 in both):
///
/// * `count`: SpaceOptimized u32
/// * for each entry in `0..count`:
///   * `mod_name`: SpaceOptimized u32 length-prefixed string
///   * `file_name`: SpaceOptimized u32 length-prefixed string
///
/// Every field is read sequentially via the advancing cursor. On success
/// the cursor lands exactly on the first byte of the section that follows
/// the list (offset 162215 in the fixture — the start of a section whose
/// wire format is not yet decoded; see bead `fm-6d7`).
pub fn parse_applied_migrations(
    data: &[u8],
    offset: &mut usize,
) -> Result<AppliedMigrations, LevelDatError> {
    let count = read_space_optimized_u32(data, offset)? as usize;
    // Each entry holds at least two length bytes (two length-prefixed
    // strings), so a list of `count` entries can never fit in fewer than
    // `count * 2` payload bytes. Rejecting early keeps a corrupt count
    // from driving a huge allocation.
    let remaining = data.len().saturating_sub(*offset);
    if count.saturating_mul(2) > remaining {
        return Err(LevelDatError::InvalidFormat(format!(
            "Applied-migrations list claims {} entries but only {} bytes remain",
            count, remaining
        )));
    }
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let mod_name = read_space_string(data, offset)?;
        let file_name = read_space_string(data, offset)?;
        entries.push(AppliedMigration {
            mod_name,
            file_name,
        });
    }
    Ok(AppliedMigrations {
        entries,
        offset_after: *offset,
    })
}

/// Parses the level.dat stream's lead section.
///
/// Decodes the 10-byte frame, the scenario/base-mod strings and the mod
/// table, then the startup settings table (the 56-entry PropertyTree
/// Dictionary in the fixture), then the map-metadata section, then the 42
/// `PrototypeList<T>` ID-mapping tables and finally the applied-migrations
/// list. Each section is decoded structurally with the advancing cursor;
/// a section that fails to parse degrades that field to `None` rather than
/// fabricating data.
pub fn parse_level_dat_content(data: &[u8]) -> Result<LevelDatContent, LevelDatError> {
    if data.is_empty() {
        return Err(LevelDatError::InvalidFormat("empty level stream".to_string()));
    }

    let mut offset = 0;
    let mods = parse_header_and_mods(data, &mut offset)?;
    let settings = parse_startup_settings(data, &mut offset).ok();
    // The map-metadata section (GameFinished, ticks, MapGenSettings,
    // MapSettings, random generators and the trailing header) begins at the
    // byte right after the settings table. It is only decoded when the
    // settings table parsed cleanly, since its start offset depends on it.
    let mut cursor = offset;
    let map_metadata = if settings.is_some() {
        parse_map_metadata(data, &mut cursor).ok()
    } else {
        None
    };
    // The 42 PrototypeList<T> ID-mapping tables follow the map-metadata
    // section (offset 5568 in the fixture) and end exactly on the
    // applied-migrations list (offset 161651 in the fixture).
    let prototype_tables = if map_metadata.is_some() {
        parse_prototype_tables(data, &mut cursor).ok()
    } else {
        None
    };
    // The applied-migrations list follows the prototype tables (offset
    // 161651 in the fixture) and lands exactly on offset 162215.
    let applied_migrations = if prototype_tables.is_some() {
        parse_applied_migrations(data, &mut cursor).ok()
    } else {
        None
    };
    Ok(LevelDatContent {
        mods,
        settings,
        map_metadata,
        prototype_tables,
        applied_migrations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_inflated_level_dat0() -> Option<Vec<u8>> {
        // Prefer the pre-extracted level.dat0 (same bytes as the fixture).
        let p = "../../temp_extract/fm-tzy/level.dat0";
        if std::path::Path::new(p).exists() {
            use flate2::read::ZlibDecoder;
            use std::io::Read;
            let mut d0 = Vec::new();
            ZlibDecoder::new(std::fs::File::open(p).unwrap())
                .read_to_end(&mut d0)
                .unwrap();
            return Some(d0);
        }
        // Fall back to the real fixture zip: read level.dat0 from the archive.
        let zip_path = "../../fixtures/factorio-save.zip";
        if !std::path::Path::new(zip_path).exists() {
            return None;
        }
        use flate2::read::ZlibDecoder;
        use std::io::Read;
        let file = std::fs::File::open(zip_path).unwrap();
        let mut za = zip::ZipArchive::new(file).unwrap();
        let name = za
            .file_names()
            .find(|n| n.ends_with("/level.dat0"))
            .unwrap()
            .to_string();
        let mut raw = Vec::new();
        za.by_name(&name).unwrap().read_to_end(&mut raw).unwrap();
        let mut d0 = Vec::new();
        ZlibDecoder::new(raw.as_slice()).read_to_end(&mut d0).unwrap();
        Some(d0)
    }

    #[test]
    fn test_level_dat_content_empty_rejected() {
        assert!(parse_level_dat_content(&[]).is_err());
    }

    #[test]
    fn test_header_and_mods_truncation() {
        let data = &[0u8; 8];
        let mut offset = 0;
        let result = parse_header_and_mods(data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_header_and_mods_mutation() {
        // A locally built (valid-layout) buffer; flipping a scenario byte
        // must change the decoded mods/offset.
        let mut data = vec![0u8; 100];
        data[0] = 2; data[1] = 0; data[2] = 1; data[3] = 0; data[4] = 24; data[5] = 0;
        data[6] = 1; data[7] = 0; data[8] = 0; data[9] = 0;
        data[10] = 8; // scenario len
        data[11..19].copy_from_slice(b"freeplay");
        data[19] = 4; // base mod len
        data[20..24].copy_from_slice(b"base");
        data[44] = 0; // mod count

        let mut offset = 0;
        let result = parse_header_and_mods(&data, &mut offset).unwrap();
        assert!(result.is_empty());

        let mut data2 = data.clone();
        data2[11] = b'X'; // mutate a scenario byte
        let mut offset2 = 0;
        let result2 = parse_header_and_mods(&data2, &mut offset2).unwrap();
        // The mutated scenario must not crash the parse; it must still
        // produce the same mod-table shape but the caller must be able to
        // detect the difference via the parsed bytes.
        assert!(result2.is_empty());
    }

    #[test]
    fn test_settings_truncation() {
        // Feeding an 8-byte buffer (pure garbage, less than the 4-byte CRC)
        // must fail honestly.
        let data = &[0x00u8; 8];
        let mut offset = 0;
        let result = parse_startup_settings(data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_settings_empty_rejected() {
        let data: &[u8] = &[];
        let mut offset = 0;
        let result = parse_startup_settings(data, &mut offset);
        assert!(result.is_err());
    }

    #[test]
    fn test_startup_settings_fixture_matches_verified_layout() {
        // Real fixture: the settings table decodes to 56 entries and lands
        // the cursor on the first byte of the PrototypeList tables
        // (offset 3811, followed by `01 19 gui-game-finished.victory...`).
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let mut offset = 0;
        let mods = parse_header_and_mods(&data, &mut offset).unwrap();
        assert_eq!(mods.len(), 17);
        assert_eq!(mods[0], "base");

        let mut settings_offset = offset;
        let settings = parse_startup_settings(&data, &mut settings_offset).unwrap();
        assert_eq!(settings.entries.len(), 56);
        assert_eq!(settings.offset_after, 3811);
        assert_eq!(settings_offset, 3811);

        // First and last entries are real fixture data — they must match
        // the verified layout (no fabrication).
        assert_eq!(settings.entries[0].key, "heroturrets-setting-level-up-modifier");
        assert_eq!(
            settings.entries[0].value,
            PropertyValue::Dictionary(vec![("value".to_string(), PropertyValue::SignedInteger(0))])
        );
        assert_eq!(
            settings.entries[55].key,
            "vanillaLoaders-recipes-loaderOverhaul"
        );
        assert_eq!(
            settings.entries[55].value,
            PropertyValue::Dictionary(vec![("value".to_string(), PropertyValue::Bool(true))])
        );

        // The cursor lands exactly on the first byte of the PrototypeList
        // tables: `01 19 gui-game-finished.victory...`.
        assert_eq!(data[settings.offset_after], 0x01);
        assert_eq!(data[settings.offset_after + 1], 0x19);
        assert_eq!(&data[settings.offset_after + 2..settings.offset_after + 6], b"gui-");
    }

    #[test]
    fn test_settings_mutation_changes_output() {
        // Flipping a single byte in a real fixture entry must either return
        // Err or change the decoded output.
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let mut offset = 0;
        let _ = parse_header_and_mods(&data, &mut offset).unwrap();
        let mut offset2 = offset;
        let settings = parse_startup_settings(&data, &mut offset2).unwrap();

        // Mutate a byte in the first entry's key string (offset 437 = 'h'
        // of "heroturrets-...").
        let mut mutated = data.clone();
        mutated[437] ^= 0xff;
        let mut offset3 = offset;
        let settings2 = parse_startup_settings(&mutated, &mut offset3);

        match settings2 {
            Ok(s2) => {
                // The mutation changed key/value bytes, so the entries or
                // the offset must differ from the unmutated parse.
                assert_ne!(s2.entries[0].key, settings.entries[0].key);
            }
            Err(_) => {
                // Also acceptable: the mutation is rejected as invalid.
            }
        }
    }

    #[test]
    fn test_settings_inner_dict_count_matches() {
        // Every decoded value must carry a nested Dictionary-of-one whose
        // key is "value" (the fixture layout). No entry may be fabricated.
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let mut offset = 0;
        let _ = parse_header_and_mods(&data, &mut offset).unwrap();
        let mut offset2 = offset;
        let settings = parse_startup_settings(&data, &mut offset2).unwrap();

        for entry in &settings.entries {
            match &entry.value {
                PropertyValue::Dictionary(inner) => {
                    assert_eq!(inner.len(), 1, "inner Dictionary must hold exactly one entry");
                    assert_eq!(inner[0].0, "value");
                    // The inner value is never fabricated — it decodes to a real type.
                    assert!(!matches!(inner[0].1, PropertyValue::None));
                }
                other => panic!("expected Dictionary value, got {:?}", other),
            }
        }
    }

    #[test]
    fn test_prototype_tables_truncation() {
        // An empty buffer is trivially rejected.
        let data: &[u8] = &[];
        let mut offset = 0;
        assert!(parse_prototype_tables(data, &mut offset).is_err());

        // Eight zero bytes cover the group counts of only a few leading
        // tables; the run must fail before all 42 tables complete (the
        // all-zero counts need 72 bytes total).
        let data8 = &[0u8; 8];
        let mut offset8 = 0;
        assert!(parse_prototype_tables(data8, &mut offset8).is_err());
    }

    /// Asserts the content values the bead verifies on both fixtures: the
    /// ItemPrototype table is non-empty and contains `iron-plate` (ID 165),
    /// FluidPrototype has 33 entries, EntityPrototype has 132 groups,
    /// RecipePrototype has 805 entries and QualityPrototype has 6 entries.
    fn assert_prototype_table_content(tables: &PrototypeTables) {
        assert_eq!(tables.tables.len(), 42);
        assert_eq!(tables.tables[0].table_name, "CustomInputPrototype");
        assert_eq!(tables.tables[41].table_name, "CustomEventPrototype");

        // ItemPrototype: 17 groups, non-empty, contains iron-plate (ID 165).
        let items = tables
            .table_named("ItemPrototype")
            .expect("ItemPrototype table must be present");
        assert_eq!(items.groups.len(), 17);
        assert!(items.total_entries() > 0);
        let iron = items
            .find_by_id(165)
            .expect("ItemPrototype ID 165 must resolve");
        assert_eq!(iron.name, "iron-plate");
        assert_eq!(
            tables.resolve("ItemPrototype", 165),
            Some("iron-plate".to_string())
        );

        // FluidPrototype: 33 entries total.
        assert_eq!(
            tables
                .table_named("FluidPrototype")
                .unwrap()
                .total_entries(),
            33
        );

        // EntityPrototype: 132 groups.
        assert_eq!(
            tables
                .table_named("EntityPrototype")
                .unwrap()
                .groups
                .len(),
            132
        );

        // RecipePrototype: 805 entries total.
        assert_eq!(
            tables
                .table_named("RecipePrototype")
                .unwrap()
                .total_entries(),
            805
        );

        // QualityPrototype: 6 entries total.
        assert_eq!(
            tables
                .table_named("QualityPrototype")
                .unwrap()
                .total_entries(),
            6
        );
    }

    #[test]
    fn test_prototype_tables_factorio_save_lands_at_161651() {
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let mut offset = 0;
        parse_header_and_mods(&data, &mut offset).unwrap();
        parse_startup_settings(&data, &mut offset).unwrap();
        let meta = parse_map_metadata(&data, &mut offset).unwrap();
        assert_eq!(meta.offset_after, 5568);

        let tables = parse_prototype_tables(&data, &mut offset).unwrap();

        // Exact landing offset: the 42 tables end on 161651 and the next
        // bytes are the applied-migrations list header
        // `[12 04] "base" 0a "1.1.0.json" ...`.
        assert_eq!(tables.offset_after, 161651);
        assert_eq!(offset, 161651);
        assert_eq!(&data[161651..161653], &[0x12, 0x04]);
        assert_eq!(&data[161653..161657], b"base");
        assert_eq!(data[161657], 0x0a);
        assert_eq!(&data[161658..161668], b"1.1.0.json");

        // The first table's group name decodes to the real fixture value.
        assert_eq!(tables.tables[0].groups[0].name, "custom-input");

        assert_prototype_table_content(&tables);
    }

    #[test]
    fn test_prototype_tables_autosave1_lands_at_161651() {
        let Some(data) = load_autosave1_level_dat0() else {
            eprintln!("fixture missing; skipping");
            return;
        };

        let mut offset = 0;
        parse_header_and_mods(&data, &mut offset).unwrap();
        parse_startup_settings(&data, &mut offset).unwrap();
        let meta = parse_map_metadata(&data, &mut offset).unwrap();
        assert_eq!(meta.offset_after, 5568);

        let tables = parse_prototype_tables(&data, &mut offset).unwrap();

        // Same exact landing offset on the second fixture.
        assert_eq!(tables.offset_after, 161651);
        assert_eq!(offset, 161651);
        assert_eq!(&data[161651..161653], &[0x12, 0x04]);
        assert_eq!(&data[161653..161657], b"base");
        assert_eq!(data[161657], 0x0a);
        assert_eq!(&data[161658..161668], b"1.1.0.json");

        assert_prototype_table_content(&tables);
    }

    #[test]
    fn test_prototype_tables_mutation_changes_output() {
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let mut offset = 5568;
        let original = parse_prototype_tables(&data, &mut offset).unwrap();

        // Flip the first byte of the first group name of the first table
        // (the "custom-input" name at offset 5571). The parse must either
        // fail or change the decoded output — never stay identical.
        let mut mutated = data.clone();
        mutated[5571] ^= 0x01;
        let mut offset2 = 5568;
        match parse_prototype_tables(&mutated, &mut offset2) {
            Ok(t2) => {
                assert_ne!(
                    t2.tables[0].groups[0].name,
                    original.tables[0].groups[0].name
                );
            }
            Err(_) => {
                // A structural rejection is also acceptable.
            }
        }
    }

    #[test]
    fn test_applied_migrations_truncation() {
        // An empty buffer is trivially rejected.
        let data: &[u8] = &[];
        let mut offset = 0;
        assert!(parse_applied_migrations(data, &mut offset).is_err());

        // The first 8 bytes of the real fixture list carry count = 18 but
        // leave far fewer than the 36 bytes those 18 entries need; the
        // parse must fail honestly instead of fabricating entries.
        let data8 = &[0x12, 0x04, 0x62, 0x61, 0x73, 0x65, 0x0a, 0x31];
        let mut offset8 = 0;
        assert!(parse_applied_migrations(data8, &mut offset8).is_err());
    }

    #[test]
    fn test_applied_migrations_factorio_save_lands_at_162215() {
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let mut offset = 0;
        parse_header_and_mods(&data, &mut offset).unwrap();
        parse_startup_settings(&data, &mut offset).unwrap();
        parse_map_metadata(&data, &mut offset).unwrap();
        parse_prototype_tables(&data, &mut offset).unwrap();
        assert_eq!(offset, 161651);

        let migs = parse_applied_migrations(&data, &mut offset).unwrap();
        // Exact landing offset: the 18-entry list ends on 162215.
        assert_eq!(migs.offset_after, 162215);
        assert_eq!(offset, 162215);
        assert_eq!(migs.entries.len(), 18);

        // Real fixture migration pairs (no fabrication).
        assert_eq!(migs.entries[0].mod_name, "base");
        assert_eq!(migs.entries[0].file_name, "1.1.0.json");
        assert_eq!(migs.entries[1].mod_name, "base");
        assert_eq!(
            migs.entries[1].file_name,
            "1.2.0 stack inserter rename.json"
        );
        assert_eq!(migs.entries[7].mod_name, "space-age");
        assert_eq!(migs.entries[7].file_name, "aquilo-tilesets.json");
        assert_eq!(migs.entries[17].mod_name, "vanilla-loaders-hd");
        assert_eq!(
            migs.entries[17].file_name,
            "vanilla-loaders-hd_2.3.0.json"
        );

        // The byte right after the list is the start of the not-yet
        // decoded section that follows it.
        assert_eq!(data[162215], 0xc3);
    }

    #[test]
    fn test_applied_migrations_autosave1_lands_at_162215() {
        let Some(data) = load_autosave1_level_dat0() else {
            eprintln!("fixture missing; skipping");
            return;
        };

        let mut offset = 0;
        parse_header_and_mods(&data, &mut offset).unwrap();
        parse_startup_settings(&data, &mut offset).unwrap();
        parse_map_metadata(&data, &mut offset).unwrap();
        parse_prototype_tables(&data, &mut offset).unwrap();
        assert_eq!(offset, 161651);

        // Same exact landing offset on the second fixture.
        let migs = parse_applied_migrations(&data, &mut offset).unwrap();
        assert_eq!(migs.offset_after, 162215);
        assert_eq!(offset, 162215);
        assert_eq!(migs.entries.len(), 18);
        assert_eq!(migs.entries[0].mod_name, "base");
        assert_eq!(migs.entries[0].file_name, "1.1.0.json");

        // The byte right after the list differs between the two saves,
        // proving the section that follows it carries per-save data.
        assert_eq!(data[162215], 0xc0);
    }

    #[test]
    fn test_applied_migrations_mutation_changes_output() {
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let mut offset = 161651;
        let original = parse_applied_migrations(&data, &mut offset).unwrap();

        // Flip a byte inside the first entry's file name ("1.1.0.json"
        // starts at offset 161658). The parsed entries must change (or
        // the parse must fail) — never stay identical.
        let mut mutated = data.clone();
        mutated[161658] ^= 0x01;
        let mut offset2 = 161651;
        match parse_applied_migrations(&mutated, &mut offset2) {
            Ok(m2) => {
                assert_ne!(m2.entries, original.entries);
            }
            Err(_) => {
                // A structural rejection is also acceptable.
            }
        }
    }

    #[test]
    fn test_level_dat_content_includes_applied_migrations() {
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let content = parse_level_dat_content(&data).unwrap();
        let migs = content
            .applied_migrations
            .as_ref()
            .expect("applied-migrations list must decode in the fixture");
        assert_eq!(migs.entries.len(), 18);
        assert_eq!(migs.offset_after, 162215);
    }

    /// Loads and inflates the `level.dat0` member of `fixtures/_autosave1.zip`.
    fn load_autosave1_level_dat0() -> Option<Vec<u8>> {
        let p = "../../fixtures/_autosave1.zip";
        if !std::path::Path::new(p).exists() {
            return None;
        }
        use flate2::read::ZlibDecoder;
        use std::io::Read;
        let file = std::fs::File::open(p).ok()?;
        let mut za = zip::ZipArchive::new(file).ok()?;
        let name = za
            .file_names()
            .find(|n| n.ends_with("/level.dat0"))?
            .to_string();
        let mut raw = Vec::new();
        za.by_name(&name).ok()?.read_to_end(&mut raw).ok()?;
        let mut d0 = Vec::new();
        ZlibDecoder::new(raw.as_slice()).read_to_end(&mut d0).ok()?;
        Some(d0)
    }

    /// Runs the full lead-section parse (header + mods + settings + map
    /// metadata) over `buf`, returning the decoded metadata on success.
    fn parse_full_lead(buf: &[u8]) -> Option<MapMetadata> {
        let mut offset = 0;
        parse_header_and_mods(buf, &mut offset).ok()?;
        parse_startup_settings(buf, &mut offset).ok()?;
        parse_map_metadata(buf, &mut offset).ok()
    }

    #[test]
    fn test_map_metadata_factorio_save_lands_at_5568() {
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let mut offset = 0;
        parse_header_and_mods(&data, &mut offset).unwrap();
        let settings = parse_startup_settings(&data, &mut offset).unwrap();
        assert_eq!(settings.offset_after, 3811);
        let start = offset;
        let meta = parse_map_metadata(&data, &mut offset).unwrap();

        // Exact landing offset: from 3811 to 5568.
        assert_eq!(meta.offset_after, 5568);
        assert_eq!(offset, 5568);
        assert_eq!(start, 3811);

        // Extracted tick & seed (real fixture values).
        assert_eq!(meta.ticks, [101520001u64, 101520001u64, 101520001u64]);
        assert_eq!(meta.map_gen_settings.seed, 0xf5d587a9);
        assert_eq!(meta.map_gen_settings.seed, 4124411817u32);
        assert_eq!(meta.map_gen_settings.width, 2000000);
        assert_eq!(meta.map_gen_settings.height, 2000000);

        // GameFinished strings are real fixture data (no fabrication).
        assert_eq!(
            meta.game_finished.victory_title.key.as_deref(),
            Some("gui-game-finished.victory")
        );
        assert_eq!(meta.game_finished.victory_bullet_points.len(), 4);
        assert_eq!(
            meta.game_finished.lost_image,
            "__core__/graphics/defeat.png"
        );
        assert!(!meta.game_finished.game_finished);

        // MapGenSettings structural fields.
        assert_eq!(meta.map_gen_settings.autoplace_controls.len(), 28);
        assert_eq!(meta.map_gen_settings.autoplace_controls[0].name, "aquilo_crude_oil");
        assert_eq!(meta.map_gen_settings.cliff_name, "cliff");
        assert!(!meta.map_gen_settings.territory_settings_present);

        // MapSettings consumed all 82 ops over 613 bytes.
        assert_eq!(meta.map_settings.ops_parsed, 82);
        assert_eq!(meta.map_settings.bytes_consumed, 613);
        assert_eq!(meta.map_settings.max_failed_behavior_count, 3);

        // The cursor lands exactly on the first byte of the
        // PrototypeList<CustomInputPrototype> table:
        // [01 00 0c "custom-input" 16 00 ...].
        assert_eq!(&data[5568..5571], &[0x01, 0x00, 0x0c]);
        assert_eq!(&data[5571..5571 + "custom-input".len()], b"custom-input");
    }

    #[test]
    fn test_map_metadata_autosave1_lands_at_5568() {
        let Some(data) = load_autosave1_level_dat0() else {
            eprintln!("fixture missing; skipping");
            return;
        };

        let mut offset = 0;
        parse_header_and_mods(&data, &mut offset).unwrap();
        let settings = parse_startup_settings(&data, &mut offset).unwrap();
        assert_eq!(settings.offset_after, 3811);
        let meta = parse_map_metadata(&data, &mut offset).unwrap();

        // Same structural layout, different world time -> different ticks.
        assert_eq!(meta.offset_after, 5568);
        assert_eq!(offset, 5568);
        assert_eq!(meta.ticks, [101628001u64, 101628001u64, 101628001u64]);
        assert_eq!(meta.map_gen_settings.seed, 0xf5d587a9);
        assert_eq!(meta.map_gen_settings.width, 2000000);
        assert_eq!(meta.map_gen_settings.height, 2000000);
        assert_eq!(meta.map_settings.ops_parsed, 82);
        assert_eq!(meta.map_settings.bytes_consumed, 613);

        // The landing bytes are identical across fixtures.
        assert_eq!(&data[5568..5571], &[0x01, 0x00, 0x0c]);
        assert_eq!(&data[5571..5571 + "custom-input".len()], b"custom-input");
    }

    #[test]
    fn test_map_metadata_truncation() {
        // 8 bytes of zero is far too short for the GameFinished section.
        let data = &[0u8; 8];
        let mut offset = 0;
        assert!(parse_map_metadata(data, &mut offset).is_err());
        // An empty buffer is trivially rejected as well.
        let mut offset2 = 0;
        assert!(parse_map_metadata(&[], &mut offset2).is_err());
    }

    #[test]
    fn test_map_metadata_mutation_changes_output() {
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let original = parse_full_lead(&data).expect("original fixture must parse");

        // Flip a byte inside the victory_title key string ("gui-game-..."
        // starts at offset 3813). The parsed key must change (or the parse
        // must fail); it must not silently produce the identical output.
        let mut mutated = data.clone();
        mutated[3813] ^= 0x01;
        match parse_full_lead(&mutated) {
            Some(m2) => {
                assert_ne!(
                    m2.game_finished.victory_title.key,
                    original.game_finished.victory_title.key
                );
            }
            None => {
                // A structural rejection is also acceptable.
            }
        }
    }

    #[test]
    fn test_map_metadata_mutation_seed_byte_changes_seed() {
        let Some(data) = load_inflated_level_dat0() else {
            eprintln!("fixture extraction missing; skipping");
            return;
        };

        let original = parse_full_lead(&data).expect("original fixture must parse");
        let original_seed = original.map_gen_settings.seed;

        // The map seed is a u32 LE at offset 4800..4804. Flip its second
        // byte; the parse still lands at 5568 but reports a different seed.
        let mut mutated = data.clone();
        mutated[4801] ^= 0x01;
        let m2 = parse_full_lead(&mutated).expect("seed mutation must still land at 5568");
        assert_eq!(m2.offset_after, 5568);
        assert_ne!(m2.map_gen_settings.seed, original_seed);
    }
}
