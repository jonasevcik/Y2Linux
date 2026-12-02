#!/usr/bin/env python3
"""List/grep a gzip'd newc cpio. usage: cpiogrep.py <ramdisk.img> <regex> [name-regex]"""
import gzip, re, sys
raw = open(sys.argv[1], "rb").read(); raw = raw[512:] if raw[8:14] == b"ROOTFS" else raw; d = gzip.decompress(raw); rx = re.compile(sys.argv[2].encode()); nrx = re.compile(sys.argv[3] if len(sys.argv) > 3 else r'\.rc$')
o = 0
while o < len(d):
    h = d[o:o+110]
    if h[:6] != b'070701': break
    nsz = int(h[94:102], 16); fsz = int(h[54:62], 16)
    name = d[o+110:o+110+nsz-1].decode(); o += 110 + nsz; o = (o + 3) & ~3
    data = d[o:o+fsz]; o += fsz; o = (o + 3) & ~3
    if name == 'TRAILER!!!': break
    if nrx.search(name):
        for i, line in enumerate(data.split(b'\n')):
            if rx.search(line): print('%s:%d: %s' % (name, i+1, line.decode('latin1').rstrip()))
