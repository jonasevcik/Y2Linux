#!/usr/bin/env python3
"""Disassemble an MTK LK image (lk.bin with 0x200 "LK" header, Thumb-2, base 0x81E00000).

LK here is position independent: data is reached with `ldr rX,[pc,#n]` (an offset) then
`add rX, pc`. This tool resolves that pattern.

usage: lkdis.py <lk.bin> refs <string-substring>   (code that computes the string's address)
       lkdis.py <lk.bin> xref <hex-addr>           (code that computes exactly this address)
       lkdis.py <lk.bin> dis <hex-addr> [count]    (Thumb disassembly, PC-relative data resolved)
       lkdis.py <lk.bin> hex <hex-addr> [len]
       lkdis.py <lk.bin> bl <hex-target>           (Thumb BL call sites to target)
       lkdis.py <lk.bin> func <hex-addr>           (guess the enclosing function start: last push {.., lr})
"""
import struct
import sys

from capstone import CS_ARCH_ARM, CS_MODE_THUMB, Cs

BASE = 0x81E00000


def load(p):
    d = open(p, "rb").read()
    return d[0x200:] if d[8:10] == b"LK" else d


def cstr(b, o):
    if not 0 <= o < len(b):
        return None
    e = b.find(b"\0", o)
    s = b[o:e]
    if 3 <= len(s) < 200 and all(32 <= c < 127 or c in (9, 10, 13) for c in s):
        return s.decode()
    return None


def pcrel_refs(b):
    """Yield (ldr_addr, addpc_addr, target) for ldr-literal + add rX,pc pairs."""
    for o in range(0, len(b) - 2, 2):
        h = struct.unpack_from("<H", b, o)[0]
        if (h & 0xF800) != 0x4800:
            continue
        rd = (h >> 8) & 7
        la = ((BASE + o + 4) & ~3) + (h & 0xFF) * 4
        if not 0 <= la - BASE < len(b) - 4:
            continue
        v = struct.unpack_from("<I", b, la - BASE)[0]
        for k in range(1, 12):
            q = o + 2 * k
            if q + 2 > len(b):
                break
            h2 = struct.unpack_from("<H", b, q)[0]
            # ADD Rdn, PC (T2): 0100 0100 DN 1111 Rdn
            if (h2 & 0xFF78) == 0x4478 and ((h2 & 7) | ((h2 >> 4) & 8)) == rd:
                yield BASE + o, BASE + q, (BASE + q + 4 + v) & 0xFFFFFFFF
                break


def build(b):
    return list(pcrel_refs(b))


def dis(b, addr, count=80):
    md = Cs(CS_ARCH_ARM, CS_MODE_THUMB)
    md.skipdata = True
    o = addr - BASE
    pend = {}
    for ins in md.disasm(b[o:o + count * 4], addr):
        note = ""
        if ins.mnemonic.startswith("ldr") and "[pc" in ins.op_str:
            try:
                imm = int(ins.op_str.split("#")[-1].rstrip("]"), 0)
            except ValueError:
                imm = 0
            la = ((ins.address + 4) & ~3) + imm
            if 0 <= la - BASE < len(b) - 4:
                v = struct.unpack_from("<I", b, la - BASE)[0]
                note = "  ; =0x%08x" % v
                pend[ins.op_str.split(",")[0]] = v
        if ins.mnemonic == "add" and ins.op_str.endswith(", pc"):
            r = ins.op_str.split(",")[0]
            if r in pend:
                t = (ins.address + 4 + pend.pop(r)) & 0xFFFFFFFF
                note = "  ; -> 0x%08x" % t
                s = cstr(b, t - BASE)
                if s:
                    note += ' "%s"' % s.replace("\n", "\\n")
        print("%08x: %-8s %s%s" % (ins.address, ins.mnemonic, ins.op_str, note))


def bl_target(b, o):
    h1, h2 = struct.unpack_from("<HH", b, o)
    if (h1 & 0xF800) == 0xF000 and (h2 & 0xD000) in (0xD000, 0xC000):
        s = (h1 >> 10) & 1
        j1 = (h2 >> 13) & 1
        j2 = (h2 >> 11) & 1
        i1 = 1 - (j1 ^ s)
        i2 = 1 - (j2 ^ s)
        imm = (s << 24) | (i1 << 23) | (i2 << 22) | ((h1 & 0x3FF) << 12) | ((h2 & 0x7FF) << 1)
        if s:
            imm -= 1 << 25
        t = BASE + o + 4 + imm
        if (h2 & 0xD000) == 0xC000:
            t &= ~3
        return t
    return None


def main():
    b = load(sys.argv[1])
    cmd = sys.argv[2]
    if cmd in ("refs", "xref"):
        refs = build(b)
        if cmd == "refs":
            s = sys.argv[3].encode()
            i = b.find(s)
            while i >= 0:
                st = b.rfind(b"\0", 0, i) + 1
                users = [hex(a) for a, _, t in refs if t == BASE + st]
                print("string @%08x %r users=%s" % (BASE + st, cstr(b, st), users))
                i = b.find(s, i + 1)
        else:
            t = int(sys.argv[3], 16)
            print([hex(a) for a, _, x in refs if x == t])
    elif cmd == "dis":
        dis(b, int(sys.argv[3], 16), int(sys.argv[4]) if len(sys.argv) > 4 else 80)
    elif cmd == "hex":
        a = int(sys.argv[3], 16)
        n = int(sys.argv[4], 0) if len(sys.argv) > 4 else 256
        o = a - BASE
        for i in range(0, n, 16):
            print("%08x: %s" % (a + i, b[o + i:o + i + 16].hex(" ")))
    elif cmd == "bl":
        t = int(sys.argv[3], 16)
        for o in range(0, len(b) - 4, 2):
            if bl_target(b, o) == t:
                print("%08x" % (BASE + o))
    elif cmd == "func":
        a = int(sys.argv[3], 16) - BASE
        for o in range(a, max(0, a - 0x4000), -2):
            h = struct.unpack_from("<H", b, o)[0]
            h2 = struct.unpack_from("<H", b, o + 2)[0]
            if (h & 0xFF00) == 0xB500 or (h == 0xE92D and (h2 & 0x4000)):
                print("%08x" % (BASE + o))
                break


if __name__ == "__main__":
    main()
