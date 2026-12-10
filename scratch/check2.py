import struct, zipfile, zlib, re

def inflate_window(zip_path, want_lo, want_hi):
    """Inflate the level.dat members covering [want_lo, want_hi) of the concatenated stream."""
    CH = 1 << 20
    with zipfile.ZipFile(zip_path) as zf:
        members = []
        for nm in zf.namelist():
            m = re.search(r"level\.dat(\d+)$", nm)
            if m:
                members.append((int(m.group(1)), nm))
        members.sort()
    out = bytearray()
    base = None
    for idx, nm in members:
        if idx * CH >= want_hi:
            break
        if (idx + 1) * CH <= want_lo:
            continue
        with zipfile.ZipFile(zip_path) as zf:
            logical = zlib.decompress(zf.read(nm))
        s = max(want_lo, idx * CH) - idx * CH
        e = min(want_hi, (idx + 1) * CH) - idx * CH
        if base is None:
            base = want_lo
        out.extend(logical[s:e])
    return bytes(out)  # out[0] == stream byte at want_lo

def dump(label, data, off_rel, n=64):
    chunk = data[off_rel:off_rel+n]
    hexs = " ".join(f"{b:02x}" for b in chunk)
    print(f"{label}: @{off_rel}\n  {hexs}")

# --- Check A: factorio-save.zip, section-2 start at 85509826 ---
START = 85509826
d = inflate_window("fixtures/factorio-save.zip", START, START + 4096)
# SO_u32 at 0
v = d[0]
cnt1 = struct.unpack_from("<I", d, 1)[0] if v == 0xff else v
print(f"A: SO_u32 cnt1={cnt1}; run-of-0x01 check: bytes 5..5+cnt1 all 0x01? "
      f"{all(b==1 for b in d[5:5+cnt1])}")
sec2 = 5 + cnt1
print(f"A: section2 starts at stream offset {START + sec2}")
dump("A section2 first 64B", d, sec2, 64)

# --- Check B: _autosave1.zip, same section at 85585830 ---
START2 = 85585830
d2 = inflate_window("fixtures/_autosave1.zip", START2, START2 + 4096)
v2 = d2[0]
cnt1b = struct.unpack_from("<I", d2, 1)[0] if v2 == 0xff else v2
print(f"\nB: SO_u32 cnt1={cnt1b}; run-of-0x01 check: "
      f"{all(b==1 for b in d2[5:5+cnt1b])}")
sec2b = 5 + cnt1b
print(f"B: section2 starts at stream offset {START2 + sec2b}")
dump("B section2 first 64B", d2, sec2b, 64)
