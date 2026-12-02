#!/usr/bin/env python3
"""Hex/units dump of one dex method's code with invoke/const/string annotations.
usage: dexmeth.py <dex> <class-descriptor> <method-name>"""
import struct, sys
sys.path.insert(0, '')
def uleb(d, o):
    r = s = 0
    while True:
        b = d[o]; o += 1; r |= (b & 0x7f) << s; s += 7
        if b < 0x80: return r, o
exec(open(sys.argv[0].replace('dexmeth.py', 'dexcallers.py')).read().split('def main')[0].split('def uleb')[0])
src = open(sys.argv[0].replace('dexmeth.py', 'dexcallers.py')).read()
SIZES = {}
exec(src[src.index('SIZES = {}'):src.index('def main')])
d = open(sys.argv[1], 'rb').read(); g = lambda off: struct.unpack_from('<I', d, off)[0]
ns, so = g(0x38), g(0x3c); nt, to = g(0x40), g(0x44); nm, mo = g(0x58), g(0x5c); nc, co = g(0x60), g(0x64)
def string(i):
    off = g(so + 4 * i); _, off = uleb(d, off); e = d.index(b'\0', off); return d[off:e].decode('utf-8', 'replace')
types = [string(g(to + 4 * i)) for i in range(nt)]
nf, fo = g(0x50), g(0x54)
fields = [(types[struct.unpack_from('<H', d, fo + 8*i)[0]], string(struct.unpack_from('<I', d, fo + 8*i + 4)[0])) for i in range(nf)]
meths = [(types[struct.unpack_from('<H', d, mo + 8*i)[0]], string(struct.unpack_from('<I', d, mo + 8*i + 4)[0])) for i in range(nm)]
for ci in range(nc):
    base = co + 32 * ci
    if types[g(base)] != sys.argv[2]: continue
    o = g(base + 24); sf, o = uleb(d, o); inf, o = uleb(d, o); dm, o = uleb(d, o); vm, o = uleb(d, o)
    for _ in range(sf + inf): _, o = uleb(d, o); _, o = uleb(d, o)
    midx = 0
    for k in range(dm + vm):
        if k == dm: midx = 0
        diff, o = uleb(d, o); _, o = uleb(d, o); code, o = uleb(d, o); midx += diff
        if meths[midx][1] != sys.argv[3] or not code: continue
        n = g(code + 12); ins = code + 16; pc = 0
        print('== %s->%s units=%d' % meths[midx] + (n,) if False else '== %s->%s units=%d' % (meths[midx][0], meths[midx][1], n))
        while pc < n:
            u = struct.unpack_from('<H', d, ins + 2*pc)[0]; op = u & 0xff
            if op == 0 and u >> 8 in (1, 2, 3): break
            L = SIZES[op]; units = [struct.unpack_from('<H', d, ins + 2*(pc+j))[0] for j in range(L)]
            ann = ''
            if 0x6e <= op <= 0x78 and op != 0x73: ann = '%s->%s' % meths[units[1]]
            elif op == 0x1a: ann = repr(string(units[1]))
            elif op == 0x12: ann = 'const/4 v%d, %d' % ((u >> 8) & 0xf, ((u >> 12) ^ 8) - 8)
            elif op == 0x13: ann = 'const/16 v%d, %d' % (u >> 8, struct.unpack('<h', struct.pack('<H', units[1]))[0])
            elif 0x52 <= op <= 0x6d: ann = '%s.%s' % fields[units[1]]
            print('%04x: %02x %s  %s' % (pc, op, ' '.join('%04x' % x for x in units), ann))
            pc += L
