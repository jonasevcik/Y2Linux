#!/usr/bin/env python3
"""Find loads/stores whose base register holds a constant in a given address
range (naive linear constant tracking of mov/movw/movt/orr/add/ldr-literal).

usage: mmio_scan.py <vmlinux> <syms.txt> <lo_hex> <hi_hex> [func-regex]
Prints: function  insn-address  mnemonic  effective-address
"""
import importlib.util
import os
import re
import sys

import capstone
from capstone import arm

_spec = importlib.util.spec_from_file_location("stockdis", os.path.join(os.path.dirname(os.path.abspath(__file__)), "dis.py"))
D = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(D)


def main():
    vm, sy, lo, hi = sys.argv[1:5]
    lo, hi = int(lo, 16), int(hi, 16)
    frx = re.compile(sys.argv[5]) if len(sys.argv) > 5 else None
    k, syms = D.load(vm, sy)
    im = D.Img(k, syms)
    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
    md.detail = True
    for a, t, n in syms:
        if t not in "tTwW" or (frx and not frx.search(n)):
            continue
        sz = im.size_of(a)
        if sz <= 0 or sz > 0x10000:
            continue
        o = a - D.BASE
        regs = {}
        for ins in md.disasm(k[o:o + sz], a):
            ops = ins.operands
            mn = ins.mnemonic
            try:
                if mn in ("mov", "movw") and len(ops) == 2 and ops[1].type == arm.ARM_OP_IMM:
                    regs[ins.reg_name(ops[0].reg)] = ops[1].imm & 0xffffffff
                    continue
                if mn == "movt":
                    d = ins.reg_name(ops[0].reg)
                    lo16 = regs.get(d)
                    regs[d] = None if lo16 is None else ((ops[1].imm & 0xffff) << 16) | (lo16 & 0xffff)
                    continue
                if mn in ("add", "orr", "sub") and len(ops) == 3 and ops[2].type == arm.ARM_OP_IMM:
                    s = regs.get(ins.reg_name(ops[1].reg))
                    i = ops[2].imm & 0xffffffff
                    regs[ins.reg_name(ops[0].reg)] = None if s is None else {"add": (s + i), "orr": s | i, "sub": s - i}[mn] & 0xffffffff
                    continue
                if mn.startswith("ldr") and len(ops) == 2 and ops[1].type == arm.ARM_OP_MEM and ops[1].mem.base == arm.ARM_REG_PC:
                    regs[ins.reg_name(ops[0].reg)] = im.u32(ins.address + 8 + ops[1].mem.disp)
                    continue
                if (mn.startswith("ldr") or mn.startswith("str")) and ops and ops[-1].type == arm.ARM_OP_MEM:
                    m = ops[-1].mem
                    b = regs.get(ins.reg_name(m.base))
                    if b is not None and m.index == 0:
                        ea = (b + m.disp) & 0xffffffff
                        if lo <= ea < hi:
                            print("%-40s %08x %-6s 0x%08x" % (n, ins.address, mn, ea))
                    if mn.startswith("ldr"):
                        regs[ins.reg_name(ops[0].reg)] = None
                    continue
                if mn in ("bl", "blx"):
                    for r in ("r0", "r1", "r2", "r3", "r12", "lr"):
                        regs.pop(r, None)
                    continue
                if ops and ops[0].type == arm.ARM_OP_REG and not mn.startswith(("cmp", "cmn", "tst", "teq", "b", "push", "stm")):
                    regs[ins.reg_name(ops[0].reg)] = None
            except Exception:
                pass


if __name__ == "__main__":
    main()
