#!/usr/bin/env python3
"""Try to de-obfuscate MTK thermal .conf/.mtc lines (per-position shift). usage: mtcdec.py <file>"""
import sys
d = open(sys.argv[1], 'rb').read()
known = b'/proc/mtktz/mtktscpu'
for mod in range(85, 100):
    for per in range(2, 16):
        for line in d.split(b'\n'):
            if len(line) < len(known): continue
            out = bytes(((c - 0x20 - (i % per)) % mod) + 0x20 if 0x20 <= c < 0x7f else c for i, c in enumerate(line))
            if out.startswith(b'/proc/mtktz/'):
                print(mod, per)
                for l2 in d.split(b'\n'):
                    print(bytes(((c - 0x20 - (i % per)) % mod) + 0x20 if 0x20 <= c < 0x7f else c for i, c in enumerate(l2)).decode('latin1'))
                sys.exit()
print('no match')
