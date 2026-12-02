#!/usr/bin/env python3
"""List constant-argument calls to LK GPIO setters (Thumb). usage: lkgpiocalls.py <lk.bin> name=hexaddr ...
For each BL to a target, looks back 10 instructions for r0/r1 immediates (movs/mov.w/movw/movt)."""
import importlib.util, os, sys
from capstone import CS_ARCH_ARM, CS_MODE_THUMB, Cs
sp = importlib.util.spec_from_file_location("lkdis", os.path.join(os.path.dirname(os.path.abspath(__file__)), "lkdis.py"))
m = importlib.util.module_from_spec(sp); sp.loader.exec_module(m)
b = m.load(sys.argv[1]); B = m.BASE
tg = {int(a.split('=')[1], 16): a.split('=')[0] for a in sys.argv[2:]}
md = Cs(CS_ARCH_ARM, CS_MODE_THUMB)
def imm(s):
    try: return int(s.split('#')[-1], 0)
    except ValueError: return None
for o in range(0, len(b) - 4, 2):
    t = m.bl_target(b, o)
    if t not in tg: continue
    regs = {}
    start = max(0, o - 40)
    for ins in md.disasm(b[start:o], B + start):
        ops = ins.op_str.split(', ')
        if ins.mnemonic in ('movs', 'mov.w', 'movw', 'mov') and len(ops) == 2 and ops[1].startswith('#'):
            regs[ops[0]] = imm(ops[1]) & 0xffff if ins.mnemonic == 'movw' else imm(ops[1])
        elif ins.mnemonic == 'movt' and ops[0] in regs and regs[ops[0]] is not None:
            regs[ops[0]] = (regs[ops[0]] & 0xffff) | (imm(ops[1]) << 16)
        elif ins.mnemonic.startswith('bl'):
            regs = {}
        elif len(ops) >= 1 and ops[0] in ('r0', 'r1'):
            regs[ops[0]] = None
    r0, r1 = regs.get('r0'), regs.get('r1')
    f = lambda v: '?' if v is None else ('%d' % (v & 0xff) if v & 0x80000000 else hex(v))
    print('%08x %s(pin=%s, %s)' % (B + o, tg[t], f(r0), f(r1)))
