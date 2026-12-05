#!/usr/bin/env python3
"""Recon pass over the FULL inflated level stream of factorio-save.zip.

Answers:
  A. Where does the run of small u32 values at the very end of the stream
     begin, and what immediately precedes it?
  B. All offsets of the SO_str 'vulcanus' pattern (08 'vulcanus') —
     candidate Surface[1] record starts.
  C. All offsets of the SO_str 'nauvis' pattern (06 'nauvis').
  D. Precise alignment of the 5-planet list at 236848252 (which payload
     size makes records 2-5 line up on the expected names?).
"""
import re
import struct
import sys
import zipfile
import zlib

ZIP = "fixtures/factorio-save.zip"
CH = 1 << 20


def load_full(zip_path):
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
        for _, nm in members:
            buf.extend(zlib.decompress(zf.read(nm)))
    return bytes(buf)


def find_all(data, pat):
    out = []
    start = 0
    while True:
        i = data.find(pat, start)
        if i < 0:
            return out
        out.append(i)
        start = i + 1


def main():
    print("loading full stream...", file=sys.stderr)
    s = load_full(ZIP)
    n = len(s)
    print(f"stream length: {n}")

    # ---- A. tail u32-run boundary -------------------------------------
    # Walk backwards from the end while every 4-byte LE group is a
    # "plausible small u32" (< 2^21 ~ 2M, the observed range).
    end = n
    # The run must be 4-aligned at the end.
    pos = end
    run_start = end
    while pos >= 4:
        v = struct.unpack_from("<I", s, pos - 4)[0]
        if v >= (1 << 21):
            break
        pos -= 4
        run_start = pos
    print(f"\n[A] trailing small-u32 run: [{run_start}, {end}) "
          f"= {(end - run_start) // 4} u32 values")
    print("    64 bytes BEFORE the run:")
    pre = s[run_start - 64:run_start]
    for i in range(0, len(pre), 16):
        row = pre[i:i + 16]
        hexs = " ".join(f"{b:02x}" for b in row)
        asc = "".join(chr(b) if 32 <= b < 127 else "." for b in row)
        print(f"    {run_start - 64 + i:12d}  {hexs:<48s}  {asc}")

    # ---- B/C. pattern offsets ------------------------------------------
    vulcanus = bytes([0x08]) + b"vulcanus"
    nauvis = bytes([0x06]) + b"nauvis"
    v_offs = find_all(s, vulcanus)
    n_offs = find_all(s, nauvis)
    print(f"\n[B] SO_str 'vulcanus' occurrences: {len(v_offs)}")
    print("    first 40:", v_offs[:40])
    print("    last  10:", v_offs[-10:])
    print(f"\n[C] SO_str 'nauvis' occurrences: {len(n_offs)}")
    print("    first 10:", n_offs[:10])
    print("    last  10:", n_offs[-10:])

    # ---- D. 5-planet list alignment ------------------------------------
    base = 236848252
    cnt = s[base]
    print(f"\n[D] count byte at {base}: {cnt}")
    names = [b"nauvis", b"vulcanus", b"gleba", b"Aquilo", b"fulgora"]
    for payload in range(30, 44):
        off = base + 1
        ok = True
        seq = []
        for name in names:
            ln = s[off]
            got = s[off + 1:off + 1 + ln]
            if got != name:
                ok = False
                seq.append(f"?({ln}b:{got!r})")
                break
            seq.append(name.decode())
            off += 1 + ln + payload
        if ok:
            print(f"    payload={payload}: ALL 5 NAMES LINE UP, "
                  f"list ends at {off}  ({seq})")
    # Dump 96 bytes after the list for payload=36 (SPEC claim) and 35.
    for payload in (35, 36):
        off = base + 1
        for name in names:
            ln = s[off]
            off += 1 + ln + payload
        print(f"    payload={payload}: bytes right after 5th record "
              f"(abs {off}):")
        row = s[off:off + 48]
        hexs = " ".join(f"{b:02x}" for b in row)
        asc = "".join(chr(b) if 32 <= b < 127 else "." for b in row)
        print(f"      {off:12d}  {hexs[:64]:<48s}  {asc[:32]}")
        hexs = " ".join(f"{b:02x}" for b in row[32:])
        asc = "".join(chr(b) if 32 <= b < 127 else "." for b in row[32:])
        print(f"      {off + 32:12d}  {hexs:<48s}  {asc[:32]}")


if __name__ == "__main__":
    main()
