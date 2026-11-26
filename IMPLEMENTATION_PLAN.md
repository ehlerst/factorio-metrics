# Implementation Plan: Factorio Metrics Parser

## Goal
Implement actual parsing of Factorio save files to extract rich game state metrics for Prometheus export.

## Current State
- Project has proper Rust workspace structure with crates for archive, stream, varint, metadata, save_state
- Core infrastructure (stream framing, varint decoding) already implemented
- Basic API exists but incomplete implementation of actual data extraction

## Key Implementation Areas

### 1. Level.dat Stream Parsing
Based on SPEC.md, the level.dat streams contain:
- SpaceOptimized varint-encoded binary structures 
- Flow statistics (production/consumption)
- Electric network data
- Logistic network data
- Surface/force information
- Train/fluid/entity counts

### 2. Implementation Strategy

#### Phase 1: Basic Functionality
- Implement proper parsing of level-init.dat to extract metadata
- Ensure version, map seed, tick information extraction works correctly
- Create placeholder structures for all metrics that will be extracted

#### Phase 2: Rich Metrics Extraction
- Implement binary parsing logic for level.dat streams to extract:
  - Production/consumption statistics from flow_statistics 
  - Electric network power usage/production data
  - Logistic network request/supply counts
  - Surface terrain and entity information
  - Force research and tech progress

#### Phase 3: Prometheus Exporter
- Implement metrics collection that matches graftorio2 format
- Create proper metric types and naming conventions

## Current Work Focus
Based on the existing codebase, I need to:
1. Complete the `parse_level_content` function in parser/src/lib.rs 
2. Implement actual binary parsing of level.dat streams (not just placeholder data)
3. Extract meaningful game state information from the binary structures

The current implementation shows that most of the infrastructure is already there - I need to fill in the gaps with actual binary parsing logic.