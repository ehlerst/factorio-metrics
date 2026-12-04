#!/usr/bin/env python3
"""Extract ElectricNetworkManager stats (section 9 of the post-force walk).

Sections 1-8 are copied VERBATIM from scratch/verify_surface_schema_v2.py
(the byte-exact verified walk that lands on Surface[0]'s name). Section 9
(ElectricNetworkManager) is walked with per-network detail dumped.
"""
import struct
import sys
import zipfile
import zlib
import re

ZIP = sys.argv[1] if len(sys.argv) > 1 else "fixtures/factorio-save.zip"
START = int(sys.argv[2]) if len(sys.argv) > 2 else 85509826


def load_window(zip_path, start_off, end_off):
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
    return bytes(buf)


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


def script_render_target(c):
    c.u8(); c.mappos(); c.skip(1); c.skip(16)


def script_render_base(c):
    c.u64(); c.so_u32(); c.skip(8); c.skip(8)
    pcnt = c.so_u32(); c.skip(pcnt * 2)
    c.so_u16(); c.skip(4)


def flow_statistics(c):
    """8x Precision + 5x IDMap. Returns list of 5 maps (each a list of
    (key, raw_u64) entries)."""
    for _ in range(8):
        for _ in range(3):
            cnt = c.u32()
            for _ in range(cnt):
                c.id_with_quality()
                n = c.u16()
                c.skip(n * 4)
                c.skip(8)
    maps = []
    for mi in range(5):
        cnt = c.so_u32()
        entries = []
        for _ in range(cnt):
            key = c.id_with_quality()
            raw = c.u64()
            entries.append((key, raw))
        maps.append(entries)
    return maps


def walk(c, base):
    def abs_off():
        return base + c.off

    # ===== sections 1-8 VERBATIM from verify_surface_schema_v2.py =====
    # 1. ControlBehaviorManager: SO_u32 cnt + [u8; cnt]
    cnt1 = c.so_u32(); c.skip(cnt1)

    # 2. Registrations
    u1 = c.u32(); rcnt = c.u32()
    for r in range(rcnt):
        c.u8()
        scnt = c.so_u32()
        for _ in range(scnt):
            stype = c.u8()
            if stype == 6:
                c.u16()
            else:
                c.id_with_quality()
            c.i32()
        c.skip(1); c.skip(8); c.skip(4)

    # 3. ItemSpoilQueue
    slot_cnt = c.u8()
    for _ in range(slot_cnt):
        icnt = c.u32(); c.skip(icnt * 9)

    # 4. EntityWithOwnerMap
    cnt4 = c.so_u32(); c.skip(cnt4 * 9)

    # 5. EntityToNameTags
    cnt5 = c.u32()
    for _ in range(cnt5):
        c.u8(); c.so_str()

    # 6. ScriptShapes
    a = c.u32(); b = c.u32(); rect_cnt = c.so_u32(); pos_cnt = c.so_u32()

    # 7. ObjectDestroyedHooks
    next_id7 = c.u64(); z7 = c.so_u32(); cnt7 = c.u32(); c.skip(cnt7 * 18)

    # 8. ScriptRendering
    next_id8 = c.u64(); obj_cnt = c.so_u32()
    for _ in range(obj_cnt):
        c.u64()  # key
        rtype = c.u8()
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
            raise ValueError(f"unknown ScriptRendering rtype {rtype}")
    surf_cnt8 = c.so_u32()
    for _ in range(surf_cnt8):
        c.so_u32()
        for _ in range(3):
            while True:
                if c.u64() == 0:
                    break
    set_cnt = c.so_u32(); c.skip(set_cnt * 8)
    mod_cnt8 = c.u32()
    for _ in range(mod_cnt8):
        c.so_str(); mc = c.so_u32(); c.skip(mc * 8)
    print(f"sections 1-8 done, ElectricNetworkManager starts at abs {abs_off()}", file=sys.stderr)

    # ===== section 9: ElectricNetworkManager =====
    next_id9 = c.u32(); net_cnt = c.u32()
    print(f"\nElectricNetworkManager next_id={next_id9} net_cnt={net_cnt}")
    total_groups = 0; total_es = 0
    nets_with_stats = 0
    grand_prod_u64 = 0; grand_cons_u64 = 0
    grand_prod_f64 = 0.0; grand_cons_f64 = 0.0
    nonzero_power_nets = 0
    per_net = []
    for ni in range(net_cnt):
        flag = c.u8()
        sub_cnt = c.u32()
        gcnt_total_this_net = 0
        es_total_this_net = 0
        for _ in range(sub_cnt):
            c.u32(); c.u32()
            for _ in range(9):
                gcnt = c.so_u16(); gcnt_total_this_net += gcnt
                for _ in range(gcnt):
                    ecnt = c.u32(); es_total_this_net += ecnt
                    c.skip(ecnt * 9)
        has_stats = c.bool()
        prod_sum_u64 = 0; cons_sum_u64 = 0
        prod_sum_f64 = 0.0; cons_sum_f64 = 0.0
        prod_entries = 0; cons_entries = 0
        if has_stats:
            nets_with_stats += 1
            maps = flow_statistics(c)
            prod_entries = len(maps[2])
            cons_entries = len(maps[3])
            for (key, raw) in maps[2]:
                prod_sum_u64 += raw
                prod_sum_f64 += struct.unpack("<d", struct.pack("<Q", raw))[0]
            for (key, raw) in maps[3]:
                cons_sum_u64 += raw
                cons_sum_f64 += struct.unpack("<d", struct.pack("<Q", raw))[0]
        c.skip(177)
        total_groups += gcnt_total_this_net
        total_es += es_total_this_net
        grand_prod_u64 += prod_sum_u64
        grand_cons_u64 += cons_sum_u64
        grand_prod_f64 += prod_sum_f64
        grand_cons_f64 += cons_sum_f64
        if (prod_sum_u64 > 0 or cons_sum_u64 > 0):
            nonzero_power_nets += 1
        per_net.append((ni, flag, sub_cnt, gcnt_total_this_net, es_total_this_net,
                        has_stats, prod_entries, cons_entries,
                        prod_sum_u64, cons_sum_u64, prod_sum_f64, cons_sum_f64))

    print(f"pass1 done next@{abs_off()}")
    # Pass 2/3/4 (needed to advance past section 9 — mirrors verified walk)
    for _ in range(total_groups):
        cnt2 = c.so_u32(); c.skip(cnt2 * 10)
    for _ in range(total_es):
        cnt3 = c.so_u32()
        for _ in range(cnt3):
            c.skip(4); c.so_u16()
    t4_cnt = c.so_u32(); c.skip(t4_cnt * 28)
    print(f"section 9 fully consumed, next@{abs_off()} (expect ~99563792)")

    # Print the first few + all nonzero-power networks.
    for (ni, flag, sub_cnt, g, es, hs, pe, ce, pu64, cu64, pf64, cf64) in per_net:
        if ni < 6 or pu64 > 0 or cu64 > 0:
            print(f"  net[{ni:2}] flag={flag} sub={sub_cnt} groups={g} es={es} stats={hs} "
                  f"prod_e={pe} cons_e={ce} prod_u64={pu64} cons_u64={cu64} prod_f64={pf64:.6f} cons_f64={cf64:.6f}")

    print(f"\nSUMMARY: net_cnt={net_cnt} nets_with_stats={nets_with_stats} total_groups={total_groups} total_es={total_es} nonzero_power_nets={nonzero_power_nets}")
    print(f"  grand prod_u64={grand_prod_u64} cons_u64={grand_cons_u64}")
    print(f"  grand prod_f64={grand_prod_f64:.6f} cons_f64={grand_cons_f64:.6f}")


def main():
    end = 99600000
    buf = load_window(ZIP, START, end)
    print(f"loaded window: {len(buf)} bytes covering [{START}, {end})", file=sys.stderr)
    c = Cursor(buf, 0)
    walk(c, START)


if __name__ == "__main__":
    main()
