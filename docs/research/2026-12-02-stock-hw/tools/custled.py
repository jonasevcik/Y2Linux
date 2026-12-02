#!/usr/bin/env python3
"""Dump MTK cust_mt65xx_led table from a stock vmlinux (load 0xc0008000).
usage: custled.py <vmlinux> <table-vaddr> [n=7]
struct: char *name; int mode; int data; int clock_source, div, low_duration, high_duration, pmic_pad"""
import struct, sys
k = open(sys.argv[1], 'rb').read(); B = 0xc0008000
a = int(sys.argv[2], 16); n = int(sys.argv[3]) if len(sys.argv) > 3 else 7
def cstr(v):
    o = v - B
    if not 0 <= o < len(k): return '?%08x' % v
    return k[o:k.index(b'\0', o)].decode('latin1')
MODES = {0: 'NONE', 1: 'PWM', 2: 'GPIO', 3: 'PMIC', 4: 'CUST_LCM', 5: 'CUST_BLS_PWM'}
for i in range(n):
    f = struct.unpack_from('<8I', k, a - B + 32 * i)
    print('%-22s mode=%d(%s) data=%d  cfg clk=%d div=%d low=%d high=%d pmic_pad=%d' % (
        cstr(f[0]), f[1], MODES.get(f[1], '?'), f[2], f[3], f[4], f[5], f[6], f[7]))
