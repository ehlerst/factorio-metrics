# Factorio Save File Format Specification

## Electric & Logistic Network Binary Layout

This section documents the binary layout of ElectricNetwork and LogisticNetwork structures as found in the Factorio source code.

### ElectricNetwork Binary Layout

Based on the decompiled C++ source from `ElectricNetwork.cpp`, the ElectricNetwork structure has the following key components:

1. **Header Fields** (0x0 - 0x30):
   - `m_nextId` (u64) - Next available ID for network elements
   - `m_id` (u64) - Network identifier
   - Various padding fields

2. **SubNetworks** (0x30 onwards):
   - `m_subNetworks` (vector of ElectricSubNetwork*) - List of subnetworks in the electric network
   - Each ElectricSubNetwork contains:
     - ID information
     - Connection data
     - Power statistics

3. **ElectricNetworkManager Integration**
   - The ElectricNetworkManager stores multiple ElectricNetwork instances
   - Uses a tree structure to manage networks by their IDs

4. **Key Methods** (from ElectricNetworkManager.cpp):
   - `save()` method handles serialization of electric network data
   - `mergeTo()` method combines networks during merging operations

### ElectricNetworkManager Wire Layout (byte-verified, Factorio 2.1.25)

Verified byte-exact by the Python walker `scratch/decode_electric_network.py`
on `fixtures/factorio-save.zip` (section start stream offset 87338127 →
section end 99563792, `net_cnt = 96`) and on `fixtures/_autosave1.zip`
(start 87422723 → end 99698028, `net_cnt = 95`). This is section 9 of the
post-force walk, immediately after section 8 (ScriptRendering).

- `u32 next_id` — the manager's next-id counter.
- `u32 net_cnt` — the number of electric networks.
- Per network (`net_cnt` times):
  - `u8 flag`
  - `u32 sub_cnt` subnetworks; each subnetwork is `u32 + u32`, then 9 ×
    (`SO_u16 group_cnt` energy groups, each with `u32 es_cnt` energy
    sources, each source `8B + SO_u16`).
  - `bool has_stats`; when set, a FlowStatistics record over
    `IDWithQuality` keys (8 Precision blocks + 5 ID maps). Map [2]
    (produced) and map [3] (consumed) values, read as little-endian f64,
    are the energy produced / consumed by the network's entities.
  - 177 trailing bytes.
- Then one (`SO_u32 cnt` + `cnt * 10B`) block per energy group seen, one
  (`SO_u32 cnt` + `cnt * (4B + SO_u16)`) block per energy source seen, and
  a `SO_u32`-counted tail of 28-byte blocks.

`SO_u32` / `SO_u16` are the `Map::save` one-byte-header forms: a header
byte `v`; when `v < 0xff` the value is `v`, otherwise a full LE value
follows the header byte.

Ground truth (`fixtures/factorio-save.zip`): 96 networks, 33 of them with
non-empty produced/consumed maps; grand produced sum ≈
13,390,559,140,179,928 J and grand consumed sum ≈
13,390,559,140,365,740 J.

### LogisticNetwork Binary Layout

Based on the decompiled C++ source from `LogisticNetwork.cpp`, the LogisticNetwork structure has the following key components:

1. **Header Fields** (0x0 - 0x40):
   - Network identification and metadata
   - Statistics tracking fields
   - Various counters and flags

2. **Member Management** (0x40 onwards):
   - `m_members` (IntrusiveSet) - Collection of logistic members in the network
   - `m_requesters` (IntrusiveSet) - Requesting robots
   - `m_deliverers` (IntrusiveSet) - Delivering robots
   - `m_pendingDeliverers` (IntrusiveSet) - Pending deliveries
   - `m_constructionRobots` (IntrusiveSet) - Construction robots
   - `m_idleConstructionRobots` (IntrusiveSet) - Idle construction robots

3. **Supply and Request Management**:
   - `m_supply` - Logistic supply information
   - `m_requests` - Requests for items
   - `m_activeRequestsByItem` - Active requests organized by item type
   - `m_logisticCells` - Cells in the logistics network

4. **Key Methods** (from LogisticNetwork.cpp):
   - `registerLogisticMember()` - Registers a new member in the network
   - `removeLogisticMember()` - Removes a member from the network
   - `isInNetworkArea()` - Checks if a position is within the network area
   - `acquireCell()` - Acquires a cell for the network
   - `releaseCell()` - Releases a cell from the network
   - `collectRadii()` - Collects radius information for logistics cells
   - `updateLogisticRobot()` - Updates robot status in the network

5. **Network Management**:
   - `m_networks` (tree structure) - All networks managed by the LogisticManager
   - `m_cellToNetworkMap` - Mapping from cells to their networks
   - `m_logisticCellAreas` - Areas covered by logistic cells

6. **Robotic Systems**:
   - Various sets for tracking different types of robots:
     - `m_pendingToDeliverRobots`
     - `m_requestingRobots`
     - `m_idleConstructionRobots`
     - `m_stationedLogisticRobots`
     - `m_stationedConstructionRobots`

7. **Statistics and Tracking**:
   - Various counters for robot counts, supply information, and network statistics
   - Flow statistics tracking (similar to ElectricNetwork)

### Key Data Structures in Both Networks

1. **IDWithQuality Structure**:
   - Used for identifying items with quality information
   - Contains item prototype ID and quality data

2. **FlowStatistics Template**:
   - Commonly used in both networks for tracking flow statistics
   - Stores rolling buffers of production/consumption data over time
   - Supports different precision levels for different time granularities

3. **LogisticSupplyItemState**:
   - Tracks supply state for individual items
   - Manages item requests and deliveries

4. **RequestsForItem**:
   - Structure for tracking requests for specific items
   - Used in logistics network management

5. **LogisticCell**:
   - Represents a cell in the logistic network
   - Contains area information and coverage data

These structures are serialized during save file creation and deserialized during load, with careful attention to compatibility between different Factorio versions.

---

## Surface section (bead `fm-5ea`) — decoded

The `FactorioSaveState.surfaces` parser (`save_state/src/surface.rs`) decodes
the 13-section post-force walk (schema sections 1-13) from the first byte after
the ForceManager section and lands byte-exact on Surface[0]'s name. Reference
decoder: `scratch/verify_surface_schema_v2.py`. The walk **starts** at
`ForceManager.offset_after` (`85509826` in `fixtures/factorio-save.zip`,
`85585830` in `_autosave1.zip`) — the first byte of the POST-FORCE
sub-sections — and advances through 12 sub-sections to the Surface pre-headers
(section 13) and Surface[0]'s leading `SO_str` name (`100241311` /
`100371171`). `85509826` is therefore the **walk start**, not the Surface
pre-header location.

Verified byte-exact (walk lands on Surface[0] name `"nauvis"`, 30 surface
pre-header records, cursor ends exactly at the verified offset) on
`factorio-save.zip`, `_autosave1.zip`, `_autosave3.zip`, `_autosave4.zip` and
`_autosave5.zip`. **`_autosave2.zip` is the one autosave the walk does NOT
cover**: its ScriptRendering section (section 8) carries a record type **8**
(stream offset `87307499`) whose payload layout is not in the verified schema
(record types 2 and 9 only), so the parser honestly refuses the walk and reports
0 surfaces for that save rather than fabricate them. Decoding type 8 needs its
`Surface.cpp` layout, which is out of scope here (anti-spin rule).

### Historical negatives (why the section was hard to find)

* The Surface section is **not** at offset `85509826`. That offset is the first
  byte of the POST-FORCE sub-sections (`SO_u32 53461` + exactly 53461 `0x01`
  bytes): `RawPointerToTargetable` / `ElectricNetworkManager` / `FluidBuffer` /
  `HeatBufferGroup` / `Inventory` / `LocalisedString` all run between the
  ForceData section (which ends at `85509826`) and the `Surface::save()` loop.
* The prior session's "region (a)" reading of offset `100241311` is **wrong**.
  Those bytes decode as `SO_str "nauvis"` + `00` (a `LocalisedString`
  `has_key=0`) + `SO_u32 12` + 12 × ( `SO_str resource-name` + 3×`f32` ) — i.e.
  an autoplace-controls list (`coal 4.0/2.0/2.5`, `copper-ore …`, etc.), which is
  a `MapGenSettings`-style autoplace structure, **not** `"12 resources of
  f64 = 32.0"` and **not** a Surface record start. The bytes immediately
  preceding `"nauvis"` (`… 0a 00 00 00 05 00 00 00 00 0a 00 00 00 06 00 00 00
  00`) are a run of `u32` scalars, not a surface count.
* Offset `236848252` is a per-planet **global** list: `SO_u32 count=5` then 5
  records ( `SO_str planet-name` + a fixed 36-byte payload ) in planet-id order
  (`nauvis, vulcanus, gleba, Aquilo, fulgora`). Not name-keyed surfaces.

### Why pattern-scanning cannot locate the section start

* The `SO_str "nauvis"` byte pattern (`06 6e 61 75 76 69 73`) occurs **165**
  times across the stream. `"nauvis"` is used as a surface name, a planet name,
  a per-surface `MapGenSettings` key, a force per-surface-stats key and inside
  space-age space-location "planet" lists (the late-stream hits around
  `359618590 … 404231479` are `["planet"]` / `[parent-planet-name]` lists such as
  `… 06 "planet" 04 00 01 00 06 "nauvis" 02 00 08 "vulcanus" …`), so a
  `<count> + N×name` scan cannot bracket the Surface section.

### Still not decoded within a Surface record

Within a single Surface record, only the leading `SO_str` name is decoded.
The record's embedded per-surface `MapGenSettings`, `NoiseProgram` data and
per-cell tile arrays (tens of MB for the main `nauvis` surface alone) are not
decoded yet, so the walk stops right after Surface[0]'s name and the remaining
29 records' names stay `None` until their full records are decoded.
## Map::save tail field order after applied-migrations (bead `fm-bipo`) — verified on all six fixtures

Independent Python re-walk (`scratch/verify_map_save_field_order.py`,
Factorio 2.1.25) of the `Map::save` tail section — the part of the
level.dat stream that follows the applied-migrations list — on **all six
fixtures** (`factorio-save.zip` = the `_autosave5` save plus
`_autosave1..5.zip`). The walker starts at the applied-migrations
anchor (the literal `SO_u32 18 + SO_str "base" + SO_str "1.1.0.json"`
header at inflated offset **161651 in every fixture**), walks the 18
migration pairs, then follows the documented tail field order and
**lands exactly on the ForceData section start in every save**
(`u32 force_count == 3`, `u8 presence == 1`, `SO_str "player"`).

Section boundaries (inflated-stream offsets, identical across all six
saves except where a save's own counters grow):

| Save              | tail start | counts end | vec2 end | planets end | rails end | ForceData start |
|-------------------|-----------:|-----------:|---------:|------------:|----------:|----------------:|
| factorio-save.zip |     162215 |     162275 |    162366 |      162423 |    262900 |          388480 |
| _autosave1.zip    |     162215 |     162275 |    162366 |      162423 |    262900 |          392034 |
| _autosave2.zip    |     162215 |     162275 |    162366 |      162423 |    262900 |          391243 |
| _autosave3.zip    |     162215 |     162275 |    162366 |      162423 |    262980 |          404317 |
| _autosave4.zip    |     162215 |     162275 |    162366 |      162423 |    262980 |          400680 |
| _autosave5.zip    |     162215 |     162275 |    162366 |      162423 |    262900 |          388480 |

Headline decoded values per save (proving the fields are decoded, not
baked in — the values move with the game state):

| Save              | trains | rail segments | planets | peu groups | active-entity total |
|-------------------|-------:|--------------:|--------:|-----------:|--------------------:|
| factorio-save.zip |     96 |          20093 |       5 |        195 |              19256 |
| _autosave1.zip    |     96 |          20093 |       5 |        195 |              19658 |
| _autosave2.zip    |     96 |          20093 |       5 |        195 |              20139 |
| _autosave3.zip    |    102 |          20109 |       5 |        195 |              19790 |
| _autosave4.zip    |    102 |          20109 |       5 |        195 |              20902 |
| _autosave5.zip    |     96 |          20093 |       5 |        195 |              19256 |

`_autosave3`/`_autosave4` carry 16 extra rail segments (+80 bytes,
which is exactly the `rails_end` difference) and 6 extra trains.
The `factorio-save.zip` row equals the `_autosave5.zip` row because
the zip's level stream **is** the `_autosave5` save.

The 60-byte map-counts block framing is further corroborated by two
invariants across all six saves:

* `counts[1] + counts[2] == 13` in every save (e.g. 5+8, 1+12, 4+9) —
  two counters partitioning a fixed set of 13, so the field boundary
  between them cannot be off by a word.
* `tail_u32s == [32, 5318]` and `tail_u64 == 0x1d02` are
  save-constant (prototype-derived, like the byte-identical region
  162263..262966 documented in bead `fm-6d7`'s notes), while the first
  `u32` counter and the two `u64` counters vary per save — the
  per-save bytes land in the fields the per-save variation says they
  belong to.

Conclusion: the `Map::save` tail field order implemented in
`save_state/src/level_dat.rs::parse_map_tail_sections` (map-counts
block → two map-mod-setting vectors → planets → rail segments →
trains → flag + plannedEntityUpdates/ActiveEntities) is **stable
across all six fixtures** and lands byte-exact on the ForceData
section in each.

## ForceData FlowStatistics (bead `fm-28l`) — decoded

The per-force FlowStatistics (production/consumption item & fluid
counters) live **inside each ForceData record** of the ForceManager
section, immediately after the VisibilityData and the `u32`
spawn-position count. Wire layout (Python-verified on
`fixtures/factorio-save.zip` AND `fixtures/_autosave1.zip`; reference
decoder: `/home/tim/.gemini/antigravity-cli/brain/bd80a067-5a76-
4899-b2ef-3d2514fae036/scratch/decode_forcedata.py`):

```
SO_u32 fs_cnt                     (= 30 surfaces in the verified saves)
for si in 0..fs_cnt:
    bool has_item_flow            -> FlowStatistics<IDWithQuality<ItemPrototype>, u64>
    bool has_fluid_flow           -> FlowStatistics<FluidPrototype, f64>
    bool has_entity_build_flow    -> FlowStatistics<IDWithQuality<EntityPrototype>, u64>
    bool has_entity_kill_flow     -> FlowStatistics<IDWithQuality<EntityPrototype>, u64>
```

Each `FlowStatistics` record is **8 Precision blocks followed by 5
IDMap blocks**:

* Precision block = 3 × ( `u32 LE` count + count × ( key + `u16 LE n`
  + `n*4B + 8B` ) ). The per-entry values are consumed structurally; the
  counters this decoder exposes live in the ID maps.
* Key = `IDWithQuality`: `u16 LE` prototype id plus one quality byte
  **only when the id is non-zero** (item/entity flow). Fluid-flow keys
  are bare `u16` ids.
* IDMap block = `SO_u32` count + count × ( key + 8B little-endian
  value ). In wire order the five maps are:
  * [0] f64 input-rate map
  * [1] f64 output-rate map
  * [2] input / **produced** totals — u64 counters for item/entity
    flow, f64 counters for fluid flow
  * [3] output / **consumed** totals — same type rule as [2]
  * [4] storage / other totals

Ground truth, player force surface 0 (Nauvis), item-flow maps [2]/[3]:

| fixture             | produced entries | produced sum | consumed entries | consumed sum |
|---------------------|------------------|--------------|------------------|--------------|
| factorio-save.zip   | 771              | 6,840,113,753 | 645             | 6,725,887,461 |
| _autosave1.zip      | 771              | 6,857,778,205 | 645             | 6,741,732,440 |

Rust decoder: `save_state/src/flow_statistics.rs::parse_flow_record`
(called from `force.rs::parse_force_data`); the decoded ID maps land in
`Force.flow_statistics` (one `SurfaceFlowStatistics` per surface) and
are surfaced at the save level as
`FactorioSaveState.flow_statistics` (`FlowStatistics.forces[*]`), with
`total_produced()` / `total_consumed()` summing the item-flow maps
[2]/[3] over every force and surface. The decoded produced/consumed entry
counts are non-zero on every autosave and differ across
`_autosave1..5.zip` (counters accumulate between autosaves — asserted
as at least two distinct values across the five saves in
`metrics/tests/autosave_verification.rs`).

## Logistic network sections (bead `fm-ucr`) — decoded from the ForceData record

`FactorioSaveState.logistic_networks` is **populated**. The
`LogisticNetworkManager` section does **not** live in the Surface record
(an earlier hypothesis that it sits after a surface's MapGenSettings /
NoiseProgram / SurfaceData payload was wrong). It sits **inside each
ForceData record** of the ForceManager section, immediately after the
ResearchManager block and **before** the ConstructionManagers /
SpacePlatforms sections — exactly the position
`save_state/src/force.rs::read_logistic_managers` consumes. That
consumption is byte-verified: the ForceManager section lands exactly on
offset **85509826** in `fixtures/factorio-save.zip` (and **85585830** in
`fixtures/_autosave1.zip`), a boundary asserted by the force-section
tests, so the manager wire layout needed no separate Mayor offsets.

### Wire layout (Python-verified + Rust byte-exact)

Reference decoder: `scratch/fm-ucr_session5_logistic.py` (replicates the
force.rs record-prefix walk, then reads the manager section with real
semantics; agrees with the Rust parser on both fixtures).

```
u32 LE lm_count                     (managers; presence-gated)
for _ in 0..lm_count:
    u8 has_lm                       (0 -> manager absent, skip)
    if has_lm:
        SO_u32 rob_cnt + rob_cnt bytes        (robot ids)
        IntrusiveList_2b                     (targeter list)
        u32 LE net_cnt
        for _ in 0..net_cnt:                  (LogisticNetwork objects)
            u32 LE net_id
            SO_str net_name                   ("" in the verified saves)
            12 bytes (3 x u32)                (network scalars)
            LogisticSupply                    (u16 count + entries)
            SO_u32 ent_cnt + ent_cnt bytes
            SO_u32 nrob_cnt + nrob_cnt bytes
            6 x IntrusiveList_2b
            SO_u32 req_cnt                     (request entries)
            req_cnt x IDWithQuality
            req_cnt x (3 x IntrusiveList_2b)
```

`LogisticNetwork.id` = `net_id`; `supply_count` = the LogisticSupply
entry count; `request_count` = `req_cnt`. Decoded per force into
`Force.logistic_networks`, then flattened across all forces into
`FactorioSaveState.logistic_networks` in `parser/src/lib.rs`.

### Ground truth

| fixture           | player-force networks | first manager net ids                 | network id 4 (supply, request) |
|-------------------|-----------------------|---------------------------------------|--------------------------------|
| factorio-save.zip | 16                    | 8837, 12746, 12747, 12872, 13300, 4   | (869, 143) |
| _autosave1.zip    | 16 (identical ids)    | same as above                         | (869, 143) |

Across `_autosave1..5.zip` the decoded totals differ per save (bead
`fm-ucr`, asserted in `metrics/tests/autosave_verification.rs`) —
requests 384/358/358/345/341, supplies 2735/2739/2669/2739/2725 —
proving the values are decoded, not baked in.

### Per-surface `MapGenSettings` — byte-verified (session 2026-12-05)

Reference decoder: `scratch/verify_surface_mapgen.py` (run on BOTH
`fixtures/factorio-save.zip` and `fixtures/_autosave1.zip`; the two
saves agree on structure and on every map-identity value).

The per-surface `MapGenSettings` uses the **same field order** as the
globally verified `MapGenSettings`
(`save_state/src/level_dat.rs::parse_map_metadata`) but with the
Map::save-region **SO_ encodings** (one-byte lengths, `0xFF` escape).

`fixtures/factorio-save.zip` (absolute stream offsets):

| Offset      | Field                                             | Value |
|-------------|---------------------------------------------------|-------|
| 100241311   | `SO_str` surface name                             | `"nauvis"` |
| 100241318   | `u8` LocalisedString mode                         | `0` (plain) |
| 100241319   | `SO_u32` resource-autoplace count                 | 12 |
| 100241320   | 12 × (`SO_str` resource + 3 × `f32`)              | `coal 2/3/6` … `water 1/1/1` (ends 100241581) |
| 100241582   | `SO_u32` per-type autoplace-group count           | 3 |
| 100241583   | group 0: `SO_str` category + `u8` flag(=1) + `SO_u32` n + n × (`SO_str` + 3×`f32`) | `"decorative"`, n=34, all 1/1/1 (`brown-asterisk` … `white-desert-bush`) |
| …           | group 1 `"entity"` (n=10), group 2 `"tile"` (n=21) | all 1/1/1 (groups end at 100243178) |
| 100243179   | `u8` default_all                                  | 0 |
| 100243180   | `u32` seed                                        | **4124411817** (= global region ✓) |
| 100243184   | `u32` width                                       | **2000000** (= global ✓) |
| 100243188   | `u32` height                                      | **2000000** (= global ✓) |
| 100243192   | `MapPos` area_lt (`0x7FFF` tag = abs i32 pair)    | **(-57344, -57344)** (= global ✓) |
| 100243202   | `MapPos` area_rb                                  | **(57344, 57344)** (= global ✓) |
| 100243212   | 2 × `u16` flags                                   | **(0, 32769)** (= global ✓) |
| 100243216   | `f32` starting_area_size                          | **1.0** (= global ✓) |
| 100243220   | `u8` peaceful, `u8` no_enemies                    | 0, 0 (= global ✓) |
| 100243222   | `SO_u32` starting-points count + count × `MapPos` | 1 × abs(0,0) |
| 100243233   | `SO_u32` property-expr count + pairs              | 0 |
| 100243234   | `SO_str` cliff base name + `SO_str` per-surface cliff resource | `"cliff"` + `"nauvis_cliff"` |
| 100243253   | 4 × `f32` cliff params                            | 10.0, 40.0, 0.0, 1.0 |
| 100243269   | `u8` territory?                                   | 0 (**UNVERIFIED** — may belong to the next section) |

`fixtures/_autosave1.zip`: identical layout, Surface[0] name at
**100371171**, resource controls end at 100371441, per-type groups end
at 100373038, MapGenSettings ends at **100373130**. The 48 bytes after
the groups are **byte-identical** to the factorio-save.zip copy.

### UNVERIFIED boundary (anti-spin stop point)

Absolute offset **100243270** (`fixtures/factorio-save.zip`)/
**100373130** (`fixtures/_autosave1.zip`). Bytes (identical in both
saves):

```
ff c2 8e 00 00 a4 00 00 00 ff 29 04 00 00 1f 50 00 00 00 00 00 00
01 00 00 00 33 33 33 3f 3f be b1 fc ee 00 00 80 40 ab aa 2a 3e
ab aa 2a 3f 00 00 00 00
```

The tail floats (`1.5`, `≈0.823`, `2.0`, `1/6`, `7/6`) strongly
resemble `NoiseProgram` octave parameters, but the framing (whether the
`u8 territory` byte belongs to `MapGenSettings`, the vector count
encoding, octave layout) is NOT verified. Everything from here to the
end of the stream (≈311 MB: NoiseProgram → `SurfaceData` tilemaps +
entities) remains undecoded. Note the `LogisticNetworkManager` section
is **not** in this stream tail — it is in the ForceData record (top of
this section).

Also verified earlier (Python, `scratch/peek_regions.py` /
`scratch/recon_tail.py`):

* `fixtures/factorio-save.zip`: inflated stream length **411369260**
  bytes (393 `level.datN` members).
* The stream tail (final 516 bytes, `411368744..411369260`) is a run of
  small `u32 LE` values (last 16 bytes: `1a 73 0c 00 69 23 29 00 e4
  c7 0b 00 9b cd 21 00`) — an array inside a late Surface record, not a
  manager header.

No byte-verified `NoiseProgram` / `SurfaceData` wire layout exists in
this repository yet (they live in the multi-hundred-megabyte Surface
record, after the per-surface MapGenSettings above), so the Surface
record's payload after its name stays undecoded. The old stub decoder
that read the stream's 10-byte version prologue and reported it as
"logistic network data" was removed in an earlier session (it decoded
nothing of a logistic section). The `LogisticNetworkManager::save` wire
layout, by contrast, IS fully decoded — but from the ForceData record
(top of this section), not from the Surface record (bead `fm-ucr`).
