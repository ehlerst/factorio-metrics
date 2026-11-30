# factorio-metrics

A standalone **Rust** Factorio binary save-file parser and Prometheus metrics exporter.

## Overview

factorio-metrics is a fast, efficient tool that extracts factory and game metrics directly from Factorio `.zip` save files without requiring Lua scripts or `graftorio2`. It parses the binary save format to provide real-time metrics via Prometheus, avoiding any performance impact on Factorio game ticks.

## Key Features

- **Standalone Rust Implementation**: Pure Rust parser with no external dependencies
- **Binary Save Format Parsing**: Directly reads `.zip` save files without Lua/graftorio2
- **Rich Metrics Extraction**: Parses metadata, mods, prototypes, surfaces, forces, and game state
- **Prometheus Exporter**: Exposes metrics via `/metrics` endpoint for monitoring
- **Performance Optimized**: Zero impact on Factorio server performance

## What It Parses

The parser extracts the following from Factorio save files:

1. **Save Metadata**: Version, map seed, tick count, playtime
2. **Mod Information**: List of installed mods and their versions
3. **Prototype IDs**: Game object definitions and IDs
4. **Surfaces**: All game surfaces with their properties
5. **Forces**: Player and AI forces with their data
6. **Flow Statistics**: Production/consumption metrics
7. **Electric Networks**: Power generation and consumption
8. **Logistic Networks**: Request/supply counts for logistics
9. **Train/Fluid/Entity Counts**: Various game object counts

## Installation

### From GitHub Releases

Download the latest release from [GitHub Releases](https://github.com/ehlerst/factorio-metrics/releases):

```bash
# Download and extract
wget https://github.com/ehlerst/factorio-metrics/releases/latest/download/factorio-metrics-linux-x64.tar.gz
tar -xzf factorio-metrics-linux-x64.tar.gz

# Install systemd service (optional)
sudo cp factorio-metrics.service /etc/systemd/system/
sudo systemctl enable --now factorio-metrics-exporter
```

### Building from Source

```bash
# Clone the repository
git clone https://github.com/ehlerst/factorio-metrics.git
cd factorio-metrics

# Build release version
cargo build --release

# The binary will be at target/release/factorio-metrics-exporter
```

## Usage

### Command Line Options

```bash
# Parse a save file and output metrics
factorio-metrics-exporter /path/to/save.zip

# Run with Prometheus exporter on port 9100
factorio-metrics-exporter --port 9100 /path/to/save.zip

# Watch directory for new save files
factorio-metrics-exporter --watch /path/to/saves/
```

### Example Prometheus Output

```
# HELP factorio_save_version Factorio save version
# TYPE factorio_save_version gauge
factorio_save_version{version="2.1.25"} 1

# HELP factorio_flow_statistics_production Production rate (items/sec)
# TYPE factorio_flow_statistics_production gauge
factorio_flow_statistics_production{type="iron-ore",force="player"} 42.0

# HELP factorio_electric_network_power_consumption Power consumption (MW)
# TYPE factorio_electric_network_power_consumption gauge
factorio_electric_network_power_consumption{force="player"} 15.3
```

## Architecture

The project uses a Cargo workspace with the following crates:

- `archive` - ZIP archive handling and member access
- `stream` - Level.dat stream framing and SpaceOptimized varint decoding  
- `varint` - LEB128 varint decoding utilities
- `metadata` - Parsing of info.json, description.json, level-init.dat
- `save_state` - Data structures for save state representation
- `parser` - Main parser that orchestrates the other components
- `metrics` - Prometheus metrics exporter implementation

## Implementation Status

The parser is actively being developed and currently supports:

- ZIP archive handling
- Metadata parsing (info.json, level-init.dat)
- Stream framing and SpaceOptimized varint decoding
- Basic game state extraction

## Contributing

Contributions are welcome! Please see the [CONTRIBUTING.md](CONTRIBUTING.md) file for more information.

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.