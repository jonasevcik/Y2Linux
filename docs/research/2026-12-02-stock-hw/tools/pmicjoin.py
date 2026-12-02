#!/usr/bin/env python3
"""Join regcalls output of pmic_config_interface(reg,val,mask,shift) with the field map built from
upmu_set_/upmu_get_ accessors (regcalls.py '^upmu_(set|get)_' 'pmic_(config|read)_interface' 4).
usage: pmicjoin.py <fieldmap.txt> <direct_callers.txt> [func-regex]
       pmicjoin.py <fieldmap.txt> --reg 0x3c        (list all fields of a register)"""
import re, sys
fm = {}
byreg = {}
for l in open(sys.argv[1]):
    m = re.match(r'(upmu_\w+)\s+\w+\s+pmic_(?:config|read)_interface\((\S+), (\S+), (\S+), (\S+)\)', l)
    if not m: continue
    n, reg, _, mask, sh = m.groups()
    name = re.sub(r'^upmu_(set|get)_', '', n)
    if '?' in (reg, mask, sh): continue
    k = (int(reg, 16), int(mask, 16), int(sh, 16))
    fm.setdefault(k, set()).add(name)
    byreg.setdefault(int(reg, 16), set()).add((int(sh, 16), int(mask, 16), name))
if sys.argv[2] == '--reg':
    r = int(sys.argv[3], 16)
    for sh, mask, name in sorted(byreg.get(r, ())):
        w = bin(mask).count('1')
        print('0x%04x [%d:%d] %s' % (r, sh + w - 1, sh, name))
    sys.exit()
rx = re.compile(sys.argv[3] if len(sys.argv) > 3 else '.')
for l in open(sys.argv[2]):
    m = re.match(r'(\S+)\s+(\S+)\s+(pmic_\w+)\((\S+), (\S+), (\S+), (\S+)\)', l)
    if not m or not rx.search(m.group(1)): continue
    f, a, callee, reg, val, mask, sh = m.groups()
    nm = '?'
    try:
        nm = '/'.join(sorted(fm.get((int(reg, 16), int(mask, 16), int(sh, 16)), {'?'})))
    except ValueError:
        pass
    print('%-28s %s %s(%s,val=%s,mask=%s,sh=%s)  %s' % (f, a, callee.replace('pmic_', '').replace('_interface', ''), reg, val, mask, sh, nm))
