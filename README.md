# factorio-metrics

This project implements a standalone **Rust** Factorio binary save-file parser and Prometheus metrics exporter.

## Goal
Build a Rust-based Factorio save file parser that can extract factory/game metrics directly from `.zip` save files without stalling Factorio game ticks via Lua (`graftorio2`).

## Architecture
The project uses a Cargo workspace with the following crates:
- `archive` - ZIP archive handling and member access
- `stream` - Level.dat stream framing and SpaceOptimized varint decoding  
- `varint` - LEB128 varint decoding utilities
- `metadata` - Parsing of info.json, description.json, level-init.dat
- `save_state` - Data structures for save state representation
- `parser` - Main parser that orchestrates the other components

## Key Features
1. Parses ZIP save files and extracts metadata (version, map seed, tick count)
2. Decompresses and processes chunked level.dat streams 
3. Decodes SpaceOptimized varints and binary structures
4. Extracts rich game state metrics for Prometheus export
5. Matches graftorio2-style metric naming conventions

## Current Status
- Core parsing infrastructure verified (archive, stream, metadata)
- Test fixtures successfully parsed
- Ready for implementation of actual game state extraction functionality

## Implementation Plan
The project is structured to extract meaningful game metrics from Factorio save files including:
- Production/consumption statistics (flow_statistics)
- Electric network data (power consumption/production)
- Logistic network data (request/supply counts)  
- Surface and force information
- Train/fluid/entity counts

The actual implementation of this functionality is underway.