#!/usr/bin/env python3
"""Bead fm-ucr — per-surface MapGenSettings walker (session 2026-12-05).

Byte-verifies the per-surface `MapGenSettings` inside the Surface[0]
record of a Factorio 2.1.25 save on BOTH fixtures/factorio-save.zip and
fixtures/_autosave1.zip, then stops at the UNVERIFIED boundary
(NoiseProgram / SurfaceData start) and prints its hex bytes.

Verified layout (SO_ encodings of the Map::save region; same field
order as the globally verified MapGenSettings in
save_state/src/level_dat.rs::parse_map_metadata):

    SO_str surface_name                 (Surface::save `name`)
    u8   localised_string_mode          (=0 => plain)
    -- MapGenSettings::save --
    SO_u32 resource_autoplace_count
    count x (SO_str resource + f32 richness + f32 control + f32 size)
    SO_u32 per_type_group_count
    each group:
        SO_str category_name             ("decorative"/"entity"/"tile")
        u8   group_flag                  (=1 in both verified saves)
        SO_u32 entry_count
        entry_count x (SO_str name + f32 x3)
    u8   default_all
    u32  seed
    u32  width
    u32  height
    MapPos area_lt      (i16 tag; 0x7FFF => abs(i32 x, i32 y))
    MapPos area_rb
    u16  flags[2]
    f32  starting_area_size
    u8   peaceful
    u8   no_enemies
    SO_u32 starting_points_count
    count x MapPos
    SO_u32 property_exprs_count
    count x (SO_str key + SO_str value)
    SO_str cliff_base_name               ("cliff")
    SO_str cliff_surface_name            ("nauvis_cliff")
    f32  cliff_params[4]
    u8   territory?                      (UNVERIFIED — may belong to the
                                          next section instead)

Stop point (anti-spin rule): the byte framing AFTER the cliff params /
optional territory byte is unverified.

usage: python3 scratch/verify_surface_mapgen.py [zip] [name_offset]
       default: fixtures/factorio-save.zip 100241311
       autosave1: fixtures/_autosave1.zip 100371171
"""
import re
import struct
import sys
import zipfile
import zlib

CH = 1 << 20


def load_window(zip_path, s, e):
    with zipfile.ZipFile(zip_path) as zf:
        names = zf.namelist()
    members = sorted(
        (int(m.group(1)), nm) for nm in names
        if (m := re.search(r"level\.dat(\d+)$", nm))
    )
    buf = bytearray()
    with zipfile.ZipFile(zip_path) as zf:
        for idx, nm in members:
            if idx * CH >= e:
                break
            if (idx + 1) * CH <= s:
                continue
            logical = zlib.decompress(zf.read(nm))
            buf.extend(logical[max(s, idx * CH) - idx * CH:
                               min(e, (idx + 1) * CH) - idx * CH])
    return bytes(buf)


class Cur:
    def __init__(self, data, base):
        self.d = data
        self.o = 0
        self.base = base

    @property
    def abs(self):
        return self.base + self.o

    def u8(self):
        v = self.d[self.o]; self.o += 1
        return v

    def u16(self):
        v = struct.unpack_from("<H", self.d, self.o)[0]; self.o += 2
        return v

    def u32(self):
        v = struct.unpack_from("<I", self.d, self.o)[0]; self.o += 4
        return v

    def i32(self):
        v = struct.unpack_from("<i", self.d, self.o)[0]; self.o += 4
        return v

    def f32(self):
        v = struct.unpack_from("<f", self.d, self.o)[0]; self.o += 4
        return v

    def so_u32(self):
        b = self.d[self.o]; self.o += 1
        if b == 0xFF:
            return self.u32()
        return b

    def so_str(self):
        ln = self.so_u32()
        s = self.d[self.o:self.o + ln].decode("utf-8", "replace")
        self.o += ln
        return s

    def mappos(self):
        tag = struct.unpack_from("<h", self.d, self.o)[0]; self.o += 2
        if tag == 0x7FFF:
            x = self.i32(); y = self.i32()
            return ("abs", x, y)
        y = struct.unpack_from("<h", self.d, self.o)[0]; self.o += 2
        return ("rel", tag, y)


def main():
    zip_path = sys.argv[1] if len(sys.argv) > 1 else "fixtures/factorio-save.zip"
    name_off = int(sys.argv[2]) if len(sys.argv) > 2 else 100241311

    w = load_window(zip_path, name_off, name_off + 200_000)
    c = Cur(w, name_off)

    print(f"== {zip_path}: Surface[0] record @ abs {name_off} ==")
    name = c.so_str()
    mode = c.u8()
    print(f"name={name!r} lstring_mode={mode}")
    if mode != 0:
        raise SystemExit("unexpected localised string mode")

    n_res = c.so_u32()
    controls = []
    for _ in range(n_res):
        nm = c.so_str()
        f = (c.f32(), c.f32(), c.f32())
        controls.append((nm, f))
    print(f"resource autoplace count={n_res} (ends abs {c.abs})")
    for i, (nm, (a, b, cc)) in enumerate(controls):
        print(f"  {i:2d} {nm:24s} {a}/{b}/{cc}")

    n_grp = c.so_u32()
    print(f"per-type group count={n_grp}")
    for g in range(n_grp):
        cat = c.so_str()
        flag = c.u8()
        m = c.so_u32()
        entries = []
        for _ in range(m):
            nm = c.so_str()
            f = (c.f32(), c.f32(), c.f32())
            entries.append((nm, f))
        sane = all(f == (1.0, 1.0, 1.0) for _, f in entries)
        print(f"  group {g}: {cat!r} flag={flag} n={m} all_1_1_1={sane} "
              f"first={entries[0][0]} last={entries[-1][0]}")

    default_all = c.u8()
    seed = c.u32()
    width = c.u32()
    height = c.u32()
    area_lt = c.mappos()
    area_rb = c.mappos()
    f1 = c.u16(); f2 = c.u16()
    sas = c.f32()
    peaceful = c.u8()
    no_enemies = c.u8()
    sp_cnt = c.so_u32()
    pts = [c.mappos() for _ in range(sp_cnt)]
    pe_cnt = c.so_u32()
    pairs = [(c.so_str(), c.so_str()) for _ in range(pe_cnt)]
    cliff_base = c.so_str()
    cliff_surf = c.so_str()
    cliff = (c.f32(), c.f32(), c.f32(), c.f32())
    territory = c.u8()

    print(f"default_all={default_all} seed={seed} width={width} height={height}")
    print(f"area_lt={area_lt} area_rb={area_rb} flags=({f1},{f2}) "
          f"starting_area_size={sas} peaceful={peaceful} no_enemies={no_enemies}")
    print(f"starting_points={pts} property_exprs={pairs}")
    print(f"cliff=({cliff_base!r}, {cliff_surf!r}, {cliff}) territory={territory}")
    print(f"\n*** per-surface MapGenSettings ENDS at abs {c.abs} ***")

    nxt = w[c.o:c.o + 48]
    print("UNVERIFIED boundary bytes (NoiseProgram/SurfaceData start?):")
    for i in range(0, len(nxt), 16):
        row = nxt[i:i + 16]
        print(f"{c.base + c.o + i:12d}  "
              f"{' '.join(f'{b:02x}' for b in row):<48s}  "
              f"{''.join(chr(b) if 32 <= b < 127 else '.' for b in row)}")


if __name__ == "__main__":
    main()
