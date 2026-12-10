#!/usr/bin/env python3
"""Verify the REVISED fm-5ea surface schema (session 7, bead updated 2026-12-04).

Walks sections 1-13 from the end of ForceManager exactly as the bead
DESCRIPTION now specifies:

  Primitives:
    SO_u32: u8 v; if v == 0xff { u32_le }
    SO_u16: u8 v; if v == 0xff { u16_le }
    SO_str: SO_u32 len + [u8; len]
    MapPos: i16 dx; if dx == 0x7fff { i32 x, i32 y } else { i16 dy }
    IDWithQuality: u16 pid; if pid != 0 { u8 quality }
    LocalisedString: u8 mode; if mode != 0 { SO_str text; u8 pcnt; pcnt * LocalisedString }

Replaces scratch/verify_surface_schema.py (old schema, proven wrong at
section 2 on both fixtures — see bead notes session 6).
"""
import struct
import sys
import zipfile
import zlib
import re

ZIP = sys.argv[1] if len(sys.argv) > 1 else "fixtures/factorio-save.zip"
START = int(sys.argv[2]) if len(sys.argv) > 2 else 85509826
EXPECT_NAME_END = int(sys.argv[3]) if len(sys.argv) > 3 else 100241311  # abs offset of Surface[0] name SO_str


def load_window(zip_path, start_off, end_off):
    """Inflate the level.dat chunk members covering [start_off, end_off)."""
    CH = 1 << 20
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


class Cursor:
    def __init__(self, data, off=0):
        self.data = data
        self.off = off

    def u8(self):
        v = self.data[self.off]; self.off += 1; return v

    def u16(self):
        v = struct.unpack_from("<H", self.data, self.off)[0]; self.off += 2; return v

    def i16(self):
        v = struct.unpack_from("<h", self.data, self.off)[0]; self.off += 2; return v

    def u32(self):
        v = struct.unpack_from("<I", self.data, self.off)[0]; self.off += 4; return v

    def i32(self):
        v = struct.unpack_from("<i", self.data, self.off)[0]; self.off += 4; return v

    def u64(self):
        v = struct.unpack_from("<Q", self.data, self.off)[0]; self.off += 8; return v

    def bool(self):
        v = self.u8()
        if v > 1:
            raise ValueError(f"bad bool {v} at rel {self.off-1}")
        return v != 0

    def skip(self, n):
        self.off += n

    def so_u32(self):
        v = self.u8()
        return self.u32() if v == 0xff else v

    def so_u16(self):
        v = self.u8()
        return self.u16() if v == 0xff else v

    def so_str(self):
        ln = self.so_u32()
        s = self.data[self.off:self.off + ln].decode("utf-8", "replace")
        self.off += ln
        return s

    def mappos(self):
        x = self.i16()
        if x == 0x7fff:
            xx = self.i32(); yy = self.i32()
            return ("abs", xx, yy)
        y = self.i16()
        return ("rel", x, y)

    def id_with_quality(self):
        pid = self.u16()
        q = self.u8() if pid != 0 else None
        return (pid, q)

    def localised_string(self):
        mode = self.u8()
        if mode != 0:
            text = self.so_str()
            pcnt = self.u8()
            for _ in range(pcnt):
                self.localised_string()
            return (mode, text)
        return (0, None)


def inventory_simple(c):
    sz = c.u16()
    for _ in range(sz):
        iid = c.u16()
        if iid != 0:
            c.u8()
            c.bool()
            c.so_u32()
    c.u16()  # bar
    return sz


def script_render_target(c):
    c.u8(); c.mappos(); c.skip(1); c.skip(16)


def script_render_base(c):
    c.u64(); c.so_u32(); c.skip(8); c.skip(8)
    pcnt = c.so_u32(); c.skip(pcnt * 2)
    c.so_u16(); c.skip(4)


def flow_statistics(c):
    # 8x Precision: each Precision = 3x (u32 cnt; cnt * (IDWithQuality + u16 n + n*4B + 8B))
    for _ in range(8):
        for _ in range(3):
            cnt = c.u32()
            for _ in range(cnt):
                c.id_with_quality()
                n = c.u16()
                c.skip(n * 4)
                c.skip(8)
    # 5x IDMap: SO_u32 cnt; cnt * (IDWithQuality + 8B)
    for _ in range(5):
        cnt = c.so_u32()
        for _ in range(cnt):
            c.id_with_quality()
            c.skip(8)


def walk(c, base, start_abs):
    def abs_off():
        return base + c.off

    # 1. ControlBehaviorManager: SO_u32 cnt + [u8; cnt]
    cnt1 = c.so_u32()
    c.skip(cnt1)
    print(f"1 ControlBehaviorManager cnt={cnt1}  next@{abs_off()}")

    # 2. Registrations: u32 u1 + u32 rcnt; each: u8 flag + SignalMapping + 1B + 8B + 4B
    u1 = c.u32(); rcnt = c.u32()
    print(f"2 Registrations u1={u1} rcnt={rcnt}")
    total_signal_entries = 0
    for r in range(rcnt):
        c.u8()  # flag
        scnt = c.so_u32()
        total_signal_entries += scnt
        for _ in range(scnt):
            stype = c.u8()
            if stype == 6:
                c.u16()
            else:
                c.id_with_quality()
            c.i32()
        c.skip(1); c.skip(8); c.skip(4)
    print(f"2 done total_signal_entries={total_signal_entries} next@{abs_off()}")

    # 3. ItemSpoilQueue: u8 slot_cnt; each: u32 icnt + icnt * (1B + 8B)
    slot_cnt = c.u8()
    print(f"3 ItemSpoilQueue slot_cnt={slot_cnt}")
    for _ in range(slot_cnt):
        icnt = c.u32()
        c.skip(icnt * 9)
    print(f"3 done next@{abs_off()}")

    # 4. EntityWithOwnerMap: SO_u32 cnt + cnt * (1B + 8B)
    cnt4 = c.so_u32()
    print(f"4 EntityWithOwnerMap cnt={cnt4}")
    c.skip(cnt4 * 9)
    print(f"4 done next@{abs_off()}")

    # 5. EntityToNameTags: u32 cnt; each: 1B + SO_str
    cnt5 = c.u32()
    print(f"5 EntityToNameTags cnt={cnt5}")
    names5 = []
    for _ in range(cnt5):
        c.u8(); names5.append(c.so_str())
    print(f"5 done (first names: {names5[:5]}) next@{abs_off()}")

    # 6. ScriptShapes: u32 + u32 + SO_u32 + SO_u32
    a = c.u32(); b = c.u32(); rect_cnt = c.so_u32(); pos_cnt = c.so_u32()
    print(f"6 ScriptShapes a={a} b={b} rect_cnt={rect_cnt} pos_cnt={pos_cnt} next@{abs_off()}")

    # 7. ObjectDestroyedHooks: u64 next_id + SO_u32 (0) + u32 cnt; each: 18B
    next_id7 = c.u64(); z7 = c.so_u32(); cnt7 = c.u32()
    print(f"7 ObjectDestroyedHooks next_id={next_id7} z={z7} cnt={cnt7}")
    c.skip(cnt7 * 18)
    print(f"7 done next@{abs_off()}")

    # 8. ScriptRendering
    next_id8 = c.u64(); obj_cnt = c.so_u32()
    print(f"8 ScriptRendering next_id={next_id8} obj_cnt={obj_cnt}")
    rtype_hist = {}
    for _ in range(obj_cnt):
        c.u64()  # key
        rtype = c.u8()
        rtype_hist[rtype] = rtype_hist.get(rtype, 0) + 1
        if rtype == 2:
            script_render_base(c)
            c.skip(1)
            c.localised_string()
            c.skip(16); c.skip(8)
            script_render_target(c)
            c.so_str()
            c.skip(4); c.skip(1); c.skip(1); c.skip(1); c.skip(1)
        elif rtype == 9:
            script_render_base(c)
            script_render_target(c)
            c.so_str()
            c.skip(16); c.skip(4); c.skip(8); c.skip(8); c.skip(3)
            script_render_target(c)
            c.skip(16); c.skip(16)
        else:
            raise ValueError(f"unknown ScriptRendering rtype {rtype} at abs {abs_off()-1}")
    print(f"8 rtypes seen: {rtype_hist}")
    surf_cnt8 = c.so_u32()
    print(f"8b ScriptRendering surf_cnt={surf_cnt8}")
    for _ in range(surf_cnt8):
        c.so_u32()
        for _ in range(3):
            while True:
                if c.u64() == 0:
                    break
    set_cnt = c.so_u32()
    c.skip(set_cnt * 8)
    mod_cnt8 = c.u32()
    print(f"8c ScriptRendering set_cnt={set_cnt} mod_cnt={mod_cnt8}")
    for _ in range(mod_cnt8):
        c.so_str(); mc = c.so_u32(); c.skip(mc * 8)
    print(f"8 done next@{abs_off()}")

    # 9. ElectricNetworkManager
    next_id9 = c.u32(); net_cnt = c.u32()
    print(f"9 ElectricNetworkManager next_id={next_id9} net_cnt={net_cnt}")
    total_groups = 0; total_es = 0; nets_with_stats = 0
    for _ in range(net_cnt):
        c.u8()  # flag
        sub_cnt = c.u32()
        for _ in range(sub_cnt):
            c.u32(); c.u32()
            for _ in range(9):
                gcnt = c.so_u16(); total_groups += gcnt
                for _ in range(gcnt):
                    ecnt = c.u32(); total_es += ecnt
                    c.skip(ecnt * 9)  # ecnt * (8B + SO_u16 1B)
        has_stats = c.bool()
        if has_stats:
            nets_with_stats += 1
            flow_statistics(c)
        c.skip(177)
    print(f"9 pass1 done nets_with_stats={nets_with_stats} total_groups={total_groups} total_es={total_es} next@{abs_off()}")
    for _ in range(total_groups):
        cnt2 = c.so_u32(); c.skip(cnt2 * 10)
    for _ in range(total_es):
        cnt3 = c.so_u32()
        for _ in range(cnt3):
            c.skip(4); c.so_u16()
    t4_cnt = c.so_u32(); c.skip(t4_cnt * 28)
    print(f"9 done t4_cnt={t4_cnt} next@{abs_off()}")

    # 10. FluidAndHeatManager
    seg_cnt = c.u32()
    print(f"10 FluidAndHeatManager seg_cnt={seg_cnt}")
    for _ in range(seg_cnt):
        c.u32(); c.skip(26); c.mappos(); c.mappos(); c.skip(12)
    c.skip(12); c.skip(6)
    hbg_cnt = c.so_u32()
    print(f"10b HeatBufferGroup hbg_cnt={hbg_cnt}")
    for _ in range(hbg_cnt):
        c.so_u32(); c.u32(); c.bool()
    print(f"10 done next@{abs_off()}")

    # 11. ScriptInventory
    mod_cnt11 = c.u32()
    print(f"11 ScriptInventory mod_cnt={mod_cnt11}")
    for _ in range(mod_cnt11):
        name = c.so_str(); inv_cnt = c.u32()
        for _ in range(inv_cnt):
            inventory_simple(c)
            has_name = c.bool()
            if has_name:
                c.so_str()
            c.u8()
    print(f"11 done next@{abs_off()}")

    # 12. LinkedInventories (3 forces)
    for f in range(3):
        m1_cnt = c.so_u32()
        for _ in range(m1_cnt):
            c.u16(); c.u32(); c.u8()
            inventory_simple(c)
            c.u16(); c.so_u32(); c.so_u32()
        m2_cnt = c.so_u32(); m3_cnt = c.so_u32()
        print(f"12 force{f} m1_cnt={m1_cnt} m2_cnt={m2_cnt} m3_cnt={m3_cnt} next@{abs_off()}")

    # 13. Surface pre-headers & Surface[0]
    tile_cnt = c.u16(); c.skip(tile_cnt * 2); tech_crc = c.u32()
    print(f"13 Surface pre-headers tile_cnt={tile_cnt} tech_crc={tech_crc}")
    surf_cnt = c.u32()
    print(f"13 surf_cnt={surf_cnt}")
    preheaders = []
    for s in range(surf_cnt):
        surface_index = c.so_u32()
        ae_cnt = c.so_u32(); c.skip(ae_cnt)
        chunk_cnt = c.u32(); c.skip(chunk_cnt * 9)
        preheaders.append((surface_index, ae_cnt, chunk_cnt))
    print(f"13 preheaders (first 5): {preheaders[:5]}")
    name0 = c.so_str()
    print(f"13 Surface[0] name = {name0!r}  name SO_str started at abs {abs_off() - len(name0) - (5 if name0.encode() and True else 0)}")
    # compute where the SO_str len byte started
    name_bytes_len = len(name0.encode("utf-8"))
    so_start = abs_off() - name_bytes_len
    if name_bytes_len == 0xff or True:
        pass
    print(f"13 Surface[0] name SO_str starts at abs {so_start - (1 if name_bytes_len != 0xff else 4)} (expected {EXPECT_NAME_END})")
    nextb = c.data[c.off]
    print(f"13 byte after name = {nextb:#04x} (expect 0x00 LocalisedString mode=0)")
    return name0, so_start


def main():
    end = EXPECT_NAME_END + 4096
    buf = load_window(ZIP, START, end)
    print(f"loaded window: {len(buf)} bytes covering [{START}, {end})")
    c = Cursor(buf, 0)
    name0, so_start = walk(c, START, START)
    print(f"\nRESULT Surface[0] name = {name0!r}")
    print("MATCH" if name0 == "nauvis" else "NO MATCH (name)")


if __name__ == "__main__":
    main()
