#!/usr/bin/env python3
"""Small 8051 disassembler (linear sweep), for SPT511x wheel firmware images.

usage: d8051.py <image.bin> [length] [start] [end]
Prints: address  bytes  mnemonic operands
"""
import sys

R = ["R%d" % i for i in range(8)]

SFR = {0x80: "P0", 0x81: "SP", 0x82: "DPL", 0x83: "DPH", 0x87: "PCON", 0x88: "TCON", 0x89: "TMOD",
       0x8A: "TL0", 0x8B: "TL1", 0x8C: "TH0", 0x8D: "TH1", 0x90: "P1", 0x98: "SCON", 0x99: "SBUF",
       0xA0: "P2", 0xA8: "IE", 0xB0: "P3", 0xB8: "IP", 0xD0: "PSW", 0xE0: "ACC", 0xF0: "B"}


def d(x):
    return SFR.get(x, "%02xh" % x) if x >= 0x80 else "%02xh" % x


def bit(x):
    if x < 0x80:
        return "%02xh.%d" % (0x20 + x // 8, x % 8)
    base = x & 0xF8
    return "%s.%d" % (SFR.get(base, "%02xh" % base), x & 7)


def decode(b, pc):
    op = b[pc]
    g = lambda i: b[pc + i] if pc + i < len(b) else 0
    rel = lambda i: (pc + i + 1 + ((g(i) ^ 0x80) - 0x80)) & 0xFFFF
    lo = op & 0x0F
    hi = op >> 4
    # register / indirect families
    if lo >= 8 or lo in (6, 7):
        src = R[lo - 8] if lo >= 8 else "@R%d" % (lo - 6)
        fam = {0x0: ("INC", "%s"), 0x1: ("DEC", "%s"), 0x2: ("ADD", "A,%s"), 0x3: ("ADDC", "A,%s"),
               0x4: ("ORL", "A,%s"), 0x5: ("ANL", "A,%s"), 0x6: ("XRL", "A,%s"), 0x9: ("SUBB", "A,%s"),
               0xC: ("XCH", "A,%s"), 0xE: ("MOV", "A,%s"), 0xF: ("MOV", "%s,A")}
        if hi in fam:
            m, f = fam[hi]
            return 1, m, f % src
        if hi == 0x7:
            return 2, "MOV", "%s,#%02xh" % (src, g(1))
        if hi == 0x8:
            return 2, "MOV", "%s,%s" % (d(g(1)), src)
        if hi == 0xA:
            return 2, "MOV", "%s,%s" % (src, d(g(1)))
        if hi == 0xB:
            return 3, "CJNE", "%s,#%02xh,%04x" % (src, g(1), rel(2))
        if hi == 0xD:
            if lo >= 8:
                return 2, "DJNZ", "%s,%04x" % (src, rel(1))
            return 1, "XCHD", "A,%s" % src
    # AJMP / ACALL
    if (op & 0x1F) == 0x01:
        a = ((pc + 2) & 0xF800) | ((op >> 5) << 8) | g(1)
        return 2, "AJMP", "%04x" % a
    if (op & 0x1F) == 0x11:
        a = ((pc + 2) & 0xF800) | ((op >> 5) << 8) | g(1)
        return 2, "ACALL", "%04x" % a
    T = {
        0x00: (1, "NOP", ""), 0x02: (3, "LJMP", "%04x" % (g(1) << 8 | g(2))), 0x03: (1, "RR", "A"),
        0x04: (1, "INC", "A"), 0x05: (2, "INC", d(g(1))),
        0x10: (3, "JBC", "%s,%04x" % (bit(g(1)), rel(2))), 0x12: (3, "LCALL", "%04x" % (g(1) << 8 | g(2))),
        0x13: (1, "RRC", "A"), 0x14: (1, "DEC", "A"), 0x15: (2, "DEC", d(g(1))),
        0x20: (3, "JB", "%s,%04x" % (bit(g(1)), rel(2))), 0x22: (1, "RET", ""), 0x23: (1, "RL", "A"),
        0x24: (2, "ADD", "A,#%02xh" % g(1)), 0x25: (2, "ADD", "A,%s" % d(g(1))),
        0x30: (3, "JNB", "%s,%04x" % (bit(g(1)), rel(2))), 0x32: (1, "RETI", ""), 0x33: (1, "RLC", "A"),
        0x34: (2, "ADDC", "A,#%02xh" % g(1)), 0x35: (2, "ADDC", "A,%s" % d(g(1))),
        0x40: (2, "JC", "%04x" % rel(1)), 0x42: (2, "ORL", "%s,A" % d(g(1))),
        0x43: (3, "ORL", "%s,#%02xh" % (d(g(1)), g(2))), 0x44: (2, "ORL", "A,#%02xh" % g(1)),
        0x45: (2, "ORL", "A,%s" % d(g(1))),
        0x50: (2, "JNC", "%04x" % rel(1)), 0x52: (2, "ANL", "%s,A" % d(g(1))),
        0x53: (3, "ANL", "%s,#%02xh" % (d(g(1)), g(2))), 0x54: (2, "ANL", "A,#%02xh" % g(1)),
        0x55: (2, "ANL", "A,%s" % d(g(1))),
        0x60: (2, "JZ", "%04x" % rel(1)), 0x62: (2, "XRL", "%s,A" % d(g(1))),
        0x63: (3, "XRL", "%s,#%02xh" % (d(g(1)), g(2))), 0x64: (2, "XRL", "A,#%02xh" % g(1)),
        0x65: (2, "XRL", "A,%s" % d(g(1))),
        0x70: (2, "JNZ", "%04x" % rel(1)), 0x72: (2, "ORL", "C,%s" % bit(g(1))), 0x73: (1, "JMP", "@A+DPTR"),
        0x74: (2, "MOV", "A,#%02xh" % g(1)), 0x75: (3, "MOV", "%s,#%02xh" % (d(g(1)), g(2))),
        0x80: (2, "SJMP", "%04x" % rel(1)), 0x82: (2, "ANL", "C,%s" % bit(g(1))),
        0x83: (1, "MOVC", "A,@A+PC"), 0x84: (1, "DIV", "AB"),
        0x85: (3, "MOV", "%s,%s" % (d(g(2)), d(g(1)))),
        0x90: (3, "MOV", "DPTR,#%04x" % (g(1) << 8 | g(2))), 0x92: (2, "MOV", "%s,C" % bit(g(1))),
        0x93: (1, "MOVC", "A,@A+DPTR"), 0x94: (2, "SUBB", "A,#%02xh" % g(1)),
        0x95: (2, "SUBB", "A,%s" % d(g(1))),
        0xA0: (2, "ORL", "C,/%s" % bit(g(1))), 0xA2: (2, "MOV", "C,%s" % bit(g(1))),
        0xA3: (1, "INC", "DPTR"), 0xA4: (1, "MUL", "AB"), 0xA5: (1, "DB", "a5"),
        0xB0: (2, "ANL", "C,/%s" % bit(g(1))), 0xB2: (2, "CPL", bit(g(1))), 0xB3: (1, "CPL", "C"),
        0xB4: (3, "CJNE", "A,#%02xh,%04x" % (g(1), rel(2))), 0xB5: (3, "CJNE", "A,%s,%04x" % (d(g(1)), rel(2))),
        0xC0: (2, "PUSH", d(g(1))), 0xC2: (2, "CLR", bit(g(1))), 0xC3: (1, "CLR", "C"),
        0xC4: (1, "SWAP", "A"), 0xC5: (2, "XCH", "A,%s" % d(g(1))),
        0xD0: (2, "POP", d(g(1))), 0xD2: (2, "SETB", bit(g(1))), 0xD3: (1, "SETB", "C"),
        0xD4: (1, "DA", "A"), 0xD5: (3, "DJNZ", "%s,%04x" % (d(g(1)), rel(2))),
        0xE0: (1, "MOVX", "A,@DPTR"), 0xE2: (1, "MOVX", "A,@R0"), 0xE3: (1, "MOVX", "A,@R1"),
        0xE4: (1, "CLR", "A"), 0xE5: (2, "MOV", "A,%s" % d(g(1))),
        0xF0: (1, "MOVX", "@DPTR,A"), 0xF2: (1, "MOVX", "@R0,A"), 0xF3: (1, "MOVX", "@R1,A"),
        0xF4: (1, "CPL", "A"), 0xF5: (2, "MOV", "%s,A" % d(g(1))),
    }
    if op in T:
        return T[op]
    return 1, "DB", "%02x" % op


def main():
    b = open(sys.argv[1], "rb").read()
    n = int(sys.argv[2], 0) if len(sys.argv) > 2 else len(b)
    b = b[:n]
    start = int(sys.argv[3], 0) if len(sys.argv) > 3 else 0
    end = int(sys.argv[4], 0) if len(sys.argv) > 4 else n
    pc = start
    while pc < end:
        ln, m, o = decode(b, pc)
        print("%04x  %-9s %-6s %s" % (pc, b[pc:pc + ln].hex(" "), m, o))
        pc += ln


if __name__ == "__main__":
    main()
