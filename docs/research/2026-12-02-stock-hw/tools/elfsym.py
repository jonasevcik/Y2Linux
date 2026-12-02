#!/usr/bin/env python3
"""Tiny ELF32 LE reader: list dynsyms, read bytes at vaddr, resolve relocations (R_ARM_RELATIVE/ABS32/GLOB_DAT).
usage: elfsym.py <so> syms | dump <sym> [len] | strat <vaddr>
"""
import struct, sys
def load(p):
    d=open(p,'rb').read()
    e_shoff,=struct.unpack_from('<I',d,0x20); e_shentsize,e_shnum,e_shstrndx=struct.unpack_from('<HHH',d,0x2e)
    e_phoff,=struct.unpack_from('<I',d,0x1c); e_phnum,=struct.unpack_from('<H',d,0x2c)
    secs=[]
    for i in range(e_shnum):
        secs.append(struct.unpack_from('<IIIIIIIIII',d,e_shoff+i*e_shentsize))
    phs=[struct.unpack_from('<IIIIIIII',d,e_phoff+i*32) for i in range(e_phnum)]
    return d,secs,phs
def v2o(phs,v):
    for p in phs:
        if p[0]==1 and p[2]<=v<p[2]+p[4]: return v-p[2]+p[1]
    return None
def cstr(d,o):
    e=d.index(b'\0',o); return d[o:e].decode('latin1')
def syms(d,secs):
    out={}
    for s in secs:
        if s[1] in (11,2):
            st=secs[s[6]]
            for i in range(s[5]//16):
                nm,val,sz,info,oth,shn=struct.unpack_from('<IIIBBH',d,s[4]+i*16)
                out[cstr(d,st[4]+nm)]=(val,sz,shn)
    return out
def relocs(d,secs,sy):
    r={}
    names=list(sy.items())
    dyn=None
    for s in secs:
        if s[1]==11: dyn=s
    dsyms=[]
    if dyn:
        st=secs[dyn[6]]
        for i in range(dyn[5]//16):
            nm,val,sz,info,oth,shn=struct.unpack_from('<IIIBBH',d,dyn[4]+i*16)
            dsyms.append((cstr(d,st[4]+nm),val))
    for s in secs:
        if s[1]==9:
            for i in range(s[5]//8):
                off,info=struct.unpack_from('<II',d,s[4]+i*8)
                r[off]=(info&0xff, dsyms[info>>8] if info>>8 < len(dsyms) else None)
    return r
if __name__=='__main__':
    d,secs,phs=load(sys.argv[1]); sy=syms(d,secs)
    if sys.argv[2]=='syms':
        for n,(v,s,shn) in sorted(sy.items(),key=lambda x:x[1][0]): print('%08x %6d %s'%(v,s,n))
    elif sys.argv[2]=='dump':
        v,s,_=sy[sys.argv[3]]; n=int(sys.argv[4],0) if len(sys.argv)>4 else s
        o=v2o(phs,v); rl=relocs(d,secs,sy)
        for i in range(0,n,4):
            w,=struct.unpack_from('<I',d,o+i); extra=''
            so=v2o(phs,w)
            if (v+i) in rl:
                t,ds=rl[v+i]; extra=' reloc%d %s'%(t,ds[0] if ds else '')
            if so is not None and 0<w:
                try:
                    st=cstr(d,so)
                    if st and all(32<=ord(c)<127 for c in st): extra+=' "%s"'%st
                except ValueError: pass
            print('%08x: %08x%s'%(v+i,w,extra))
