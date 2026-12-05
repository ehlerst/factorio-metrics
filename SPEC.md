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

## Logistic network sections (bead `fm-ucr`) — NOT yet decoded

`FactorioSaveState.logistic_networks` stays **empty**. The per-surface
`LogisticNetworkManager` sections are NOT among the byte-verified
post-force walk sections 1-12 (that walk is byte-exact end to end and
lands on Surface[0]'s name, so there is no undecoded gap between the
ForceManager section and the Surface records) and they are not in the
decoded `Map::save` tail (offsets `162215..388480` in
`fixtures/factorio-save.zip`, fully walked: map counts, mod settings,
per-planet list, TrainManager). They therefore live **inside each
Surface record**, after that surface's name, LocalisedString,
MapGenSettings, NoiseProgram and SurfaceData payload — i.e. inside the
multi-hundred-megabyte region this crate does not walk yet.

Verified boundaries of the undecoded region (Python,
`scratch/peek_regions.py` / `scratch/recon_tail.py`):

* `fixtures/factorio-save.zip`: inflated stream length **411369260**
  bytes (393 `level.datN` members). The undecoded region starts at
  offset **100241318** — the first byte after Surface[0]'s name
  `SO_str "nauvis"` (name at `100241311`, see the Surface section
  above) — and runs to the end of the stream.
* The first bytes of the region (`100241318`) decode as
  LocalisedString mode `00` + `SO_u32 12` + 12 × ( `SO_str`
  resource-name + 3 × `f32` ) autoplace-control entries
  (`coal 4.0/2.0/2.5`, `copper-ore …`, `nauvis_cliff …`,
  `starting …`) — the `MapGenSettings`-style autoplace list, i.e. the
  start of Surface[0]'s MapGenSettings payload, NOT a
  LogisticNetworkManager header.
* The stream tail (final 516 bytes, `411368744..411369260`) is a run of
  small `u32 LE` values (last 16 bytes: `1a 73 0c 00 69 23 29 00 e4
  c7 0b 00 9b cd 21 00`) — an array inside a late Surface record, not a
  manager header.
* `fixtures/_autosave1.zip`: the same region starts at offset
  **100371178** (right after Surface[0]'s name).

No byte-verified `Surface::save` / `LogisticNetworkManager::save` wire
layout exists in this repository, so the old stub decoder that read the
stream's 10-byte version prologue and reported it as "logistic network
data" was removed (it decoded nothing of the section). Decoding the
real section requires the Mayor's Python-verified byte offsets for the
`Surface::save` walk (name → MapGenSettings → NoiseProgram →
SurfaceData → LogisticNetworkManager) on `fixtures/factorio-save.zip`
and `fixtures/_autosave1.zip` (bead `fm-ucr`).
