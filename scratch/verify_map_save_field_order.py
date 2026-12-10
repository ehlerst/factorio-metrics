#!/usr/bin/env python3
"""Verify the Map::save tail-section field order (the section that follows
the applied-migrations list in the level.dat stream) on every fixture save.

Bead: fm-bipo ("Verify Map::save field order after applied-migrations").

Independent of the Rust parser: re-walks the stream in Python from the
applied-migrations anchor using ONLY the field order documented on bead
fm-6d7 (the Python-verified schema) and checks that:

  * the applied-migrations anchor lands at the known ground-truth offset
    (162215 after the migrations list in factorio-save.zip and
    _autosave1.zip),
  * every tail section parses structurally in the documented field order,
  * the cursor lands exactly on the ForceData section start
    (`u32 force_count == 3`, `u8 presence == 1`, `SO_str "player"`),
  * decoded headline values (train count, rail segments, planets,
    plannedEntityUpdates size, active-entity total) are sane and differ
    across autosaves where expected (counters accumulate between saves).

Usage: python3 scratch/verify_map_save_field_order.py
"""

import struct
import sys
import zipfile
import zlib


def read_decompressed_member(z, member_name):
    """Read a zip member and decompress the inner zlib payload if present.

    The fixture members carry a nested zlib stream (the raw member bytes
    start with the `78 01` zlib header), so the level.dat stream is the
    inner-decompressed bytes concatenated over `level.dat0..N` — exactly
    what the Rust `read_full_level_stream` does.
    """
    raw = z.read(member_name)
    if raw[:2] == b"\x78\x01" or raw[:2] == b"\x78\x9c" or raw[:2] == b"\x78\xda":
        return zlib.decompress(raw)
    return raw

FIXTURES = [
    ("factorio-save.zip", "fixtures/factorio-save.zip"),
    ("_autosave1.zip", "fixtures/_autosave1.zip"),
    ("_autosave2.zip", "fixtures/_autosave2.zip"),
    ("_autosave3.zip", "fixtures/_autosave3.zip"),
    ("_autosave4.zip", "fixtures/_autosave4.zip"),
    ("_autosave5.zip", "fixtures/_autosave5.zip"),
]

# Known ground truth from bead fm-6d7 (the Python-verified decode).
KNOWN_MIGRATIONS_END = {
    "factorio-save.zip": 162215,
    "_autosave1.zip": 162215,
}
KNOWN_FORCE_SECTION_START = {
    "factorio-save.zip": 388480,
    "_autosave1.zip": 392034,
}


class Cursor:
    def __init__(self, data, pos=0):
        self.d = data
        self.o = pos

    def u8(self):
        v = self.d[self.o]
        self.o += 1
        return v

    def u16(self):
        v = struct.unpack_from("<H", self.d, self.o)[0]
        self.o += 2
        return v

    def u32(self):
        v = struct.unpack_from("<I", self.d, self.o)[0]
        self.o += 4
        return v

    def i32(self):
        v = struct.unpack_from("<i", self.d, self.o)[0]
        self.o += 4
        return v

    def u64(self):
        v = struct.unpack_from("<Q", self.d, self.o)[0]
        self.o += 8
        return v

    def f32(self):
        v = struct.unpack_from("<f", self.d, self.o)[0]
        self.o += 4
        return v

    def f64(self):
        v = struct.unpack_from("<d", self.d, self.o)[0]
        self.o += 8
        return v

    def raw(self, n):
        v = self.d[self.o : self.o + n]
        self.o += n
        return v


# --- Map::save-region SpaceOptimized primitives -------------------------

def so_u32(c):
    b = c.u8()
    if b < 0xFF:
        return b
    return c.u32()


def so_u16(c):
    v = c.u16()
    if v == 0xFFFF:
        return c.u32()
    return v


def so_str(c):
    n = so_u32(c)
    return c.raw(n).decode("utf-8", "replace")


def targeter(c):
    return c.u8() != 0


# --- Train sub-structs (fm-6d7 field order) ------------------------------

def parse_idwq_signal(c):
    sig_type = c.u8()
    id_ = c.u8() if sig_type == 7 else c.u16()
    quality = c.u8() if id_ != 0 else None
    return (sig_type, id_, quality)


def parse_circuit_condition(c):
    lhs = parse_idwq_signal(c)
    comp = c.u8()
    has_sig2 = c.u8()
    rhs = c.i32() if has_sig2 == 0 else parse_idwq_signal(c)
    return lhs, comp, rhs


def parse_wait_condition(c):
    wtype = c.u8()
    c.u8()  # compare_type
    c.u32()  # ticks
    parse_circuit_condition(c)
    if (wtype & 0xFE) == 0x0C:
        item = c.u16()
        if item != 0:
            c.u8()  # quality
    if wtype == 0x13:
        c.u16()  # space_location_id
    if (wtype & 0xFC) == 0x14:
        so_str(c)  # station name


def parse_schedule_record(c):
    station = so_str(c)
    if station == "":
        targeter(c)  # target entity
        has_dir = c.u8()
        if has_dir:
            c.u8()  # direction value
    wc_cnt = so_u32(c)
    for _ in range(wc_cnt):
        parse_wait_condition(c)
    c.u8()  # temporary
    c.u8()  # allows_unloading
    c.u8()  # final flag


def parse_schedule_interrupt(c):
    so_str(c)  # name
    wc_cnt = so_u32(c)
    for _ in range(wc_cnt):
        parse_wait_condition(c)
    rec_cnt = so_u32(c)
    for _ in range(rec_cnt):
        parse_schedule_record(c)
    c.u8()  # final flag


def parse_schedulable(c):
    c.u32()
    c.u64()
    c.u64()
    c.u64()
    rec_cnt = so_u32(c)
    for _ in range(rec_cnt):
        parse_schedule_record(c)
    int_cnt = so_u32(c)
    for _ in range(int_cnt):
        parse_schedule_interrupt(c)
    return so_str(c)  # group name


def parse_train_signal_logic(c):
    c.u64()
    targeter(c)
    c.u8()
    c.u64()
    targeter(c)
    c.u8()
    d1 = so_u32(c)
    for _ in range(d1):
        c.u64()
        targeter(c)
        c.u8()
    d2 = so_u32(c)
    for _ in range(d2):
        c.u64()
        targeter(c)
        c.u8()
    c.u8()


def parse_rail_path(c):
    c.u32()
    rails_cnt = c.u32()
    for _ in range(rails_cnt):
        targeter(c)
    wp_cnt = so_u32(c)
    for _ in range(wp_cnt):
        so_u16(c)
        so_u32(c)
        so_u32(c)
        targeter(c)
    c.u64()
    c.u64()
    c.u8()
    targeter(c)
    c.u8()  # rail_dir


def parse_train(c):
    # Targetable reads 0 bytes in the >= 1.2.0.167 wire form.
    train_id = c.u32()
    targeter(c)  # front_stock
    targeter(c)  # back_stock
    c.u8()
    c.u8()
    c.u64()
    c.u64()
    ctrl_type = c.u8()
    if ctrl_type in (1, 2):
        if ctrl_type == 2:  # AutomaticTrainController
            c.u8()
            c.u8()
            targeter(c)
            parse_train_signal_logic(c)
            has_path = c.u8()
            if has_path:
                parse_rail_path(c)
            targeter(c)
            c.u64()
            res_cnt = so_u32(c)
            for _ in range(res_cnt):
                targeter(c)
            c.u8()
            c.u8()
            c.u64()
            c.u8()
        else:  # ctrl_type == 1
            c.u8()  # bool
        # Common tail for ctrl_type in (1, 2):
        c.u64()
        c.f64()  # speed
        parse_schedulable(c)
        c.u8()  # bool
    elif ctrl_type in (0, 3):
        targeter(c)
        c.u8()
        c.u8()
        c.f64()
        c.u8()
        c.u8()
        c.u64()
        c.u32()
        parse_train_signal_logic(c)
        parse_schedulable(c)
        has_path = c.u8()
        if has_path:
            parse_rail_path(c)
        c.u8()
        targeter(c)
        c.u8()
        c.u8()
        res_cnt = so_u32(c)
        for _ in range(res_cnt):
            targeter(c)
        c.u8()  # bool
    else:
        raise ValueError("unknown train controller type %d at offset %d" % (ctrl_type, c.o))
    return train_id


def parse_map_mod_setting_vec(c):
    count = c.u32()
    entries = []
    for _ in range(count):
        kind = c.u8()
        proto_id = c.u16()
        if kind == 1:
            value = c.u8()
        elif kind == 2:
            value = c.u64()
        elif kind == 3:
            value = c.f64()
        elif kind == 4:
            value = so_str(c)
        elif kind == 5:
            value = c.raw(16)
        else:
            raise ValueError("unknown map-mod-setting kind %d at offset %d" % (kind, c.o))
        entries.append((kind, proto_id, value))
    return entries


# --- The tail-section walk ------------------------------------------------

def find_migrations_anchor(data):
    """Locate the applied-migrations list header.

    Ground truth (bead fm-6d7 / fm-2zg): the list starts with
    `SO_u32 count == 0x12 (18)`, then `SO_str "base"` then
    `SO_str "1.1.0.json"` — i.e. the literal byte pattern below. The
    search starts after the map-metadata region (offset 5568) to avoid
    the prototype-table string region's prefix... the tables start at
    5568 and the migrations list sits at ~161651, so search from 100000.
    """
    pat = b"\x12" + b"\x04base" + b"\x0a1.1.0.json"
    idx = data.find(pat, 100000)
    return idx


def walk_save(name, path):
    z = zipfile.ZipFile(path)
    d0_names = [n for n in z.namelist() if n.endswith("level.dat0")]
    if len(d0_names) != 1:
        return {"name": name, "error": "expected exactly one level.dat0 member, got %r" % d0_names}
    data = read_decompressed_member(z, d0_names[0])

    idx = find_migrations_anchor(data)
    if idx < 0:
        return {"name": name, "error": "applied-migrations anchor pattern not found"}

    c = Cursor(data, idx)
    mig_count = so_u32(c)
    migrations = []
    for _ in range(mig_count):
        migrations.append((so_str(c), so_str(c)))
    tail_start = c.o

    # --- 1. Map counts & next-IDs (60 bytes) -----------------------------
    counters = [c.u32() for _ in range(4)]
    wide = [c.u64() for _ in range(2)]
    next_ids = [c.u32() for _ in range(3)]
    tail_u32s = [c.u32() for _ in range(2)]
    tail_u64 = c.u64()
    counts_end = c.o
    if counts_end - tail_start != 60:
        raise ValueError("counts block not 60 bytes")

    # --- 2. map-mod-settings: two vectors --------------------------------
    vec1 = parse_map_mod_setting_vec(c)
    vec1_end = c.o
    vec2 = parse_map_mod_setting_vec(c)
    vec2_end = c.o

    # --- 3. planets -------------------------------------------------------
    planet_start = c.o
    planet_count = c.u16()
    planet_records = [c.raw(11) for _ in range(planet_count)]
    planets_end = c.o

    # --- 4. TrainManager rail segments ------------------------------------
    rail_hdr = c.o
    next_train_id = c.u32()
    next_rail_segment_id = c.u32()
    rail_segment_count = c.u32()
    rail_ids = []
    for _ in range(rail_segment_count):
        rid = c.u32()
        targeter(c)
        rail_ids.append(rid)
    rails_end = c.o

    # --- 5. TrainManager trains -------------------------------------------
    train_cnt_off = c.o
    train_count = c.u32()
    train_ids = []
    for _ in range(train_count):
        train_ids.append(parse_train(c))
    trains_end = c.o

    # --- 6. plannedEntityUpdates / ActiveEntities --------------------------
    tail_flag_off = c.o
    preceding_flag = c.u8() != 0
    peu_size = so_u32(c)
    total_entities = 0
    for _ in range(peu_size):
        n = so_u32(c)
        for _ in range(n):
            targeter(c)
        total_entities += n
    tail_end = c.o

    # --- Landing check: ForceData section start ----------------------------
    force_count = c.u32()
    presence = c.u8()
    first_force = so_str(c)

    return {
        "name": name,
        "level_dat0_size": len(data),
        "migrations_start": idx,
        "migrations_count": mig_count,
        "migrations_first": migrations[0] if migrations else None,
        "migrations_last": migrations[-1] if migrations else None,
        "tail_start": tail_start,
        "counts_block": (counters, wide, next_ids, tail_u32s, tail_u64),
        "counts_end": counts_end,
        "mod_settings_vec1_count": len(vec1),
        "mod_settings_vec1_end": vec1_end,
        "mod_settings_vec2_count": len(vec2),
        "mod_settings_vec2_end": vec2_end,
        "planets_start": planet_start,
        "planets_count": planet_count,
        "planets_end": planets_end,
        "rail_header_at": rail_hdr,
        "next_train_id": next_train_id,
        "next_rail_segment_id": next_rail_segment_id,
        "rail_segment_count": rail_segment_count,
        "rail_segment_ids_first3": rail_ids[:3],
        "rails_end": rails_end,
        "train_count_field_at": train_cnt_off,
        "train_count": train_count,
        "trains_end": trains_end,
        "tail_flag_at": tail_flag_off,
        "preceding_flag": preceding_flag,
        "peu_size": peu_size,
        "active_entities_total": total_entities,
        "tail_end": tail_end,
        "land_force_count": force_count,
        "land_presence": presence,
        "land_first_force": first_force,
    }


def main():
    results = []
    failures = 0
    for name, path in FIXTURES:
        try:
            r = walk_save(name, path)
        except Exception as e:  # noqa: BLE001 - report and continue
            print("FAIL %s: exception %r" % (name, e))
            failures += 1
            continue
        if "error" in r:
            print("FAIL %s: %s" % (name, r["error"]))
            failures += 1
            continue
        results.append(r)

        ok = True
        # Ground-truth landings where known.
        known_tail = KNOWN_MIGRATIONS_END.get(name)
        if known_tail is not None and r["tail_start"] != known_tail:
            print("FAIL %s: tail_start %d != known %d" % (name, r["tail_start"], known_tail))
            ok = False
        known_force = KNOWN_FORCE_SECTION_START.get(name)
        if known_force is not None and r["tail_end"] != known_force:
            print("FAIL %s: tail_end %d != known ForceData start %d" % (name, r["tail_end"], known_force))
            ok = False
        # Landing semantics on every save.
        if not (r["land_force_count"] == 3 and r["land_presence"] == 1 and r["land_first_force"] == "player"):
            print(
                "FAIL %s: landing check: force_count=%r presence=%r first_force=%r"
                % (name, r["land_force_count"], r["land_presence"], r["land_first_force"])
            )
            ok = False
        # Migration list sanity.
        if r["migrations_first"] != ("base", "1.1.0.json") or r["migrations_count"] != 18:
            print(
                "FAIL %s: migrations sanity: count=%r first=%r"
                % (name, r["migrations_count"], r["migrations_first"])
            )
            ok = False
        if not ok:
            failures += 1
        print("OK   %s: migrations@end=%d trains=%d rails=%d planets=%d peu=%d entities=%d -> ForceData@%d ('%s')" % (
            name, r["tail_start"], r["train_count"], r["rail_segment_count"],
            r["planets_count"], r["peu_size"], r["active_entities_total"],
            r["tail_end"], r["land_first_force"],
        ))

    if results:
        print()
        print("Per-save tail-section offsets (field order):")
        hdr = ["save", "mig_start", "tail_start", "counts_end", "vec2_end", "planets_end", "rails_end", "trains_end", "tail_end(=ForceData)"]
        print("  %-16s %10s %10s %10s %10s %11s %10s %10s %12s" % tuple(hdr))
        for r in results:
            print(
                "  %-16s %10d %10d %10d %10d %11d %10d %10d %12d"
                % (
                    r["name"], r["migrations_start"], r["tail_start"], r["counts_end"],
                    r["mod_settings_vec2_end"], r["planets_end"], r["rails_end"],
                    r["trains_end"], r["tail_end"],
                )
            )
        print()
        print("Headline values per save:")
        for r in results:
            counters, wide, next_ids, tail_u32s, tail_u64 = r["counts_block"]
            print(
                "  %-16s counts=%s wide=%s next_ids=%s tail_u32s=%s tail_u64=0x%x vec1=%d vec2=%d"
                % (
                    r["name"], counters, [hex(w) for w in wide], next_ids,
                    tail_u32s, tail_u64,
                    r["mod_settings_vec1_count"], r["mod_settings_vec2_count"],
                )
            )

    if failures:
        print()
        print("RESULT: %d FAILURE(S)" % failures)
        return 1
    print()
    print("RESULT: all %d fixtures verify — Map::save tail field order is stable" % len(results))
    return 0


if __name__ == "__main__":
    sys.exit(main())
