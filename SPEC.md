# Factorio Save File Format Specification

## Overview
This document describes the binary format of Factorio save files, which are ZIP archives containing multiple binary and JSON files.

## Archive Structure
Factorio save files are ZIP archives with the following structure:
- `info.json` - Metadata about the save (version, map seed, tick count)
- `level-init.dat` - Initial level data and configuration
- `level.dat0`, `level.dat1`, ... - Chunked level data streams (zlib compressed)
- `script.dat` - Lua script data
- Various locale files in `locale/`

## File Format Analysis

### info.json
- Size: 5 bytes (contains "null\n")
- Appears to be a placeholder or deprecated field

### level-init.dat
- Size: ~717.9KB 
- Contains initialization data for the game world
- Header appears to start with version bytes: `0200 0100 1100 0000 0000`

### level.dat* files
These are chunked binary streams that need investigation:
- Each file starts with zlib compression header
- Contains stream framing and varint-encoded data
- Data appears to be in "SpaceOptimized" format

## Verified Format Facts (worker-6, bead fm-tzy, 2026-11-26)

All facts below were verified against `fixtures/factorio-save.zip` (Factorio 2.1.25,
made by the 2.1.25 headless binary) and the binary's own symbols/disassembly.

### Chunked level.dat stream framing (SOLVED)

* The archive root holds one directory per save-slot name (`_autosave5/`).
* `level.datN` members exist for N = 0..392 (393 chunks). Every member is a single
  zlib (RFC1950) stream (`78 01` magic) that inflates to exactly 1 MiB (1048576
  bytes) except the last chunk, which inflates to 327468 bytes.
* `level.datmetadata` is 8 bytes: `2c ff 84 18 00 00 00 00` = LE u32 magic
  `0x1884ff2c` (411369260) followed by LE u32 `0`. Verified identity:
  `392 * 1048576 + 327468 = 411369260` — the magic word IS the total decompressed
  stream size (fits 29 bits). Bytes 4..8 are 0 here (upper bits/flags, function TBD).
* The logical stream is the concatenation of chunk inflations in **numeric**
  member order (`level.dat0`, `level.dat1`, ...); chunk boundaries are plain 1 MiB
  byte-cuts, NOT record-aligned:
  - `level.dat2`'s tail varint triplets continue cleanly into `level.dat3`'s head,
  - the repeating 47-byte surface record (marker `00 00 00 00 97 0e 0d 06 ...`,
    6 occurrences per early chunk) straddles the dat0->dat1 boundary: dat1's first
    27 bytes are byte-identical to bytes at dat0 offset 1048294, then float
    payloads diverge (different map position).
* Zip member order is arbitrary; sort numerically by extension digits.
* level.dat0 head (decompressed): `02 00 | 01 00 | 18 00` = version triple
  2.1.24, then LE u32 1, then u8-length-prefixed strings "freeplay" and "base"
  (scenario name + starting mod), then a mod/string table whose entries carry a
  6- or 4-byte hash/version payload before each u8-length-prefixed name
  ("base", "elevated-rails", "flib", "game-speed-button", ...
  "space-age", "aai-containers"). Exact table grammar = open question.

### SpaceOptimized varints (encoding confirmed as LEB128; container layout RE'd)

* "SpaceOptimized" is a *container* pattern, not a single varint format: two
  distinct encodings coexist.
  1. `Serialiser::saveSpaceOptimized<T, ID<TilePrototype, u16>>`
     (`0x2270cd0` in the 2.1.25 ELF): after an element-count byte (count < 0xff
     => 1 byte, else `0xff` + 2-byte u16), each element is written as a fixed-size
     LE scalar (`u16` here), followed by a bitset (u64 words) marking non-zero
     entries — `shl %cl,%rsi; or %rsi,(%rax,%rdx,8)` writes element index bits.
  2. The byte-shaped *varint* payloads inside `level.dat*` decode as standard
     LEB128 base-128 little-endian (high bit = continuation). Confirmed on
     `level.dat2` head: repeating triples `01 1b 01 06` -> [1, 27, 1, 6] with
     plausible tile/surface semantics.
* Solidity check passed in Rust: LEB128 decode of dat2[0..4096] yields a
  small-value distribution (0,1,6,7 dominant) consistent with tile data.

### Decompression pipeline (implemented)

`factorio-stream`: `inflate_chunk` (zlib member -> logical bytes),
`ChunkedLevelStream` (lazy numeric-order reader over a fetch closure),
`parse_level_dat_metadata` (magic + size-low u32), plus re-exported LEB128
varint decoders from `factorio-varint` (guarded: rejects input ending
mid-varint and >10-byte varints that would overflow u64).

## fm-2hz Research Notes (worker-6, 2026-11-26)

### Archive inventory (full)

`fixtures/factorio-save.zip` members (under `_autosave5/`): `info.json`
(`null\n`, deprecated), `description.json` (JSON: order/is-main-game/
multiplayer-compatible), `control.lua` (one `require` line), `script.dat`,
`level-init.dat` (735143 B), `level.dat0..392`, `level.datmetadata`,
`locale/<lang>/freeplay.cfg` ×48. Zip member order is arbitrary — sort
`level.datN` numerically by extension digits.

### level.dat0 mod/string tables (partial RE)

After the header (version triple + u32 + "freeplay"/"base" strings): a mod-name
table whose entries end with `[u8 len][name]` and carry a variable-length hash
prefix preceded by flag-ish bytes (`02 01`, `02 03 00`, `00 11`...). Observed 16
mods: base, elevated-rails, flib, game-speed-button, HeroTurretsReduxFork,
Mining_Drones, recycler, quality, RateCalculator, space-age, aai-containers,
Belt_Glow, PlanetsLib, Robot_Battery_Research2, vanilla-loaders-hd,
exotic-industries-loaders-hacky-port. Then a settings table using
**u16-length-prefixed** strings: entries like `[u16 klen][name]
[u8 type][u16...][u32 idx][u8 slen]value`. Exact grammar open.

### level-init.dat (for fm-mb3)

Not wholly compressed. Starts like level.dat0 but u16@4 = 0x0011 (17) vs 0x0018
(24) in level.dat, u32@6 = 0 vs 1. Contains locale-string records
(`19 gui-game-finished.victory 00 00 00 00 1d __core__/graphics/victory.png ...`)
and ends with a u32 index array (values ≤ ~0x1bac ≈ 7084). Header:
`02 00 01 00 11 00 00 00 00 00 08 "freeplay" 04 "base"`.

### SpaceOptimized binary RE (same facts as fm-tzy section above)

## Header Analysis from level-init.dat (first 20 bytes):
```
00000000: 0200 0100 1100 0000 0000 0866 7265 6570  ...........freep
00000010: 6c61 7904                                lay.
```

## Binary Layout of level.dat0 (RE: fm-29e, verified)

### level.dat0 Header Structure (`fixtures/factorio-save.zip` `_autosave5/level.dat0`)

Each `level.datN` zip member is a raw zlib stream (`78 01 ...`). Concatenating all `level.dat0..N` inflated chunks yields the logical `level.dat` stream (see `factorio-stream::read_full_level_stream`).

First bytes of decompressed `level.dat0`:
```
0000: 02 00 01 00 18 00 01 00 00 00 08 66 72 65 65 70  |...........freep|
0010: 6c 61 79 04 62 61 73 65 01 00 00 00 00 00 00 01  |lay.base........|
0020: 02 01 18 00 57 01 00 03 00 00 a0 00 11 04 62 61  |....W.........ba|
0030: 73 65 02 01 18 3d 6d 5c e6 0e 65 6c 65 76 61 74  |se...=m\..elevat|
```

Verified header field order (`parse_save_file_header`):
1. `0x00..0x02` (`u16 LE`): `major` = `2`
2. `0x02..0x04` (`u16 LE`): `minor` = `1`
3. `0x04..0x06` (`u16 LE`): `build/patch` = `24` (`0x0018`; `0x0011` in `level-init.dat`)
4. `0x06..0x0a` (`u32 LE`): `1` (`0` in `level-init.dat`)
5. `0x0a` (`u8` len = `8`): `scenario` = `"freeplay"` (`0x0b..0x13`)
6. `0x13` (`u8` len = `4`): `base_mod` = `"base"` (`0x14..0x18`)

### Mod Table (at `0x2c` in fixture)
- `0x2c` (`u8` / `SpaceOptimized` count = `0x11` = 17 mods):
- Each mod entry: `[u8 name_len][name_utf8][SpaceOptimized/varint version_major][minor][patch][u32_le crc]`
  - Example: `04 "base" 02 01 18 3d 6d 5c e6` (`2.1.24`, CRC `0xe65c6d3d`), `0e "elevated-rails" 02 01 18 3a 6b 2d 55`, `04 "flib" 00 11 02 1d 76 47 cb` (`0.17.2`).
  - Note: version components use Factorio `SpaceOptimized` varint encoding (check `Map.cpp` / `ModVersion` for `0xff`-escaped multi-byte cases).

### Prototype ID Tables (`Map.cpp:2701-3618`, `PrototypeList<T>::savedIDMapping`)
After header, mod table, and startup settings table, `Map::load` deserializes 41 prototype ID mapping tables in this exact order:
1. `CustomInputPrototype`
2. `EquipmentGridPrototype`
3. `ItemPrototype`
4. `CollisionLayerPrototype`
5. `AirbornePollutantPrototype`
6. `TilePrototype`
7. `DecorativePrototype`
8. `TechnologyPrototype`
9. `EntityPrototype`
10. `ParticlePrototype`
11. `RecipeCategory`
12. `ItemSubGroup`
13. `ItemGroup`
14. `FluidPrototype`
15. `VirtualSignalPrototype`
16. `AmmoCategory`
17. `FuelCategory`
18. `ResourceCategory`
19. `EquipmentPrototype`
20. `NamedNoiseFunction`
21. `NamedNoiseExpression`
22. `AutoplaceControl`
23. `DamageType`
24. `RecipePrototype`
25. `ModuleCategory`
26. `EquipmentCategory`
27. `ModSettingPrototype`
28. `TrivialSmokePrototype`
29. `AsteroidChunkPrototype`
30. `QualityPrototype`
31. `SurfacePropertyPrototype`
32. `SpaceLocationPrototype`
33. `SpaceConnectionPrototype`
34. `ProcessionLayerInheritanceGroup`
35. `ProcessionPrototype`
36. `ActiveTriggerPrototype`
37. `ShortcutPrototype`
38. `BurnerUsagePrototype`
39. `SurfacePrototype`
40. `ModData`
41. `CustomEventPrototype`

(See `/home/tim/git/factorio-decompile/src/Map.cpp` lines 2701–3618 for the exact `savedIDMapping` loader calls and entry format.)

## FlowStatistics Binary Layout

### FlowStatistics Structure Overview

From the decompiled C++ source, FlowStatistics is a template class that tracks production and consumption statistics for different prototype types. The key FlowStatistics implementations we're interested in are:

1. `FlowStatistics<IDWithQuality<ID<ItemPrototype,unsigned_short>>,unsigned_long,void>` - Tracks item production/consumption with quality information
2. `FlowStatistics<ID<FluidPrototype,unsigned_short>,double,void>` - Tracks fluid production/consumption
3. `FlowStatistics<ID<EntityPrototype,unsigned_short>,double,void>` - Tracks entity production/consumption

### FlowStatistics Binary Layout Details

Based on the decompiled source code, the FlowStatistics binary layout is as follows:

#### Structure Fields (Offsets in memory)
1. **Header Fields** (0x0 - 0x7F):
   - Multiple Precision objects (8 bytes each) for different time windows
   - Each Precision object contains:
     - `buffer` (pointer to data buffer)
     - `size` (buffer size)
     - `capacity` (buffer capacity)
     - `data` (array of values)

2. **Statistics Fields** (0x80 - 0x3FF):
   - Data structures for various time intervals (rolling buffers)
   - Different precision levels for different time granularities
   - Storage for item/fluid/entity counts over time

3. **Data Storage**:
   - The actual data is stored in buffers that are managed by the Precision objects
   - Each buffer stores counts/flow data for different prototype IDs
   - The buffers are organized as key-value pairs with prototype IDs as keys and counts as values

4. **Layout Analysis**:
   - The class contains 10 Precision objects (at 0x80, 0x100, 0x180, 0x200, 0x280, 0x300, 0x380, 0x400, 0x480, 0x500)
   - Each Precision object manages data for different time intervals
   - The specific time intervals and their resolutions are:
     - 1 tick interval (0x80)
     - 12 ticks interval (0x100)
     - 120 ticks interval (0x180)
     - 1800 ticks interval (0x200)
     - 36000 ticks interval (0x280)
     - 180000 ticks interval (0x300)
     - 720000 ticks interval (0x380)

5. **Data Structure for Flow Statistics**:
   - The actual data structure consists of:
     - A map-like structure where keys are prototype IDs (with quality for items)
     - Values are the accumulated counts/flows for those prototypes
     - The flow data is stored in a buffer that is updated when items are produced/consumed
     - Quality information is encoded in the ID structure

6. **Storage Format**:
   - Prototype IDs are stored in a compressed format (as unsigned_short)
   - For items with quality, the quality information is encoded in the ID
   - For fluids, the fluid ID is stored as an unsigned_short
   - For entities, the entity ID is stored as an unsigned_short
   - The counts are stored as unsigned_long (for items) or double (for fluids/entities)

7. **Binary Format**:
   - The binary layout follows a pattern where:
     - Header fields are initialized to zero
     - The Precision objects are initialized with different buffer sizes for different time granularities
     - The actual data is stored in a dynamic data structure that can be loaded and saved
     - The data structure contains a mapping between prototype IDs and their respective flow counts

8. **Key Details**:
   - Each Precision object manages a specific time resolution
   - The data is stored in a way that allows efficient access to recent flow statistics
   - The class supports both input and output flow statistics (production vs consumption)
   - The quality information for items is stored in a separate ID structure that includes quality flags

The FlowStatistics class is primarily used to track production and consumption of items, fluids, and entities in the game, with data stored in rolling buffers for different time intervals to provide historical flow statistics.

## Open Questions
1. Exact grammar of the level.dat0 string/mod table (hash payload roles).
2. Meaning of `level.datmetadata` bytes 4..8 (always 0 so far).
3. Field semantics of the 47-byte surface record (u32 flags, 2xf32, u32 zero).
4. Where `saveSpaceOptimized` container encoding (bitset + u16 runs) appears
   inside the level stream vs the LEB128 payloads (needs load-side RE:
   `loadSpaceOptimized<unsigned char, ...>`).
5. level-init.dat (717.9 KB, header `02 00 01 00 11 00 00 00 00 00 08 66...` —
   "freep lay" visible) structure: separate bead fm-mb3.

## Surface & Force Binary Layout

### Surface Binary Layout

Surfaces in Factorio save files are represented in the level.dat stream and contain:

1. **Surface header**:
   - Surface ID (u16)
   - Surface name (string)
   - Surface properties (various fields including map generation settings)

2. **Surface data**:
   - Chunk data (1 MiB chunks)
   - Tile data with position and ID information
   - Entity data
   - Various surface-specific structures

3. **Surface structure fields** (from Surface.cpp):
   - Chunk data structures (see `getChunk`)
   - Tile data (see `getEffectiveTileID` and `getBuildableTileToCoverID`)
   - Entity data (see `addEntity`, `setupEntity`, etc.)

4. **Surface binary layout structure** (based on decompiled C++ source):
   - `SurfaceID` (u16)
   - `Name` (std::string)
   - `SurfaceProperties` (various fields including map generation settings)
   - `ChunkData` (variable size)
   - `TileData` (variable size)
   - `EntityData` (variable size)

### Force Binary Layout

Forces are stored in the ForceManager and ForceData structures and contain:

1. **ForceData structure fields** (from ForceData.cpp):
   - Force ID (u8)
   - Force name (string)
   - Force properties (technologies, recipes, etc.)
   - Force statistics (production, consumption, etc.)
   - Force inventory data
   - Force-related containers (logistics, construction, etc.)

2. **Key ForceData fields** (based on decompiled C++ source):
   - `Name` (std::string)
   - `ID` (ForceID)
   - `TechnologyData` (Technologies)
   - `RecipeData` (std::vector<Recipe>)
   - `InventoryData` (LinkedInventories)
   - `LogisticData` (LogisticManager)
   - `ConstructionData` (ConstructionManager)
   - `VisibilityData` (VisibilityData)
   - `EvolutionFactors` (std::map<SurfaceIndex,EvolutionFactors>)
   - `QualityUnlockingData` (std::vector<char>)
   - `SpaceLocationUnlockingData` (std::vector<char>)
   - Various counters and statistics
   - Modifiers and settings

3. **ForceData binary layout** (based on decompiled C++ source):
   - `Name` (std::string, variable length, 0-15 bytes in typical cases)
   - `ID` (u16)
   - `TechnologyData` (Technologies structure)
   - `RecipeData` (std::vector<Recipe>)
   - `InventoryData` (LinkedInventories structure)
   - `LogisticData` (LogisticManager)
   - `ConstructionData` (ConstructionManager)
   - `VisibilityData` (VisibilityData)
   - `EvolutionFactors` (std::map<SurfaceIndex,EvolutionFactors>)
   - `QualityUnlockingData` (std::vector<char>)
   - `SpaceLocationUnlockingData` (std::vector<char>)
   - Various counters and statistics (u32/u64 fields)
   - Modifiers and settings (various flags and values)

The Force structure is typically stored in a vector with index-based access, where the index represents the force ID and the data is accessed through the ForceManager's sorted force data list.

## References
- Factorio save file format documentation (to be determined)
- Existing Factorio modding tools for reference