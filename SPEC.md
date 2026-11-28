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