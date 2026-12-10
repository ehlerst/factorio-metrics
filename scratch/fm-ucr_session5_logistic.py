#!/usr/bin/env python3
"""fm-ucr session 5: replicate force.rs parse_force_data up to the
LogisticManagers section, then hexdump/decode that section on both
fixtures. force.rs framing is Python-verified byte-exact end-to-end
(force section ends at 85509826 / 85585830), so everything before the
LogisticManagers section is consumed exactly as force.rs consumes it.
"""
import struct, sys, zipfile, zlib

class R:
    def __init__(self, data, off=0):
        self.d = data; self.o = off
    def u8(self):
        v = self.d[self.o]; self.o += 1; return v
    def u16(self):
        v = struct.unpack_from("<H", self.d, self.o)[0]; self.o += 2; return v
    def u32(self):
        v = struct.unpack_from("<I", self.d, self.o)[0]; self.o += 4; return v
    def so_u32(self):
        h = self.u8()
        return h if h < 0xff else self.u32()
    def so_str(self):
        n = self.so_u32()
        s = self.d[self.o:self.o+n].decode("utf-8"); self.o += n; return s
    def skip(self, n):
        self.o += n
    def idwq(self):
        pid = self.u16()
        q = self.u8() if pid != 0 else None
        return pid, q
    def intrus_2b(self):
        c = self.so_u32()
        for _ in range(c):
            if self.u8():
                self.u8()
        return c

def walk_to_logistic_managers(r):
    force_index = r.u8()
    name = r.so_str()
    r.skip(3)
    evo = r.so_u32()
    for _ in range(evo):
        r.so_u32(); r.skip(7*8)
    rc = r.u16()
    r.skip(max(rc-1,0)*8)
    tc = r.u16()
    for _ in range(max(tc-1,0)):
        b1 = r.u8(); b2 = r.u8(); r.so_u32(); ht = r.u8()
        if ht:
            kind = r.u8(); r.u8()
            if kind == 0: r.skip(4)
            elif kind == 2: r.skip(8)
    r.u8(); r.skip(8)
    sc = r.so_u32()
    for _ in range(sc):
        r.so_u32(); r.skip(8)
    r.u8(); r.skip(4)
    qc = r.u32(); r.skip(qc*2)
    pe = r.so_u32(); r.skip(pe*10); r.skip(2)
    return force_index, name, tc, pe

def read_logistic_managers(r, verbose=True):
    lm_count = r.u32()
    out = []
    for mi in range(lm_count):
        has_lm = r.u8()
        if not has_lm:
            out.append(("manager", mi, None)); continue
        rob_cnt = r.so_u32(); r.skip(rob_cnt)
        tl = r.intrus_2b()
        net_cnt = r.u32()
        nets = []
        for ni in range(net_cnt):
            start = r.o
            nid = r.u32()
            nname = r.so_str()
            extra3 = struct.unpack_from("<3I", r.d, r.o); r.skip(12)
            # read_logistic_supply
            sup_cnt = r.u16()
            sup_entries = []
            for _ in range(sup_cnt):
                pid, q = r.idwq()
                groups = []
                for g in range(4):
                    if g == 2:
                        r.intrus_2b()
                    c = r.u32(); r.skip(c*10)
                    groups.append(c)
                sup_entries.append((pid, q, groups))
            r.intrus_2b()
            ent_cnt = r.so_u32(); r.skip(ent_cnt)
            nrob_cnt = r.so_u32(); r.skip(nrob_cnt)
            for _ in range(6):
                r.intrus_2b()
            req_cnt = r.so_u32()
            reqs = [r.idwq() for _ in range(req_cnt)]
            for _ in range(req_cnt):
                for _ in range(3):
                    r.intrus_2b()
            nets.append(dict(start=start, id=nid, name=nname, extra3=extra3,
                             supply_count=sup_cnt, sup_entries=sup_entries,
                             ent_cnt=ent_cnt, nrob_cnt=nrob_cnt,
                             request_count=req_cnt, requests=reqs))
        out.append(("manager", mi, dict(rob_cnt=rob_cnt, targeters=tl, nets=nets)))
    return lm_count, out

def load_stream(p):
    zf = zipfile.ZipFile(p)
    mem = []
    for n in zf.namelist():
        if "level.dat" in n:
            s = n[n.index("level.dat")+len("level.dat"):]
            if s.isdigit(): mem.append((int(s), n))
    mem.sort()
    out = bytearray()
    for _, n in mem:
        out += zlib.decompress(zf.read(n))
    return bytes(out)

def main():
    zip = sys.argv[1] if len(sys.argv) > 1 else "fixtures/factorio-save.zip"
    fstart = int(sys.argv[2]) if len(sys.argv) > 2 else 388480
    force_count_expect = int(sys.argv[3]) if len(sys.argv) > 3 else None
    data = load_stream(zip)
    r = R(data, fstart)
    force_count = r.u32()
    print(f"force_count = {force_count}")
    for fi in range(force_count):
        fi2, name, tc, pe = walk_to_logistic_managers(r)
        lm_off = r.o
        lm_count, man = read_logistic_managers(r)
        print(f"\n=== force[{fi}] index={fi2} name={name!r} techs={tc} research={pe}")
        print(f"  LogisticManagers section @ abs {lm_off}: lm_count={lm_count}")
        for kind, mi, val in man:
            if val is None:
                print(f"  manager[{mi}]: absent")
                continue
            print(f"  manager[{mi}]: rob_cnt={val['rob_cnt']} targeters={val['targeters']} nets={len(val['nets'])}")
            for n in val["nets"]:
                print(f"    net @ {n['start']}: id={n['id']} name={n['name']!r} extra3={n['extra3']}")
                print(f"      supply_count={n['supply_count']} ent_cnt={n['ent_cnt']} nrob={n['nrob_cnt']} request_count={n['request_count']}")
                print(f"      requests={n['requests']}")
                for e in n["sup_entries"][:6]:
                    print(f"      supply entry: pid={e[0]} q={e[1]} groups={e[2]}")
if __name__ == "__main__":
    main()
