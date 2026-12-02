#!/usr/bin/env python3
"""MTK LK (Thumb, 512-byte header, load 0x81e00000): map upmu-style accessors that call
pmic_config_interface(reg, val, mask, shift) and list their callers' constant r0.
usage: lkpmic.py <lk.bin> <pmic_config_interface-addr> <reg-hex,...>"""
import sys, capstone
d = open(sys.argv[1], 'rb').read()[512:]
base = 0x81e00000
pci = int(sys.argv[2], 16)
regs = {int(x, 16) for x in sys.argv[3].split(',')}
md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_THUMB); md.skipdata = True; md.detail = False
insns = list(md.disasm(d, base))
def imm(s):
    s = s.split('#')[-1]
    try: return int(s, 16) if s.startswith('0x') else int(s)
    except ValueError: return None
acc = {}
for i, ins in enumerate(insns):
    if ins.mnemonic == 'bl' and imm(ins.op_str) == pci:
        r = {}
        for w in insns[max(0, i - 6):i]:
            if w.mnemonic in ('movs', 'mov', 'mov.w', 'movw') and w.op_str.split(',')[0] in ('r0', 'r2', 'r3'):
                r[w.op_str.split(',')[0]] = imm(w.op_str)
        if r.get('r0') in regs:
            # accessor start: search back for push
            j = i
            while j > 0 and not insns[j].mnemonic.startswith('push'):
                j -= 1
            acc[insns[j].address] = (r.get('r0'), r.get('r2'), r.get('r3'))
for a, (reg, mask, sh) in sorted(acc.items()):
    callers = []
    for i, ins in enumerate(insns):
        if ins.mnemonic == 'bl' and imm(ins.op_str) == a:
            v = '?'
            for w in reversed(insns[max(0, i - 4):i]):
                if w.op_str.startswith('r0,'):
                    v = w.op_str.split(',', 1)[1].strip(); break
            callers.append('%08x:%s' % (ins.address, v))
    print('acc %08x reg=0x%x mask=%s sh=%s  callers %s' % (a, reg, hex(mask) if mask is not None else '?', sh, ' '.join(callers)))
