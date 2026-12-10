#!/usr/bin/env python3
"""Bounded verification (bead fm-ucr, session 2026-12-05).

Part A: walk the GLOBAL MapGenSettings in the map-metadata region of
        factorio-save.zip (stream offset 3811..5568, field order already
        byte-verified in save_state/src/level_dat.rs::parse_map_metadata)
        to obtain anchor values: autoplace names, seed, width, height.

Part B: walk Surface[0]'s body from stream offset 100241311 under the
        hypothesis:
            SO_str name + u8 LocalisedString-mode + MapGenSettings
        MapGenSettings is the same C++ type in both regions, so the
        field order is identical; only the string/count encoding differs
        (global region: LEB128 varint lengths; Map::save region: the
        one-byte-header SO_ forms). Report the landing offset and the
        bytes immediately after it.
"""
import re
import struct
import sys
import zipfile
import zlib

ZIP = "fixtures/factorio-save.zip"
CH = 1 << 20


def load_window(zip_path, start_off, end_off):
    with zipfile.ZipFile(zip_path) as zf:
        names = zf.namelist()
        members = []
        for nm in names:
            m = re.search(r"level\.dat(\d+)$", nm)
            if m:
                members.append((int(m.group(1)), nm))
        members.sort(key=lambda t: t[0])
    buf = bytearray()
    with zipfile.ZipFile(zip_path) as zf:
        for idx, nm in members:
            if idx * CH >= end_off:
                break
            if (idx + 1) * CH <= start_off:
                continue
            logical = zlib.decompress(zf.read(nm))
            s = max(start_off, idx * CH) - idx * CH
            e = min(end_off, (idx + 1) * CH) - idx * CH
            buf.extend(logical[s:e])
    return bytes(buf)  # buf[0] == stream byte at start_off


class Cur:
    def __init__(self, data, off=0, base=0):
        self.d = data
        self.off = off
        self.base = base

    @property
    def abs(self):
        return self.base + self.off

    def u8(self):
        v = self.d[self.off]
        self.off += 1
        return v

    def u16(self):
        v = struct.unpack_from("<H", self.d, self.off)[0]
        self.off += 2
        return v

    def u32(self):
        v = struct.unpack_from("<I", self.d, self.off)[0]
        self.off += 4
        return v

    def i32(self):
        v = struct.unpack_from("<i", self.d, self.off)[0]
        self.off += 4
        return v

    def u64(self):
        v = struct.unpack_from("<Q", self.d, self.off)[0]
        self.off += 8
        return v

    def f32(self):
        v = struct.unpack_from("<f", self.d, self.off)[0]
        self.off += 4
        return v

    def varint(self):
        value = 0
        shift = 0
        while True:
            b = self.u8()
            value |= (b & 0x7F) << shift
            if b & 0x80 == 0:
                return value
            shift += 7

    def varstr(self):
        ln = self.varint()
        s = self.d[self.off:self.off + ln].decode("utf-8", "replace")
        self.off += ln
        return s

    def so_u32(self):
        v = self.u8()
        return self.u32() if v == 0xFF else v

    def so_str(self):
        ln = self.so_u32()
        s = self.d[self.off:self.off + ln].decode("utf-8", "replace")
        self.off += ln
        return s

    def mappos(self):
        tag = struct.unpack_from("<h", self.d, self.off)[0]
        self.off += 2
        if tag == 0x7FFF:
            x = struct.unpack_from("<i", self.d, self.off)[0]
            y = struct.unpack_from("<i", self.d, self.off + 4)[0]
            self.off += 8
            return ("abs", x, y)
        y = struct.unpack_from("<h", self.d, self.off)[0]
        self.off += 2
        return ("rel", tag, y)

    def lstring(self, kind):
        mode = self.u8()
        if mode == 0:
            return (0, None, [])
        key = self.varstr() if kind == "var" else self.so_str()
        pcnt = self.varint() if kind == "var" else self.so_u32()
        params = [self.lstring(kind) for _ in range(pcnt)]
        return (mode, key, params)


def hexdump(data, base, label, n=96):
    chunk = data[:n]
    print(f"---- {label} (abs {base}..{base + len(chunk)}) ----")
    for i in range(0, len(chunk), 16):
        row = chunk[i:i + 16]
        hexs = " ".join(f"{b:02x}" for b in row)
        asc = "".join(chr(b) if 32 <= b < 127 else "." for b in row)
        print(f"{base + i:12d}  {hexs:<48s}  {asc}")


def walk_global_mapgen_settings(c):
    """Field order from level_dat.rs::parse_map_metadata (verified)."""
    a_count = c.varint()
    controls = []
    for _ in range(a_count):
        name = c.varstr()
        f, s, r = c.f32(), c.f32(), c.f32()
        controls.append((name, f, s, r))
    p_count = c.varint()
    for _ in range(p_count):
        c.u8(); c.u8()
        e = c.varint()
        for _ in range(e):
            c.varstr(); c.f32(); c.f32(); c.f32()
    default_all = c.u8()
    seed = c.u32()
    width = c.u32()
    height = c.u32()
    lt = c.mappos()
    rb = c.mappos()
    fl1 = c.u16()
    fl2 = c.u16()
    sas = c.f32()
    peaceful = c.u8()
    no_enemies = c.u8()
    sp_count = c.varint()
    for _ in range(sp_count):
        c.mappos()
    pe_count = c.varint()
    pairs = []
    for _ in range(pe_count):
        pairs.append((c.varstr(), c.varstr()))
    cliff_name = c.varstr()
    cliff_mode = c.u8()
    c0 = c.f32(); ci = c.f32(); cr = c.f32(); cs = c.f32()
    territory = c.u8()
    return {
        "autoplace": controls, "per_type": p_count, "default_all": default_all,
        "seed": seed, "width": width, "height": height, "area_lt": lt,
        "area_rb": rb, "flags": (fl1, fl2), "starting_area_size": sas,
        "peaceful": peaceful, "no_enemies": no_enemies,
        "starting_points": sp_count, "property_exprs": pairs,
        "cliff": (cliff_name, cliff_mode, c0, ci, cr, cs),
        "territory": territory, "landing_abs": c.abs,
    }


def main():
    # ------------------------------------------------------------------
    # Part A: global map metadata (3811..5570)
    # ------------------------------------------------------------------
    a0 = 3811
    wA = load_window(ZIP, a0, a0 + 1800)
    c = Cur(wA, 0, a0)

    victory_title = c.lstring("var")
    victory_message = c.lstring("var")
    n = c.varint()
    for _ in range(n):
        c.lstring("var")
    c.lstring("var")          # victory final message
    c.varstr()                # victory image
    c.lstring("var")          # lost title
    c.lstring("var")          # lost message
    n = c.varint()
    for _ in range(n):
        c.lstring("var")
    c.lstring("var")          # lost final message
    c.varstr()                # lost image
    game_finished = c.u8()
    ticks = [c.u64(), c.u64(), c.u64()]

    print("== Part A: global map metadata (factorio-save.zip) ==")
    print(f"game_finished={game_finished} ticks={ticks}")
    print(f"MapGenSettings starts at abs {c.abs}")
    g = walk_global_mapgen_settings(c)
    print(f"autoplace_count={len(g['autoplace'])} per_type={g['per_type']} "
          f"default_all={g['default_all']}")
    for name, f, s, r in g["autoplace"]:
        print(f"  {name:24s} freq={f} size={s} rich={r}")
    print(f"seed={g['seed']} width={g['width']} height={g['height']}")
    print(f"area_lt={g['area_lt']} area_rb={g['area_rb']} flags={g['flags']}")
    print(f"starting_area_size={g['starting_area_size']} peaceful={g['peaceful']} "
          f"no_enemies={g['no_enemies']} starting_points={g['starting_points']}")
    print(f"property_exprs={g['property_exprs']}")
    print(f"cliff={g['cliff']} territory={g['territory']}")
    print(f"Part A MapGenSettings lands at abs {g['landing_abs']}")

    # ------------------------------------------------------------------
    # Part B: Surface[0] body from 100241311
    # ------------------------------------------------------------------
    b0 = 100241311
    wB = load_window(ZIP, b0, b0 + 200_000)
    hexdump(wB, b0, "first bytes of Surface[0] record", 96)

    c2 = Cur(wB, 0, b0)
    name = c2.so_str()
    print(f"\n== Part B: Surface[0] body (factorio-save.zip) ==")
    print(f"name={name!r} (abs {c2.abs})")
    mode = c2.u8()
    print(f"LocalisedString mode byte = {mode} (abs {c2.abs})")
    if mode != 0:
        key = c2.so_str()
        pcnt = c2.so_u32()
        print(f"  key={key!r} params={pcnt}")
        for _ in range(pcnt):
            c2.lstring("so")

    # Hypothesis: MapGenSettings with the same field order as the global
    # one, but with the Map::save-region SO_ encodings.
    try:
        a_count = c2.so_u32()
        print(f"autoplace_count={a_count}")
        controls = []
        for i in range(a_count):
            nm = c2.so_str()
            f, s, r = c2.f32(), c2.f32(), c2.f32()
            controls.append((nm, f, s, r))
            print(f"  {i:2d} {nm:24s} f={f} s={s} r={r}")
        p_count = c2.so_u32()
        print(f"per_type_count={p_count}")
        for _ in range(p_count):
            ct = c2.u8(); tm = c2.u8()
            e = c2.so_u32()
            for _ in range(e):
                c2.so_str(); c2.f32(); c2.f32(); c2.f32()
        default_all = c2.u8()
        seed = c2.u32()
        width = c2.u32()
        height = c2.u32()
        lt = c2.mappos()
        rb = c2.mappos()
        fl1 = c2.u16()
        fl2 = c2.u16()
        sas = c2.f32()
        peaceful = c2.u8()
        no_enemies = c2.u8()
        sp_count = c2.so_u32()
        for _ in range(sp_count):
            c2.mappos()
        pe_count = c2.so_u32()
        pairs = []
        for _ in range(pe_count):
            pairs.append((c2.so_str(), c2.so_str()))
        cliff_name = c2.so_str()
        cliff_mode = c2.u8()
        c0 = c2.f32(); ci = c2.f32(); cr = c2.f32(); cs = c2.f32()
        territory = c2.u8()
        print(f"default_all={default_all} seed={seed} width={width} height={height}")
        print(f"area_lt={lt} area_rb={rb} flags=({fl1},{fl2}) sas={sas} "
              f"peaceful={peaceful} no_enemies={no_enemies} starting_points={sp_count}")
        print(f"property_exprs={pairs}")
        print(f"cliff=({cliff_name!r}, mode={cliff_mode}, {c0}, {ci}, {cr}, {cs}) "
              f"territory={territory}")
        print(f"Part B per-surface MapGenSettings lands at abs {c2.abs}")
        print(f"WIDTH/HEIGHT MATCH GLOBAL: "
              f"{(width == g['width'] and height == g['height'])}")
        hexdump(wB[c2.off:], c2.abs,
                "bytes AFTER per-surface MapGenSettings landing", 96)
    except (IndexError, UnicodeDecodeError, struct.error) as e:
        print(f"WALK FAILED at abs {c2.abs}: {type(e).__name__}: {e}")
        hexdump(wB[max(0, c2.off - 32):], c2.abs - 32,
                "context around failure", 96)


if __name__ == "__main__":
    main()
