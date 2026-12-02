#!/usr/bin/env python3
"""Extract the DWS GPIO default tables that MTK LK's mt_gpio_set_default_chip() writes.

usage: lkgpio.py <lk.bin> raw            (print the raw u16 arrays and where they live)
       lkgpio.py <lk.bin> tsv            (one row per pin: pin mode dir pullen pullsel dout)

The function writes u16 arrays to GPIO_BASE 0x10005000 + {0x000 DIR, 0x100 PULLEN, 0x200 PULLSEL,
0x400 DOUT, 0x600 MODE} + idx*0x10, reached through the GOT (LK is PIC Thumb-2). DIR/PULLEN/PULLSEL/
DOUT: 16 pins per word, bit = pin % 16. MODE: 5 pins per word, 3 bits at (pin % 5) * 3.
"""
import os
import struct
import sys

from capstone import CS_ARCH_ARM, CS_MODE_THUMB, Cs  # noqa: E402
import importlib.util  # noqa: E402

_spec = importlib.util.spec_from_file_location("lkdis", os.path.join(os.path.dirname(os.path.abspath(__file__)), "lkdis.py"))
lkdis = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(lkdis)

NPINS = 169


def tables(path):
    b = lkdis.load(path)
    B = lkdis.BASE
    refs = lkdis.build(b)
    s = b.find(b"[GPIO] %s: mt_gpio_set_default() done")
    user = [a for a, _, t in refs if t == B + s][0]
    # walk back to function start (push {r4, lr})
    o = user - B
    while struct.unpack_from("<H", b, o)[0] != 0xB510:
        o -= 2
    start = B + o
    md = Cs(CS_ARCH_ARM, CS_MODE_THUMB)
    got = None
    lits = {}
    seq = []
    cur = None
    for ins in md.disasm(b[o:o + 0x120], start):
        if ins.mnemonic == "ldr" and "[pc" in ins.op_str:
            imm = int(ins.op_str.split("#")[-1].rstrip("]"), 0)
            la = ((ins.address + 4) & ~3) + imm
            lits[ins.op_str.split(",")[0]] = struct.unpack_from("<I", b, la - B)[0]
        elif ins.mnemonic == "add" and ins.op_str.endswith(", pc") and got is None:
            r = ins.op_str.split(",")[0]
            got = ins.address + 4 + lits[r]
        elif ins.mnemonic == "ldr" and ins.op_str.startswith(("r1, [r4, r2]", "r2, [r4, r2]")):
            cur = {"got_off": lits["r2"]}
        elif ins.mnemonic == "cmp" and cur is not None and ins.op_str.startswith("r3, #"):
            cur["n"] = int(ins.op_str.split("#")[1], 0)
        elif ins.mnemonic == "add.w" and cur is not None and "#0x5" in ins.op_str and "0x10000000" not in ins.op_str:
            cur["reg"] = int(ins.op_str.split("#")[1], 0) - 0x5000
            seq.append(cur)
            cur = None
        if ins.mnemonic.startswith("b.w"):
            break
    out = {}
    for t in seq:
        p = struct.unpack_from("<I", b, got + t["got_off"] - B)[0]
        n = t["n"]
        out[t["reg"]] = (p, list(struct.unpack_from("<%dH" % n, b, p - B)))
    return start, got, out


NAMES = {0x000: "dir", 0x100: "pullen", 0x200: "pullsel", 0x300: "dinv", 0x400: "dout", 0x600: "mode"}


def main():
    start, got, t = tables(sys.argv[1])
    if sys.argv[2] == "raw":
        print("func %08x got %08x" % (start, got))
        for reg, (p, arr) in sorted(t.items()):
            print("%-8s +0x%03x @%08x n=%d: %s" % (NAMES.get(reg, "?"), reg, p, len(arr), " ".join("%04x" % x for x in arr)))
        return
    bit = lambda reg, pin: (t[reg][1][pin // 16] >> (pin % 16)) & 1 if reg in t else ""
    print("pin\tmode\tdir\tpullen\tpullsel\tdout")
    for pin in range(NPINS):
        mode = (t[0x600][1][pin // 5] >> ((pin % 5) * 3)) & 7
        print("%d\t%d\t%s\t%s\t%s\t%s" % (pin, mode, bit(0x000, pin), bit(0x100, pin), bit(0x200, pin), bit(0x400, pin)))


if __name__ == "__main__":
    main()
