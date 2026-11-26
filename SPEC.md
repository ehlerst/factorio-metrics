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

## Open Questions
1. Exact grammar of the level.dat0 string/mod table (hash payload roles).
2. Meaning of `level.datmetadata` bytes 4..8 (always 0 so far).
3. Field semantics of the 47-byte surface record (u32 flags, 2xf32, u32 zero).
4. Where `saveSpaceOptimized` container encoding (bitset + u16 runs) appears
   inside the level stream vs the LEB128 payloads (needs load-side RE:
   `loadSpaceOptimized<unsigned char, ...>`).
5. level-init.dat (717.9 KB, header `02 00 01 00 11 00 00 00 00 00 08 66...` —
   "freep lay" visible) structure: separate bead fm-mb3.

## References
- Factorio save file format documentation (to be determined)
- Existing Factorio modding tools for reference