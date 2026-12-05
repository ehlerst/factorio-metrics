#!/usr/bin/env python3
"""fm-ucr session 5 probe: tag-marker hypothesis.

Hypothesis (from objdump of fixtures/.../factorio 2.1.25):
Surface::save writes, after MapGenSettings::save (real stream):
  1. a local in-memory blob (StringWriteStream) containing
     NoiseProgram::save x2 + aux arrays, with <tag> markers when the
     serialiser's map flag is set;
  2. that blob flushed to the real stream as an SO_str.

Probe: locate literal tag strings in the inflated stream and hexdump
around the verified MapGenSettings end (100243270).
"""
import sys, zipfile, zlib

def load_stream(zip_path):
    zf = zipfile.ZipFile(zip_path)
    members = []
    for n in zf.namelist():
        if "level.dat" in n:
            suffix = n[n.index("level.dat") + len("level.dat"):]
            if suffix.isdigit():
                members.append((int(suffix), n))
    members.sort()
    out = bytearray()
    for _, n in members:
        out += zlib.decompress(zf.read(n))
    return bytes(out)

def hexdump(data, start, n=96):
    for i in range(0, n, 16):
        off = start + i
        chunk = data[off:off+16]
        hexs = " ".join(f"{b:02x}" for b in chunk)
        asc = "".join(chr(b) if 32 <= b < 127 else "." for b in chunk)
        print(f"  {off:>10d}  {hexs:<48s} {asc}")

def main():
    zip_path = sys.argv[1] if len(sys.argv) > 1 else "fixtures/factorio-save.zip"
    mg_end = int(sys.argv[2]) if len(sys.argv) > 2 else 100243270
    data = load_stream(zip_path)
    print(f"stream len = {len(data)}")

    print("\n-- bytes at MapGenSettings end (mg_end) --")
    hexdump(data, mg_end - 16, 128)

    for tag in [b"noise-program", b"logistic-manager", b"logistic-network",
                b"no-network-members", b"surface", b"compiled-map-gen-set"]:
        idx = -1
        hits = []
        while True:
            idx = data.find(b"<" + tag, idx + 1)
            if idx < 0: break
            hits.append(idx)
            if len(hits) >= 8: break
        print(f"\ntag <{tag.decode()}>: {len(hits)} hits (first 8): {hits}")

if __name__ == "__main__":
    main()
