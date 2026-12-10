# factorio-metrics

**A fast, standalone Rust Factorio save-file parser and Prometheus metrics exporter.**

factorio-metrics reads a Factorio `.zip` save file directly from disk and
exports factory and game metrics to Prometheus — with **no in-game Lua, no
mod, and no game-tick stalls**. It is an out-of-process alternative to
in-game exporter mods like graftorio2, which run Lua inside Factorio on
every tick and consume server UPS.

## Why?

In-game exporters attach to the running game and add per-tick Lua work,
which can stall game ticks on busy multiplayer servers. factorio-metrics
works entirely from the save file on disk:

- Decodes Factorio's raw binary save format directly (`SpaceOptimized`
  varints, chunked `level.dat` streams) — no Factorio runtime, no Lua.
- Zero in-game CPU usage: safe to run alongside live multiplayer servers.
- The exporter watches the save file and re-parses only when the file's
  modification time or length changes.
- A ~106 MB backup-style save (≈ 400 MB inflated level stream) parses in
  about 2 seconds in release mode.

## What it parses

Verified against real Factorio 2.1 saves (including a Space Age save with
30 surfaces, 17 mods and ~95 electric networks):

| Section | Details |
|---|---|
| Save metadata | `level-init.dat` version words, level stream size and chunk count, `description.json` |
| Mods | Mod table decoded from `level.dat0` (mod count and names) |
| Prototype IDs | All 42 prototype ID-mapping tables (items, fluids, recipes, entities, ...) |
| Surfaces | Per-surface records (count, names) |
| Forces | All `ForceData` records (names, flow statistics, logistic networks) |
| Flow statistics | Per-force production/consumption ID maps for items, fluids and entities |
| Electric networks | The `ElectricNetworkManager` section: network count plus produced/consumed power per network |
| Logistic networks | Each `ForceData` record's `LogisticNetworkManager` section: request/supply counts per network |

Everything is decoded sequentially from the raw bytes. Sections whose
layout is not decoded yet are reported as empty or `0` — **never
fabricated**. See [SPEC.md](SPEC.md) for the byte-verified wire layouts and
decode status.

## Installation

### From GitHub Releases (recommended)

Download the latest assets from the
[Releases page](https://github.com/ehlerst/factorio-metrics/releases):

| Asset | Contents |
|---|---|
| `factorio-metrics-exporter_x86_64.deb` | Debian/Ubuntu package (x86_64) |
| `factorio-metrics-exporter_aarch64.deb` | Debian/Ubuntu package (ARM 64-bit) |
| `factorio-metrics-exporter-x86_64-linux.tar.gz` | Plain binary (x86_64) |
| `factorio-metrics-exporter-aarch64-linux.tar.gz` | Plain binary (ARM 64-bit) |

Releases are built automatically by GitHub Actions whenever a `v*` tag is
pushed.

### Debian / Ubuntu (`.deb`)

```bash
sudo dpkg -i factorio-metrics-exporter_x86_64.deb
sudo systemctl enable --now factorio-metrics-exporter
```

The package installs `/usr/bin/factorio-metrics-exporter` and a systemd
service. The exporter then watches its default save path
(`/opt/factorio/saves/_autosave1.zip`) and serves metrics on port `9105`.

### Manual install (plain binary)

```bash
# From the tarball (the binary lives in an architecture-named directory)
tar -xzf factorio-metrics-exporter-x86_64-linux.tar.gz
sudo install -m 0755 x86_64/factorio-metrics-exporter /usr/local/bin/

# Service unit + options template (from this repository)
sudo cp factorio-metrics-exporter.service /etc/systemd/system/
sudo cp factorio-metrics-exporter.default /etc/default/factorio-metrics-exporter

# Point the exporter at your save file(s)
sudo nano /etc/default/factorio-metrics-exporter

sudo systemctl daemon-reload
sudo systemctl enable --now factorio-metrics-exporter
```

`/etc/default/factorio-metrics-exporter` sets the
`FACTORIO_METRICS_EXPORTER_OPTS` option string used by the service unit:

```bash
FACTORIO_METRICS_EXPORTER_OPTS="--save-path /opt/factorio/saves/_autosave1.zip"

# Prometheus port
#FACTORIO_METRICS_EXPORTER_OPTS="$FACTORIO_METRICS_EXPORTER_OPTS --prom-port 9105"

# OTLP endpoint (optional)
#FACTORIO_METRICS_EXPORTER_OPTS="$FACTORIO_METRICS_EXPORTER_OPTS --otlp-endpoint http://localhost:4318/v1/metrics"

# Polling interval in seconds
#FACTORIO_METRICS_EXPORTER_OPTS="$FACTORIO_METRICS_EXPORTER_OPTS --interval 15"
```

### Building from source

Requires a stable Rust toolchain and a C compiler (for the `zstd`
dependency):

```bash
git clone https://github.com/ehlerst/factorio-metrics.git
cd factorio-metrics/factorio-parser
cargo build --release
# Binary: target/release/factorio-metrics-exporter
```

## Usage

```bash
factorio-metrics-exporter --save-path /opt/factorio/saves/_autosave1.zip
```

| Option | Default | Description |
|---|---|---|
| `--save-path <PATH>` | `/opt/factorio/saves/_autosave1.zip` | Save file to watch. Re-parsed whenever its modification time or length changes. |
| `--prom-port <PORT>` | `9105` | Port for the Prometheus `/metrics` HTTP endpoint. |
| `--interval <SECONDS>` | `15` | How often the save file is checked for changes. |
| `--otlp-endpoint <URL>` | _(none)_ | Optional OTLP/HTTP JSON push target (`http://host[:port]/path`, e.g. `http://localhost:4318/v1/metrics`). After each successful re-parse the same metric families served on `/metrics` are `POST`ed to this endpoint as OTLP JSON. Only plain `http://` is supported. |

The exporter serves Prometheus text exposition format on
`GET /metrics` and answers anything else with `404`.

### Prometheus scrape configuration

```yaml
scrape_configs:
  - job_name: factorio
    static_configs:
      - targets: ["localhost:9105"]
```

## Metrics

| Metric | Type | Description |
|---|---|---|
| `factorio_current_tick` | gauge | Current tick |
| `factorio_electric_network_count` | gauge | Number of electric networks |
| `factorio_flow_consumption_entries` | gauge | Number of consumption flow entries |
| `factorio_flow_consumption_total` | gauge | Sum of consumption amounts |
| `factorio_flow_production_entries` | gauge | Number of production flow entries |
| `factorio_flow_production_total` | gauge | Sum of production amounts |
| `factorio_force_count` | gauge | Number of forces |
| `factorio_force_space_platforms_total` | gauge | Number of space platforms across all forces |
| `factorio_level_init_bytes` | gauge | Number of level-init bytes carried by the parsed state |
| `factorio_level_stream_chunks` | gauge | Number of `level.datN` chunk members in the stream |
| `factorio_level_stream_size_bytes` | gauge | Total inflated level stream size in bytes |
| `factorio_logistic_network_count` | gauge | Number of logistic networks |
| `factorio_map_seed` | gauge | Map seed |
| `factorio_mods_total` | gauge | Number of mods in the decoded mod table |
| `factorio_saves_parsed_total` | counter | Total number of saves parsed |
| `factorio_surface_count` | gauge | Number of surfaces |
| `factorio_total_logistic_requests` | gauge | Total logistic requests |
| `factorio_total_logistic_supplies` | gauge | Total logistic supplies |
| `factorio_total_power_consumption` | gauge | Total power consumption |
| `factorio_total_power_production` | gauge | Total power production |
| `factorio_version_build` | gauge | Level-init version build |
| `factorio_version_major` | gauge | Level-init version major |
| `factorio_version_minor` | gauge | Level-init version minor |

### Example output

Real output from scraping the exporter pointed at a Space Age save:

```
# HELP factorio_current_tick Current tick
# TYPE factorio_current_tick gauge
factorio_current_tick 0
# HELP factorio_electric_network_count Number of electric networks
# TYPE factorio_electric_network_count gauge
factorio_electric_network_count 95
# HELP factorio_flow_consumption_entries Number of consumption flow entries
# TYPE factorio_flow_consumption_entries gauge
factorio_flow_consumption_entries 1779
# HELP factorio_flow_consumption_total Sum of consumption amounts
# TYPE factorio_flow_consumption_total gauge
factorio_flow_consumption_total 13502488916
# HELP factorio_flow_production_entries Number of production flow entries
# TYPE factorio_flow_production_entries gauge
factorio_flow_production_entries 2266
# HELP factorio_flow_production_total Sum of production amounts
# TYPE factorio_flow_production_total gauge
factorio_flow_production_total 14039108763
# HELP factorio_force_count Number of forces
# TYPE factorio_force_count gauge
factorio_force_count 3
# HELP factorio_force_space_platforms_total Number of space platforms across all forces
# TYPE factorio_force_space_platforms_total gauge
factorio_force_space_platforms_total 25
# HELP factorio_level_init_bytes Number of level-init bytes carried by the parsed state
# TYPE factorio_level_init_bytes gauge
factorio_level_init_bytes 735143
# HELP factorio_level_stream_chunks Number of level.datN chunk members in the stream
# TYPE factorio_level_stream_chunks gauge
factorio_level_stream_chunks 393
# HELP factorio_level_stream_size_bytes Total inflated level stream size in bytes
# TYPE factorio_level_stream_size_bytes gauge
factorio_level_stream_size_bytes 411785302
# HELP factorio_logistic_network_count Number of logistic networks
# TYPE factorio_logistic_network_count gauge
factorio_logistic_network_count 16
# HELP factorio_map_seed Map seed
# TYPE factorio_map_seed gauge
factorio_map_seed 0
# HELP factorio_mods_total Number of mods in the decoded mod table
# TYPE factorio_mods_total gauge
factorio_mods_total 17
# HELP factorio_saves_parsed_total Total number of saves parsed
# TYPE factorio_saves_parsed_total counter
factorio_saves_parsed_total 1
# HELP factorio_surface_count Number of surfaces
# TYPE factorio_surface_count gauge
factorio_surface_count 30
# HELP factorio_total_logistic_requests Total logistic requests
# TYPE factorio_total_logistic_requests gauge
factorio_total_logistic_requests 384
# HELP factorio_total_logistic_supplies Total logistic supplies
# TYPE factorio_total_logistic_supplies gauge
factorio_total_logistic_supplies 2735
# HELP factorio_total_power_consumption Total power consumption
# TYPE factorio_total_power_consumption gauge
factorio_total_power_consumption 13415781073999996
# HELP factorio_total_power_production Total power production
# TYPE factorio_total_power_production gauge
factorio_total_power_production 13415781073719480
# HELP factorio_version_build Level-init version build
# TYPE factorio_version_build gauge
factorio_version_build 17
# HELP factorio_version_major Level-init version major
# TYPE factorio_version_major gauge
factorio_version_major 2
# HELP factorio_version_minor Level-init version minor
# TYPE factorio_version_minor gauge
factorio_version_minor 1
```

`factorio_current_tick` and `factorio_map_seed` render as `0` in this
sample because the parser does not populate those fields yet; the gauges
report `0` rather than fabricated values (see SPEC.md for decode status).

## Project layout

```
factorio-parser/
├── archive/     ZIP archive access (save members, level-init.dat, level.datN chunks)
├── stream/      level.dat stream framing + zlib inflation of chunked members
├── varint/      LEB128 / SpaceOptimized varint decoding
├── metadata/    info.json, description.json and level-init.dat header parsing
├── save_state/  Decoded save-state structs and the binary section parsers
├── metrics/     Prometheus metric families and text exposition rendering
├── parser/      FactorioParser::parse pipeline and the factorio-metrics-exporter binary
└── fixtures/    Real Factorio saves used by the test suite (gitignored)
```

## Development

```bash
cd factorio-parser
cargo test --workspace
```

The test suite runs against the real saves in `fixtures/` and includes
truncation and byte-mutation (anti-hardcoding) tests for every binary
parser. The binary format notes live in [SPEC.md](SPEC.md).
