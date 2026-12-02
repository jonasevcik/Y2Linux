#!/usr/bin/env python3
"""Find callers of methods whose class matches CLASS_RE and name matches NAME_RE in a .dex.
usage: dexcallers.py <classes.dex> <class-substring> [name-regex]
Prints caller class->method  ==> callee name."""
import re, struct, sys

def uleb(d, o):
    r = s = 0
    while True:
        b = d[o]; o += 1; r |= (b & 0x7f) << s; s += 7
        if b < 0x80: return r, o

SIZES = {}
def sz(lo, hi, n):
    for i in range(lo, hi + 1): SIZES[i] = n
sz(0x00,0x01,1); sz(0x02,0x02,2); sz(0x03,0x03,3); sz(0x04,0x04,1); sz(0x05,0x05,2); sz(0x06,0x06,3)
sz(0x07,0x07,1); sz(0x08,0x08,2); sz(0x09,0x09,3); sz(0x0a,0x12,1); sz(0x13,0x13,2); sz(0x14,0x14,3)
sz(0x15,0x16,2); sz(0x17,0x17,3); sz(0x18,0x18,5); sz(0x19,0x1a,2); sz(0x1b,0x1b,3); sz(0x1c,0x1c,2)
sz(0x1d,0x1e,1); sz(0x1f,0x20,2); sz(0x21,0x21,1); sz(0x22,0x23,2); sz(0x24,0x26,3); sz(0x27,0x28,1)
sz(0x29,0x29,2); sz(0x2a,0x2c,3); sz(0x2d,0x3d,2); sz(0x3e,0x43,1); sz(0x44,0x6d,2); sz(0x6e,0x72,3)
sz(0x73,0x73,1); sz(0x74,0x78,3); sz(0x79,0x8f,1); sz(0x90,0xaf,2); sz(0xb0,0xcf,1); sz(0xd0,0xe2,2)
sz(0xe3,0xf9,1); sz(0xfa,0xfb,4); sz(0xfc,0xfd,3); sz(0xfe,0xff,2)

def main():
    d = open(sys.argv[1], 'rb').read()
    want_cls = sys.argv[2]; want_name = re.compile(sys.argv[3] if len(sys.argv) > 3 else '.')
    g = lambda off: struct.unpack_from('<I', d, off)[0]
    ns, so = g(0x38), g(0x3c); nt, to = g(0x40), g(0x44); nm, mo = g(0x58), g(0x5c); nc, co = g(0x60), g(0x64)
    def string(i):
        off = g(so + 4 * i); _, off = uleb(d, off); e = d.index(b'\0', off)
        return d[off:e].decode('utf-8', 'replace')
    types = [string(g(to + 4 * i)) for i in range(nt)]
    meths = []
    for i in range(nm):
        c, p, n = struct.unpack_from('<HHI', d, mo + 8 * i); meths.append((types[c], string(n)))
    targets = {i for i, (c, n) in enumerate(meths) if want_cls in c and want_name.search(n)}
    hits = {}
    for ci in range(nc):
        base = co + 32 * ci; cdo = g(base + 24)
        if not cdo: continue
        o = cdo
        sf, o = uleb(d, o); inf, o = uleb(d, o); dm, o = uleb(d, o); vm, o = uleb(d, o)
        for _ in range(sf + inf): _, o = uleb(d, o); _, o = uleb(d, o)
        midx = 0
        for k in range(dm + vm):
            if k == dm: midx = 0
            diff, o = uleb(d, o); _, o = uleb(d, o); code, o = uleb(d, o); midx += diff
            if not code: continue
            n = g(code + 12); ins = code + 16; pc = 0
            while pc < n:
                u = struct.unpack_from('<H', d, ins + 2 * pc)[0]; op = u & 0xff
                if op == 0 and u >> 8 in (1, 2, 3):
                    if u == 0x100: s = struct.unpack_from('<H', d, ins + 2 * pc + 2)[0]; pc += 4 + s * 2
                    elif u == 0x200: s = struct.unpack_from('<H', d, ins + 2 * pc + 2)[0]; pc += 2 + s * 4
                    else:
                        w = struct.unpack_from('<H', d, ins + 2 * pc + 2)[0]; s = struct.unpack_from('<I', d, ins + 2 * pc + 4)[0]
                        pc += 4 + (s * w + 1) // 2
                    continue
                if 0x6e <= op <= 0x72 or 0x74 <= op <= 0x78:
                    ref = struct.unpack_from('<H', d, ins + 2 * pc + 2)[0]
                    if ref in targets:
                        key = (meths[midx][0] + '->' + meths[midx][1], meths[ref][1])
                        hits[key] = hits.get(key, 0) + 1
                pc += SIZES[op]
    for (caller, callee), c in sorted(hits.items()):
        print('%-90s ==> %s (x%d)' % (caller, callee, c))
main()
