#!/usr/bin/env python3
"""Minimal read-only ext4 reader (stdlib only). Handles Android sparse images too.

usage: ext4cat.py <img> ls <path>
       ext4cat.py <img> cat <path> [out]
       ext4cat.py <img> find [<path>]          (recursive listing with sizes)
       ext4cat.py <img> unsparse <out.raw>
"""
import os
import struct
import sys


def unsparse(src, dst):
    with open(src, "rb") as f, open(dst, "wb") as o:
        h = f.read(28)
        magic, maj, mn, fhs, chs, bs, tblk, tch, csum = struct.unpack("<IHHHHIIII", h)
        assert magic == 0xED26FF3A
        f.seek(fhs)
        for _ in range(tch):
            ct, _r, csz, tsz = struct.unpack("<HHII", f.read(chs))
            data_sz = tsz - chs
            if ct == 0xCAC1:
                o.write(f.read(data_sz))
            elif ct == 0xCAC2:
                fill = f.read(4)
                o.write(fill * (csz * bs // 4))
            elif ct == 0xCAC3:
                o.seek(csz * bs, 1)
            elif ct == 0xCAC4:
                f.read(data_sz)
        o.truncate()


class Ext4:
    def __init__(self, path):
        self.f = open(path, "rb")
        sb = self.read(1024, 1024)
        assert struct.unpack_from("<H", sb, 0x38)[0] == 0xEF53, "not ext2/3/4"
        self.bs = 1024 << struct.unpack_from("<I", sb, 0x18)[0]
        self.ipg = struct.unpack_from("<I", sb, 0x28)[0]
        self.isz = struct.unpack_from("<H", sb, 0x58)[0]
        incompat = struct.unpack_from("<I", sb, 0x60)[0]
        self.desc = struct.unpack_from("<H", sb, 0xFE)[0] if incompat & 0x80 else 32
        self.desc = self.desc or 32
        self.first = struct.unpack_from("<I", sb, 0x14)[0]

    def read(self, off, n):
        self.f.seek(off)
        return self.f.read(n)

    def blk(self, b, n=1):
        return self.read(b * self.bs, n * self.bs)

    def inode(self, ino):
        g = (ino - 1) // self.ipg
        idx = (ino - 1) % self.ipg
        gd = self.read((self.first + 1) * self.bs + g * self.desc, self.desc)
        it = struct.unpack_from("<I", gd, 8)[0]
        if self.desc >= 64:
            it |= struct.unpack_from("<I", gd, 0x28)[0] << 32
        return self.read(it * self.bs + idx * self.isz, self.isz)

    def blocks(self, ino_raw):
        flags = struct.unpack_from("<I", ino_raw, 0x20)[0]
        iblock = ino_raw[0x28:0x28 + 60]
        if flags & 0x80000:  # extents
            yield from self._ext(iblock)
        else:
            ptrs = struct.unpack("<15I", iblock)
            for p in ptrs[:12]:
                if p:
                    yield (p, 1)
            for lvl, p in ((1, ptrs[12]), (2, ptrs[13]), (3, ptrs[14])):
                if p:
                    yield from self._ind(p, lvl)

    def _ind(self, p, lvl):
        arr = struct.unpack("<%dI" % (self.bs // 4), self.blk(p))
        for q in arr:
            if not q:
                continue
            if lvl == 1:
                yield (q, 1)
            else:
                yield from self._ind(q, lvl - 1)

    def _ext(self, node):
        magic, entries, mx, depth = struct.unpack_from("<HHHH", node, 0)
        assert magic == 0xF30A
        for i in range(entries):
            e = node[12 + 12 * i:24 + 12 * i]
            if depth == 0:
                lblk, ln, hi, lo = struct.unpack("<IHHI", e)
                if ln > 32768:
                    ln -= 32768  # uninitialized
                yield (lo | (hi << 32), ln)
            else:
                lblk, lo, hi, _ = struct.unpack("<IIHH", e)
                yield from self._ext(self.blk(lo | (hi << 32)))

    def data(self, ino):
        raw = self.inode(ino)
        size = struct.unpack_from("<I", raw, 4)[0] | (struct.unpack_from("<I", raw, 0x6C)[0] << 32)
        mode = struct.unpack_from("<H", raw, 0)[0]
        if (mode & 0xF000) == 0xA000 and size < 60:
            return raw[0x28:0x28 + size]
        out = bytearray()
        for b, n in self.blocks(raw):
            out += self.blk(b, n)
            if len(out) >= size:
                break
        return bytes(out[:size])

    def mode(self, ino):
        return struct.unpack_from("<H", self.inode(ino), 0)[0]

    def entries(self, ino):
        d = self.data(ino)
        o = 0
        while o + 8 <= len(d):
            ino2, rl, nl, ft = struct.unpack_from("<IHBB", d, o)
            if rl < 8:
                break
            if ino2:
                yield d[o + 8:o + 8 + nl].decode("utf-8", "replace"), ino2
            o += rl

    def lookup(self, path):
        ino = 2
        for part in [p for p in path.split("/") if p]:
            for n, i in self.entries(ino):
                if n == part:
                    ino = i
                    break
            else:
                raise SystemExit("not found: " + path)
        return ino

    def walk(self, ino, prefix):
        for n, i in self.entries(ino):
            if n in (".", ".."):
                continue
            m = self.mode(i)
            p = prefix + "/" + n
            if (m & 0xF000) == 0x4000:
                print("d", p)
                self.walk(i, p)
            else:
                sz = struct.unpack_from("<I", self.inode(i), 4)[0]
                print("f %10d %s" % (sz, p))


def main():
    img, cmd = sys.argv[1], sys.argv[2]
    with open(img, "rb") as f:
        if struct.unpack("<I", f.read(4))[0] == 0xED26FF3A:
            if cmd == "unsparse":
                unsparse(img, sys.argv[3])
                return
            raise SystemExit("sparse image: run 'unsparse' first")
    fs = Ext4(img)
    if cmd == "ls":
        for n, i in fs.entries(fs.lookup(sys.argv[3])):
            print(n)
    elif cmd == "cat":
        d = fs.data(fs.lookup(sys.argv[3]))
        if len(sys.argv) > 4:
            open(sys.argv[4], "wb").write(d)
        else:
            sys.stdout.buffer.write(d)
    elif cmd == "find":
        p = sys.argv[3] if len(sys.argv) > 3 else "/"
        fs.walk(fs.lookup(p), p.rstrip("/"))


if __name__ == "__main__":
    main()
