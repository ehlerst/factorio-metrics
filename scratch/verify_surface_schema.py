#!/usr/bin/env python3
"""Verify the fm-5ea surface schema on fixtures/factorio-save.zip.

Inflates only the level.dat chunks covering absolute offsets ~85.5MB..100.5MB
(the post-ForceManager walk to Surface[0]'s name), then walks sections 1-13
from offset 85509826 exactly as specified in the bead description.
"""
import struct
import sys
import zipfile
import zlib
import re

ZIP = "fixtures/factorio-save.zip"
START = 85509826  # end of ForceManager (offset_after from parse_force_manager)


def load_window(zip_path, start_off, end_off):
    """Inflate the chunk members that cover [start_off, end_off) of the
    concatenated level stream. Chunks (except the last) are exactly 1 MiB."""
    CH = 1 << 20
    with zipfile.ZipFile(zip_path) as zf:
        names = zf.namelist()
        members = []
        for nm in names:
            m = re.search(r"level\.dat(\d+)$", nm)
            if m:
                members.append((int(m.group(1)), nm))
        members.sort(key=lambda t: t[0])
        first = start_off // CH
        last = end_off // CH
        buf = bytearray()
        base = 0
        for idx, nm in members:
            if idx < first:
                continue
            if idx > last + 2:
                break
            raw = zf.read(nm)
            logical = zlib.decompress(raw)
            if idx == first:
                base = idx * CH
                # drop bytes before start_off (we will index with start_off-base)
                buf = bytearray(logical[start_off - base:] if start_off > base else logical)
            elif idx == first + 1 or (idx != first and buf):
                buf.extend(logical)
        return bytes(buf), base + (start_off - first * CH)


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
            raise ValueError(f"bad bool {v} at abs {self.off-1}")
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

    def targeter(self):
        v = self.u8()
        if v != 0:
            raise ValueError(f"Targeter must be 0, got {v} at abs {self.off-1}")
        return v

    def mappos(self):
        x = self.i16()
        if x == 0x7fff:
            xx = self.i32(); yy = self.i32()
            return ("abs", xx, yy)
        y = self.i16()
        return ("rel", x, y)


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


def walk(c, base):
    def abs_off():
        return base + c.off

    # 1. ControlBehaviorManager: SO_u32 cnt + [u8; cnt]
    cnt1 = c.so_u32()
    c.skip(cnt1)
    print(f"1 ControlBehaviorManager cnt={cnt1}  next@{abs_off()}")

    # 2. Registrations: u32 u1 + u32 rcnt; each: u8 + SignalMapping + 1B + 8B + 4B
    u1 = c.u32(); rcnt = c.u32()
    print(f"2 Registrations u1={u1} rcnt={rcnt}")
    for _ in range(rcnt):
        c.u8()  # leading u8
        t = c.u8()
        if t == 0: c.skip(3)
        elif t == 1: c.skip(2)
        elif t == 2: c.skip(3)
        elif t == 3: c.skip(2)
        elif t == 6: c.skip(2)
        elif t == 7: c.skip(3)
        else: raise ValueError(f"unknown SignalMapping type {t} at abs {abs_off()-1}")
        c.skip(1); c.skip(8); c.skip(4)
    print(f"2 done next@{abs_off()}")

    # 3. ItemSpoilQueue: u8 slot_cnt (240); each: u32 icnt + icnt*(1B Targeter + 8B u64)
    slot_cnt = c.u8()
    print(f"3 ItemSpoilQueue slot_cnt={slot_cnt}")
    for _ in range(slot_cnt):
        icnt = c.u32()
        for _ in range(icnt):
            c.targeter(); c.u64()
    print(f"3 done next@{abs_off()}")

    # 4. EntityWithOwnerMap: SO_u32 cnt; each: 1B + 8B
    cnt4 = c.so_u32()
    print(f"4 EntityWithOwnerMap cnt={cnt4}")
    for _ in range(cnt4):
        c.u8(); c.skip(8)
    print(f"4 done next@{abs_off()}")

    # 5. EntityToNameTags: u32 cnt; each: 1B + SO_str
    cnt5 = c.u32()
    print(f"5 EntityToNameTags cnt={cnt5}")
    for _ in range(cnt5):
        c.u8(); c.so_str()
    print(f"5 done next@{abs_off()}")

    # 6. ScriptShapes: u32 + u32 + SO_u32 rect_cnt + SO_u32 pos_cnt (all 0 in fixtures)
    a = c.u32(); b = c.u32(); rect_cnt = c.so_u32(); pos_cnt = c.so_u32()
    print(f"6 ScriptShapes a={a} b={b} rect_cnt={rect_cnt} pos_cnt={pos_cnt}")
    print(f"6 done next@{abs_off()}")

    # 7. ObjectDestroyedHooks: u64 next_id + SO_u32 (0) + u32 cnt; each: 18B
    next_id7 = c.u64(); z7 = c.so_u32(); cnt7 = c.u32()
    print(f"7 ObjectDestroyedHooks next_id={next_id7} z={z7} cnt={cnt7}")
    for _ in range(cnt7):
        c.skip(18)
    print(f"7 done next@{abs_off()}")

    # 8. ScriptRendering
    next_id8 = c.u64(); obj_cnt = c.so_u32()
    print(f"8 ScriptRendering next_id={next_id8} obj_cnt={obj_cnt}")
    for _ in range(obj_cnt):
        rtype = c.u8()
        # Target = u8 + MapPos + 1B + 16B
        c.u8(); c.mappos(); c.skip(1); c.skip(16)
        c.u32(); c.u8(); c.u8(); c.u8(); c.u8()
        lb = c.bool()
        if lb:
            c.so_str(); c.u8()
        c.u8(); c.skip(16)
        if rtype == 9:
            c.skip(4); c.skip(4); c.skip(1); c.skip(4); c.skip(4); c.skip(1)
            c.u8(); c.mappos(); c.skip(1); c.skip(16)
            c.skip(4); c.skip(1)
        elif rtype == 2:
            c.so_str(); c.skip(4); c.skip(4); c.skip(1); c.skip(1); c.skip(4); c.skip(4); c.skip(1)
            c.u8(); c.mappos(); c.skip(1); c.skip(16)
            c.skip(4); c.skip(1)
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
    total_groups = 0; total_es = 0
    for _ in range(net_cnt):
        c.u8()  # flag
        sub_cnt = c.u32()
        for _ in range(sub_cnt):
            c.u32(); c.u32()
            for _ in range(9):
                gcnt = c.so_u16(); total_groups += gcnt
                for _ in range(gcnt):
                    ecnt = c.u32(); total_es += ecnt
                    for _ in range(ecnt):
                        c.skip(8); c.so_u16()
        has_stats = c.bool()
        if has_stats:
            for _ in range(2):
                n = c.so_u32()
                c.skip(n * 11)
                for _ in range(8 * 12):
                    cc = c.u32(); c.skip(cc * 12)
                c.u32(); c.u8(); c.u8(); c.u8(); c.u64()
            c.so_u32(); c.u64()
        c.skip(176); c.targeter()
    for _ in range(total_groups):
        cnt2 = c.so_u32(); c.skip(cnt2 * 10)
    for _ in range(total_es):
        cnt3 = c.so_u32()
        for _ in range(cnt3):
            c.skip(4); c.so_u16()
    t4_cnt = c.so_u32(); c.skip(t4_cnt * 28)
    print(f"9 done total_groups={total_groups} total_es={total_es} t4_cnt={t4_cnt} next@{abs_off()}")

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

    # 12. LinkedInventories (loop 3 forces)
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
    for s in range(surf_cnt):
        surface_index = c.so_u32(); ae_cnt = c.so_u32(); c.skip(ae_cnt)
        chunk_cnt = c.u32(); c.skip(chunk_cnt * 9)
    name0 = c.so_str()
    print(f"13 Surface[0] name = {name0!r}  name_end@{abs_off()}")
    # next byte should be LocalisedString (1B=0)
    nextb = c.data[c.off]
    print(f"13 byte after name = {nextb:#04x} (expect 0x00 LocalisedString has_key=0)")
    return name0


def main():
    buf, base = load_window(ZIP, START, 100241311 + 4096)
    print(f"loaded window: {len(buf)} bytes, base(abs)={base}")
    c = Cursor(buf, START - base)
    name0 = walk(c, base)
    print(f"\nRESULT Surface[0] name = {name0!r}")
    print("MATCH" if name0 == "nauvis" else "NO MATCH")


if __name__ == "__main__":
    main()
