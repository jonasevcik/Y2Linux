#!/usr/bin/env python3
"""List constant arguments at BL call sites.

usage: regcalls.py <vmlinux> <syms.txt> <func-regex> <callee-regex> [nargs]

Linear scan per function with naive constant tracking of mov/movw/movt/orr/
add/ldr-literal; r0-r3/ip/lr are clobbered at each BL. Branch joins are not
modelled, so values right after a branch target can be stale ("?" = unknown).
"""
import os
import re
import sys

import importlib.util  # noqa: E402
import capstone  # noqa: E402
from capstone import arm  # noqa: E402
_spec = importlib.util.spec_from_file_location("stockdis", os.path.join(os.path.dirname(os.path.abspath(__file__)), "dis.py"))
D = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(D)


def main():
    vm, sy, fre, cre = sys.argv[1:5]
    nargs = int(sys.argv[5]) if len(sys.argv) > 5 else 2
    k, syms = D.load(vm, sy)
    im = D.Img(k, syms)
    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
    md.detail = True
    frx, crx = re.compile(fre), re.compile(cre)
    for a, t, n in syms:
        if t not in "tTwW" or not frx.search(n):
            continue
        sz = im.size_of(a)
        o = a - D.BASE
        regs = {}
        for ins in md.disasm(k[o:o + sz], a):
            ops = ins.operands
            mn = ins.mnemonic
            def rn(op):
                return ins.reg_name(op.reg)
            try:
                if mn in ("mov", "movw", "mvn") and len(ops) == 2 and ops[0].type == arm.ARM_OP_REG:
                    d = rn(ops[0])
                    if ops[1].type == arm.ARM_OP_IMM:
                        v = ops[1].imm & 0xffffffff
                        regs[d] = (~v & 0xffffffff) if mn == "mvn" else v
                    elif ops[1].type == arm.ARM_OP_REG and ops[1].shift.type == 0:
                        regs[d] = regs.get(rn(ops[1]))
                    else:
                        regs[d] = None
                elif mn == "movt":
                    d = rn(ops[0])
                    lo = regs.get(d)
                    regs[d] = None if lo is None else ((ops[1].imm & 0xffff) << 16) | (lo & 0xffff)
                elif mn in ("orr", "add", "sub", "bic", "eor") and len(ops) == 3 and ops[2].type == arm.ARM_OP_IMM:
                    d, s = rn(ops[0]), regs.get(rn(ops[1]))
                    i = ops[2].imm & 0xffffffff
                    if s is None:
                        regs[d] = None
                    else:
                        regs[d] = {"orr": s | i, "add": (s + i) & 0xffffffff, "sub": (s - i) & 0xffffffff,
                                   "bic": s & ~i, "eor": s ^ i}[mn]
                elif mn == "ldr" and len(ops) == 2 and ops[1].type == arm.ARM_OP_MEM and ops[1].mem.base == arm.ARM_REG_PC:
                    regs[rn(ops[0])] = im.u32(ins.address + 8 + ops[1].mem.disp)
                elif mn in ("bl", "blx"):
                    if ops[0].type == arm.ARM_OP_IMM:
                        tgt = ops[0].imm & 0xffffffff
                        tn = im.name_at(tgt)
                        if crx.search(tn):
                            vals = []
                            for r in ("r0", "r1", "r2", "r3")[:nargs]:
                                v = regs.get(r)
                                vals.append("?" if v is None else "0x%x" % v)
                            print("%s  %08x  %-28s %s(%s)" % (n, ins.address, "", tn, ", ".join(vals)))
                    for r in ("r0", "r1", "r2", "r3", "r12", "ip", "lr"):
                        regs.pop(r, None)
                else:
                    # any other instruction writing a register makes it unknown
                    if ops and ops[0].type == arm.ARM_OP_REG and mn not in ("cmp", "cmn", "tst", "teq", "str", "strb", "strh", "push", "stm", "stmdb") and not mn.startswith("b") and not mn.startswith("str"):
                        regs[rn(ops[0])] = None
                    if mn.startswith("ldm") or mn.startswith("pop"):
                        for op in ops[1:]:
                            if op.type == arm.ARM_OP_REG:
                                regs[rn(op)] = None
            except Exception as e:
                print('ERR', hex(ins.address), mn, ins.op_str, e, file=sys.stderr)


if __name__ == "__main__":
    main()
