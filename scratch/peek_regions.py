#!/usr/bin/env python3
"""Peek at three regions of factorio-save.zip's inflated level stream:
1. Right after Surface[0]'s name SO_str (offset 100241318).
2. The 'planets list' region around offset 236848252.
3. The final 516 bytes of the stream (stream length 411369316).
"""
import re
import sys
import zipfile
import zlib

ZIP = "fixtures/factorio-save.zip"
CH = 1 << 20
STREAM_LEN = 392 * (1 << 20) + 327468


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
    return bytes(buf)


def hexdump(data, base, label):
    print(f"===== {label} (abs {base}..{base+len(data)}) =====")
    for i in range(0, len(data), 16):
        row = data[i:i + 16]
        hexs = " ".join(f"{b:02x}" for b in row)
        asc = "".join(chr(b) if 32 <= b < 127 else "." for b in row)
        print(f"{base + i:12d}  {hexs:<48s}  {asc}")


def main():
    # Region 1: after Surface[0]'s name (100241318)
    w1 = load_window(ZIP, 100241318, 100241318 + 160)
    hexdump(w1, 100241318, "after Surface[0] name 'nauvis'")

    # Region 2: the planets-list region
    w2 = load_window(ZIP, 236848100, 236848600)
    hexdump(w2, 236848100, "'planets list' region around 236848252")

    # Region 3: stream tail
    tail_start = STREAM_LEN - 516
    w3 = load_window(ZIP, tail_start, STREAM_LEN)
    hexdump(w3, tail_start, "stream tail (final 516 bytes)")


if __name__ == "__main__":
    main()
