#!/usr/bin/env python3
"""Find functions that build an I/O virtual address with mov/movw + movt.
usage: basescan.py <vmlinux> <syms.txt> <movt-hi-regex e.g. f50[0-9a-f]|f40[0-9a-f]>"""
import sys, struct, bisect, re
k = open(sys.argv[1], 'rb').read(); B = 0xc0008000
syms = sorted((int(l.split()[0], 16), l.split()[2]) for l in open(sys.argv[2]) if l.split()[1] in 'tT')
addrs = [s[0] for s in syms]
rx = re.compile('^(%s)$' % sys.argv[3])
def name(a):
    i = bisect.bisect_right(addrs, a) - 1
    return syms[i][1]
end = syms[-1][0] - B
hits = {}
for o in range(0, min(end, len(k) - 4), 4):
    w = struct.unpack_from('<I', k, o)[0]
    if (w & 0x0ff00000) != 0x03400000:
        continue
    imm = ((w >> 4) & 0xf000) | (w & 0xfff); rd = (w >> 12) & 0xf
    if not rx.match('%x' % imm):
        continue
    low = None
    for j in range(1, 10):
        p = struct.unpack_from('<I', k, o - 4 * j)[0]
        if (p & 0x0ff00000) == 0x03000000 and ((p >> 12) & 0xf) == rd:  # MOVW
            low = ((p >> 4) & 0xf000) | (p & 0xfff); break
        if (p & 0x0fef0000) == 0x03a00000 and ((p >> 12) & 0xf) == rd:  # MOV imm (rotated)
            rot = ((p >> 8) & 0xf) * 2; v = p & 0xff
            low = ((v >> rot) | (v << (32 - rot))) & 0xffffffff & 0xffff; break
    if low is None:
        continue
    v = (imm << 16) | low
    hits.setdefault(v & 0xfffff000, set()).add(name(B + o))
for b in sorted(hits):
    print(hex(b), len(hits[b]), ' '.join(sorted(hits[b])[:10]))
