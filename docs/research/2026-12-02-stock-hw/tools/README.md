# Tools

Small offline readers used for these notes. Python 3 standard library, except `dis.py`, `regcalls.py` and
`mmio_scan.py`, which need `capstone` (5.0.6 was used). Run them on downloaded images in their own directory, with
`python3 -I`.

| Script | What it does |
|---|---|
| `remotezip.py` | Lists or extracts one member of a remote zip with HTTP range requests, e.g. `boot.img` from a stock release's `rom_y2.zip` without the whole download |
| `wheelfw.py` | From a stock `boot.img`: the kernel, `vmlinux` and `syms.txt` (through `kallsyms.py`), and the embedded SPT511x wheel firmware and config, with their tags and CRCs |
| `kallsyms.py` | Decompresses an MTK-wrapped ARM zImage and rebuilds its symbol table from kallsyms (Linux 3.4) |
| `dis.py`, `d.sh` | Disassembles stock kernel functions by name or address (`d.sh <workdir> <name>`) |
| `regcalls.py` | Lists constant arguments at call sites, e.g. every register a driver writes |
| `mmio_scan.py`, `basescan.py` | Find code that touches a given I/O address range |
| `d8051.py` | Linear-sweep 8051 disassembler for the wheel firmware images |
| `ext4cat.py` | Read-only ext4 reader (sparse images too), for files in `system.img` |
| `cpiogrep.py` | Lists or greps a gzip'd cpio ramdisk |
| `elfsym.py`, `dexcallers.py`, `dexmeth.py` | Symbols in stock `.so` files; callers and method bodies in stock `.dex` files |
| `lkdis.py`, `lk.sh` | Disassembles stock LK (Thumb-2, position independent, base 0x81E00000) and resolves its pc-relative data references |
| `lkgpio.py`, `pinmap.py` | Extract the board's GPIO defaults that LK writes at boot, and join them with the MT6582 DCT mode names into `ds-pinmap.tsv` |
| `lkgpiocalls.py`, `lkpmic.py`, `lkmovw.py`, `lkref.py` | In LK: constant-argument GPIO and PMIC calls, code that builds a given address, references to a string |
| `pmicjoin.py` | Joins `regcalls.py` output for the stock PMIC accessors into register/mask/shift per caller |
| `custled.py`, `lcmtab.py` | Dump the stock LED table and the panel init tables |
| `mtcdec.py` | Decodes the stock thermal `.conf` files |
| `dspage.sh` | Fetches single page images of the MT6323L datasheet from archive.org |
| `hw-probe.sh` | Not an offline reader: a read-only probe to run on a Y2 with Y2Linux (PMIC registers through debugfs, I2C read-probes, Bluetooth LE). Added 2026-12-14, not yet run on a player; see its header |

`lk.sh` and `dspage.sh` expect `S` to point at a work directory holding `venv/`, `tools/` and `dl/<release>/`.

Example, for one release:

```sh
python3 -I tools/wheelfw.py boot.img out/            # prints the wheel firmware tag and CRC
PYTHON=venv/bin/python tools/d.sh out/ spt511x_firmware_update
python3 -I tools/d8051.py out/spt511x_firmware.bin
```

No firmware images are kept here; they come from the public `y1-community/y1-stock-rom` releases.
