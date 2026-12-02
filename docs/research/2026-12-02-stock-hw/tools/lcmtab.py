#!/usr/bin/env python3
"""Dump MTK LCM_setting_table arrays ({u32 cmd; u8 count; u8 para[64];} = 72-byte rows).
usage: lcmtab.py <image> <file-offset-hex> [maxrows]
Stops at cmd 0xffd (REGFLAG_END_OF_TABLE); 0xffe rows are delays (count = ms).
"""
import struct, sys
d = open(sys.argv[1], 'rb').read(); o = int(sys.argv[2], 16); n = int(sys.argv[3]) if len(sys.argv) > 3 else 200
for i in range(n):
    cmd, cnt = struct.unpack_from('<IB', d, o + 72 * i)
    para = d[o + 72 * i + 5:o + 72 * i + 5 + min(cnt, 64)]
    if cmd == 0xffd:
        print('%3d END' % i); break
    if cmd == 0xffe:
        print('%3d DELAY %d ms' % (i, cnt)); continue
    print('%3d %02x [%d] %s' % (i, cmd, cnt, para.hex(' ')))
