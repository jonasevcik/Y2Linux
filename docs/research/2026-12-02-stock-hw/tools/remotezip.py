#!/usr/bin/env python3
"""List or extract members of a remote zip via HTTP Range requests (stdlib only).

usage: remotezip.py <url> list
       remotezip.py <url> get <member-name> <out-path>
"""
import struct
import sys
import urllib.request
import zlib


def rng(url, start, end):
    req = urllib.request.Request(url, headers={"Range": "bytes=%d-%d" % (start, end), "User-Agent": "remotezip"})
    with urllib.request.urlopen(req) as r:
        return r.read()


def size(url):
    req = urllib.request.Request(url, method="HEAD", headers={"User-Agent": "remotezip"})
    with urllib.request.urlopen(req) as r:
        return int(r.headers["Content-Length"])


def central(url):
    n = size(url)
    tail = rng(url, max(0, n - 70000), n - 1)
    e = tail.rfind(b"PK\x05\x06")
    cd_size, cd_off = struct.unpack_from("<II", tail, e + 12)
    entries_total = struct.unpack_from("<H", tail, e + 10)[0]
    z64 = tail.rfind(b"PK\x06\x06")
    if cd_off == 0xFFFFFFFF or entries_total == 0xFFFF or z64 >= 0:
        cd_size, cd_off = struct.unpack_from("<QQ", tail, z64 + 40)
    cd = rng(url, cd_off, cd_off + cd_size - 1)
    o = 0
    out = []
    while o < len(cd) and cd[o:o + 4] == b"PK\x01\x02":
        meth, = struct.unpack_from("<H", cd, o + 10)
        csize, usize = struct.unpack_from("<II", cd, o + 20)
        nl, xl, cl = struct.unpack_from("<HHH", cd, o + 28)
        lho, = struct.unpack_from("<I", cd, o + 42)
        name = cd[o + 46:o + 46 + nl].decode("utf-8", "replace")
        extra = cd[o + 46 + nl:o + 46 + nl + xl]
        x = 0
        while x + 4 <= len(extra):
            hid, hl = struct.unpack_from("<HH", extra, x)
            if hid == 1:
                vals = list(struct.unpack_from("<%dQ" % (hl // 8), extra, x + 4))
                if usize == 0xFFFFFFFF:
                    usize = vals.pop(0)
                if csize == 0xFFFFFFFF:
                    csize = vals.pop(0)
                if lho == 0xFFFFFFFF:
                    lho = vals.pop(0)
            x += 4 + hl
        out.append((name, meth, csize, usize, lho))
        o += 46 + nl + xl + cl
    return out


def main():
    url, cmd = sys.argv[1], sys.argv[2]
    ents = central(url)
    if cmd == "list":
        for name, meth, cs, us, lho in ents:
            print("%12d %12d m%d %s" % (us, cs, meth, name))
        return
    want, outp = sys.argv[3], sys.argv[4]
    for name, meth, cs, us, lho in ents:
        if name == want or name.endswith("/" + want):
            h = rng(url, lho, lho + 29)
            nl, xl = struct.unpack_from("<HH", h, 26)
            data = rng(url, lho + 30 + nl + xl, lho + 30 + nl + xl + cs - 1)
            if meth == 8:
                data = zlib.decompressobj(-15).decompress(data)
            open(outp, "wb").write(data)
            print("wrote", outp, len(data))
            return
    raise SystemExit("member not found")


if __name__ == "__main__":
    main()
