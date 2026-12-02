#!/usr/bin/env python3
"""From an Android boot.img (or MTK kernel bin), extract the kernel and the SPT511x wheel firmware.

usage: wheelfw.py <boot.img|kernel.bin> <outdir>
Writes <outdir>/kernel.bin (MTK-wrapped zImage) when given a boot.img, <outdir>/vmlinux,
<outdir>/syms.txt (via kallsyms.py), <outdir>/spt511x_firmware.bin, <outdir>/spt511x_config.bin
and prints the tags and CRCs it finds.
"""
import binascii
import os
import re
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
BASE = 0xC0008000


def main():
    src, out = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    d = open(src, "rb").read()
    if d[:8] == b"ANDROID!":
        ksz, kaddr, rsz, raddr, ssz, saddr, tags, page = struct.unpack_from("<8I", d, 8)
        name = d[48:64].split(b"\x00")[0]
        cmdline = d[64:64 + 512].split(b"\x00")[0]
        print("boot.img: kernel", ksz, "ramdisk", rsz, "page", page, "name", name, "cmdline", cmdline)
        kern = d[page:page + ksz]
        kpath = os.path.join(out, "kernel.bin")
        open(kpath, "wb").write(kern)
    else:
        kpath = src
    vm = os.path.join(out, "vmlinux")
    sy = os.path.join(out, "syms.txt")
    subprocess.run([sys.executable, "-I", os.path.join(HERE, "kallsyms.py"), kpath, vm, sy], check=True)
    k = open(vm, "rb").read()
    banner = re.search(rb"Linux version [\x20-\x7e]+", k)
    print(banner.group().decode() if banner else "no banner")
    syms = {}
    order = []
    for line in open(sy):
        a, t, n = line.split(" ", 2)
        n = n.strip()
        syms[n] = int(a, 16)
        order.append(int(a, 16))
    order.sort()
    tags = [(hex(m.start() + BASE), m.group().decode()) for m in re.finditer(rb"20[0-9]{6}_[0-9a-fA-F]{8}", k)]
    print("tags:", tags)
    for nm in ("spt511x_firmware", "spt511x_config"):
        if nm not in syms:
            print(nm, "absent")
            continue
        a = syms[nm]
        nxt = min(x for x in order if x > a)
        blob = k[a - BASE:nxt - BASE]
        open(os.path.join(out, nm + ".bin"), "wb").write(blob)
        print(nm, hex(a), "symbol span", hex(len(blob)))
        if nm == "spt511x_firmware":
            for t_addr, t in tags:
                want = int(t.split("_")[1], 16)
                for n in range(0x400, len(blob) + 1):
                    if binascii.crc32(blob[:n]) & 0xFFFFFFFF == want:
                        print("  firmware length", hex(n), "matches tag", t)
                        break


if __name__ == "__main__":
    main()
