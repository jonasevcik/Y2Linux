#!/usr/bin/env python3
"""Disassemble functions of a stock MTK 3.4 ARM vmlinux by symbol name.

usage: dis.py <vmlinux> <syms.txt> <name-or-regex> [more names...]
       dis.py <vmlinux> <syms.txt> --addr 0xc04a3088 [len]
       dis.py <vmlinux> <syms.txt> --refs <string-substring>   (functions that load a string address)
       dis.py <vmlinux> <syms.txt> --callers <symbol>           (functions that BL to a symbol)
       dis.py <vmlinux> <syms.txt> --data <symbol> [len]        (hex-dump a data symbol)

Annotates BL targets with symbol names and resolves PC-relative literal loads
(LDR rX,[pc,#n]) to symbol+offset or a quoted C string.
Load address: 0xc0008000 (vmlinux file offset 0).
"""
import bisect
import re
import struct
import sys

import capstone

BASE = 0xC0008000


def load(vm, sy):
    k = open(vm, "rb").read()
    syms = []
    for line in open(sy):
        a, t, n = line.rstrip("\n").split(" ", 2)
        syms.append((int(a, 16), t, n))
    syms.sort()
    return k, syms


class Img:
    def __init__(self, k, syms):
        self.k, self.syms = k, syms
        self.addrs = [s[0] for s in syms]
        self.by_name = {}
        for a, t, n in syms:
            self.by_name.setdefault(n, a)

    def name_at(self, a):
        i = bisect.bisect_right(self.addrs, a) - 1
        if i < 0:
            return hex(a)
        sa, t, n = self.syms[i]
        return n if sa == a else "%s+0x%x" % (n, a - sa)

    def size_of(self, a):
        i = bisect.bisect_right(self.addrs, a)
        while i < len(self.addrs) and self.addrs[i] == a:
            i += 1
        return (self.addrs[i] - a) if i < len(self.addrs) else 0x100

    def u32(self, a):
        o = a - BASE
        if 0 <= o <= len(self.k) - 4:
            return struct.unpack_from("<I", self.k, o)[0]
        return None

    def cstr(self, a):
        o = a - BASE
        if not (0 <= o < len(self.k)):
            return None
        e = self.k.find(b"\x00", o, o + 200)
        if e <= o:
            return None
        s = self.k[o:e]
        if all(32 <= c < 127 or c in (9, 10) for c in s) and len(s) >= 2:
            return s.decode()
        return None

    def describe(self, v):
        if v is None:
            return ""
        if 0xC0000000 <= v < BASE + len(self.k):
            s = self.cstr(v)
            if s:
                return '"%s"' % s.replace("\n", "\\n")[:90]
            return self.name_at(v)
        return ""

    def dis(self, a, n):
        md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
        md.detail = False
        o = a - BASE
        out = []
        for ins in md.disasm(self.k[o:o + n], a):
            ann = ""
            m = re.match(r"(\w+), \[pc, #(-?0x[0-9a-f]+|-?\d+)\]", ins.op_str)
            if ins.mnemonic.startswith("ldr") and m:
                lit = ins.address + 8 + int(m.group(2), 0)
                v = self.u32(lit)
                ann = " ; =0x%08x %s" % (v, self.describe(v)) if v is not None else ""
            elif ins.mnemonic in ("bl", "b", "blx", "beq", "bne", "bgt", "blt", "bge", "ble", "bhi", "bls", "bcc", "bcs") and ins.op_str.startswith("#"):
                t = int(ins.op_str[1:], 0)
                ann = " ; " + self.name_at(t)
            out.append("%08x  %-8s %-34s%s" % (ins.address, ins.mnemonic, ins.op_str, ann))
        return out


def main():
    vm, sy = sys.argv[1], sys.argv[2]
    args = sys.argv[3:]
    k, syms = load(vm, sy)
    im = Img(k, syms)
    if args[0] == "--addr":
        a = int(args[1], 16)
        n = int(args[2], 0) if len(args) > 2 else im.size_of(a)
        print("\n".join(im.dis(a, n)))
        return
    if args[0] == "--data":
        a = im.by_name[args[1]]
        n = int(args[2], 0) if len(args) > 2 else im.size_of(a)
        o = a - BASE
        for i in range(0, n, 16):
            b = k[o + i:o + i + 16]
            words = " ".join("%08x" % struct.unpack_from("<I", b, j)[0] for j in range(0, len(b) - 3, 4))
            print("%08x  %s  %s" % (a + i, b.hex(" "), words))
        return
    if args[0] in ("--refs", "--callers"):
        targets = set()
        if args[0] == "--refs":
            pat = args[1].encode()
            for m in re.finditer(re.escape(pat), k):
                st = k.rfind(b"\x00", 0, m.start()) + 1
                targets.add(BASE + st)
        else:
            targets.add(im.by_name[args[1]])
        hits = {}
        for a, t, n in syms:
            if t not in "tT":
                continue
            sz = im.size_of(a)
            if sz <= 0 or sz > 0x8000:
                continue
            for line in im.dis(a, sz):
                for tg in targets:
                    if ("=0x%08x" % tg) in line or (args[0] == "--callers" and line.split()[1] == "bl" and int(line.split()[2][1:], 0) == tg):
                        hits.setdefault(n, a)
        for n, a in sorted(hits.items(), key=lambda x: x[1]):
            print("%08x %s" % (a, n))
        return
    for pat in args:
        rx = re.compile("^(%s)$" % pat)
        for a, t, n in syms:
            if t in "tTwW" and rx.match(n):
                print("==== %s @ %08x (%d bytes)" % (n, a, im.size_of(a)))
                print("\n".join(im.dis(a, im.size_of(a))))


if __name__ == "__main__":
    main()
