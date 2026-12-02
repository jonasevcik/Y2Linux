#!/usr/bin/env python3
"""Find Thumb-2 movw/movt pairs (or pc-relative add/ldr) that build a given address in an MTK LK image.
usage: lkmovw.py <lk.bin> <hexaddr> [base=0x81e00000]"""
import struct, sys, capstone
d = open(sys.argv[1], 'rb').read()[512:]
base = int(sys.argv[3], 16) if len(sys.argv) > 3 else 0x81e00000
want = int(sys.argv[2], 16)
lo, hi = want & 0xffff, want >> 16
md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_THUMB); md.skipdata = True
for off in (0, 2):
    pend = {}
    for ins in md.disasm(d[off:], base + off):
        if ins.mnemonic in ('movw', 'mov.w', 'mov') and ('#0x%x' % lo) in ins.op_str and ins.op_str.endswith('#0x%x' % lo):
            pend[ins.op_str.split(',')[0]] = ins.address
        elif ins.mnemonic == 'movt' and ins.op_str.endswith('#0x%x' % hi):
            r = ins.op_str.split(',')[0]
            if r in pend and ins.address - pend[r] < 16:
                print('%08x movw/movt %s' % (pend[r], r))
        elif ins.mnemonic.startswith('ldr') and '[pc' in ins.op_str:
            try:
                disp = int(ins.op_str.split('#')[-1].rstrip(']'), 16)
            except ValueError:
                continue
            a = ((ins.address + 4) & ~3) + disp
            o = a - base
            if 0 <= o < len(d) - 3 and struct.unpack_from('<I', d, o)[0] == want:
                print('%08x ldr-literal %s' % (ins.address, ins.op_str))
