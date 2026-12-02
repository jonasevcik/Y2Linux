#!/usr/bin/env python3
"""Find literal-pool refs to a string in an MTK LK image (512-byte header, load 0x81e00000).
usage: lkref.py <lk.bin> <substring> [base]"""
import struct, sys
d = open(sys.argv[1], 'rb').read()[512:]
base = int(sys.argv[3], 16) if len(sys.argv) > 3 else 0x81e00000
s = sys.argv[2].encode()
o = d.find(s)
while o >= 0:
    st = d.rfind(b'\0', 0, o) + 1
    a = base + st
    refs = [base + i for i in range(0, len(d) - 3, 4) if struct.unpack_from('<I', d, i)[0] == a]
    print('string @%08x %r refs %s' % (a, d[st:d.find(b'\0', o)][:60], ' '.join('%08x' % r for r in refs)))
    o = d.find(s, o + 1)
