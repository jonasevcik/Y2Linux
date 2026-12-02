#!/usr/bin/env python3
"""Decompress an MTK-wrapped ARM zImage and dump its kallsyms (Linux 3.4, absolute addresses).

usage: kallsyms.py <kernel.bin> <out_vmlinux> <out_syms.txt>
Load address is assumed to be 0xc0008000 (ARM, PAGE_OFFSET 0xc0000000).
"""
import struct
import sys
import zlib

BASE = 0xC0008000


def decompress(path):
    d = open(path, "rb").read()
    i = d.find(b"\x1f\x8b\x08")
    return zlib.decompressobj(31).decompress(d[i:])


def find_token_table(k):
    digits = b"".join(bytes([c]) + b"\x00" for c in b"0123456789")
    import re
    hits = [m.start() for m in re.finditer(re.escape(digits), k)]
    for pos in reversed(hits):
        r = _try(k, pos)
        if r:
            return r
    raise SystemExit("token table start not found")


def _try(k, pos):
    # Walk back: token table is 256 NUL-terminated strings; find the start by
    # trying candidate starts and checking token_index right after it.
    for start in range(pos, max(0, pos - 4096), -1):
        if start and k[start - 1] != 0:
            continue
        # parse 256 strings
        o = start
        offs = []
        ok = True
        for _ in range(256):
            offs.append(o - start)
            e = k.find(b"\x00", o)
            if e < 0 or e - o > 64 or e == o:
                ok = False
                break
            o = e + 1
        if not ok:
            continue
        idx_start = (o + 3) & ~3
        for align in sorted({(o + a - 1) & ~(a - 1) for a in (2, 4, 8, 16)}):
            idx = struct.unpack_from("<256H", k, align)
            if list(idx) == offs:
                return start, offs, align
    return None


def main():
    kpath, out_vm, out_syms = sys.argv[1:4]
    k = decompress(kpath)
    open(out_vm, "wb").write(k)
    tt_start, offs, ti_start = find_token_table(k)
    tokens = []
    for off in offs:
        e = k.find(b"\x00", tt_start + off)
        tokens.append(k[tt_start + off:e].decode("latin-1"))
    # markers precede token_table: array of u32, aligned; names precede markers.
    # num_syms precedes names; addresses precede num_syms.
    # Find markers: walk back from token table over u32 values that increase from 0.
    o = tt_start & ~3
    while struct.unpack_from("<I", k, o - 4)[0] == 0:
        o -= 4
    markers = []
    p = o - 4
    while p > 0:
        v = struct.unpack_from("<I", k, p)[0]
        markers.append(v)
        if v == 0:
            break
        p -= 4
    markers.reverse()
    markers_start = p
    nmarkers = len(markers)
    # names stream ends at markers_start (maybe padded). num_syms sits before names.
    # Try candidate num_syms positions: value N with (N+255)//256 == nmarkers
    found = None
    for q in range(markers_start - 4, max(0, markers_start - 8_000_000), -4):
        n = struct.unpack_from("<I", k, q)[0]
        if (n + 255) // 256 == nmarkers and n > 1000:
          for names_start in sorted({(q + 4 + a - 1) & ~(a - 1) for a in (4, 8, 16)}):
            r = names_start
            good = True
            for i in range(n):
                if i % 256 == 0 and markers[i // 256] != r - names_start:
                    good = False
                    break
                r += 1 + k[r]
            if good and r <= markers_start:
                found = (q, n, names_start)
                break
          if found:
            break
    if not found:
        raise SystemExit("num_syms not found")
    q, n, names_start = found
    a_end = q
    while struct.unpack_from("<I", k, a_end - 4)[0] == 0:
        a_end -= 4
    addrs = struct.unpack_from("<%dI" % n, k, a_end - 4 * n)
    r = names_start
    with open(out_syms, "w") as f:
        for i in range(n):
            ln = k[r]
            s = "".join(tokens[b] for b in k[r + 1:r + 1 + ln])
            r += 1 + ln
            f.write("%08x %s %s\n" % (addrs[i], s[0], s[1:]))
    print("vmlinux", len(k), "bytes; syms", n, "token_table @", hex(tt_start), "first addr", hex(addrs[0]))


if __name__ == "__main__":
    main()
