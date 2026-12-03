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

## Surface section status (bead `fm-5ea`) — NOT yet decoded

The `FactorioSaveState.surfaces` parser (`save_state/src/surface.rs`) is still an
honest stub: it does not decode any Surface record and reports an empty vector.
This section records what was verified byte-exact on `fixtures/factorio-save.zip`
(411,369,260-byte inflated level stream) so the section can be resumed without
re-deriving the negatives below.

### What is NOT true (debunked hypotheses)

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

### What is still required to decode surfaces

1. The `Surface::save()` field layout from the decompiled `Surface.cpp`
   (name is field 0 = `SO_str`; it then embeds per-surface `MapGenSettings`,
   `NoiseProgram` data and the per-cell tile arrays, which for the main
   `nauvis` surface alone are tens of MB).
2. The exact stream offset where `Map::save()` writes the `SO_u32 surface_count`
   (it runs after ForceData + the post-force sub-sections, i.e. well past
   `85509826`, in the upper half of the ~411 MB stream).

Both require the decompiled source reference, which the current worker session
is not permitted to consult (anti-spin rule). The parser therefore stays an
honest empty-vector stub until that pre-verification lands.