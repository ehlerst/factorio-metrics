import struct, zipfile, zlib, re

def inflate_window(zip_path, want_lo, want_hi):
    CH = 1 << 20
    with zipfile.ZipFile(zip_path) as zf:
        members = []
        for nm in zf.namelist():
            m = re.search(r"level\.dat(\d+)$", nm)
            if m:
                members.append((int(m.group(1)), nm))
        members.sort()
    out = bytearray()
    for idx, nm in members:
        if idx * CH >= want_hi:
            break
        if (idx + 1) * CH <= want_lo:
            continue
        with zipfile.ZipFile(zip_path) as zf:
            logical = zlib.decompress(zf.read(nm))
        s = max(want_lo, idx * CH) - idx * CH
        e = min(want_hi, (idx + 1) * CH) - idx * CH
        out.extend(logical[s:e])
    return bytes(out)  # out[0] == stream byte at want_lo

def dump(label, data, off_rel, n=96):
    chunk = data[off_rel:off_rel+n]
    hexs = " ".join(f"{b:02x}" for b in chunk)
    print(f"{label} (stream abs {off_rel}):\n  {hexs}")

# --- A: factorio-save.zip ---
START = 85509826
d = inflate_window("fixtures/factorio-save.zip", START, START + 53600)
v = d[0]
cnt1 = struct.unpack_from("<I", d, 1)[0] if v == 0xff else v
sec2 = 5 + cnt1
print(f"A: cnt1={cnt1}, section2 rel={sec2} abs={START+sec2}")
dump("A section2", d, sec2, 96)

# --- B: _autosave1.zip ---
START2 = 85585830
d2 = inflate_window("fixtures/_autosave1.zip", START2, START2 + 53600)
v2 = d2[0]
cnt1b = struct.unpack_from("<I", d2, 1)[0] if v2 == 0xff else v2
sec2b = 5 + cnt1b
print(f"\nB: cnt1={cnt1b}, section2 rel={sec2b} abs={START2+sec2b}")
dump("B section2", d2, sec2b, 96)
