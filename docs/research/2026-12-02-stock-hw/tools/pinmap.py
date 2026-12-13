#!/usr/bin/env python3
"""Build the Y2 board pin map: LK DWS defaults (lkgpio.py tsv) + MT6582.fig mode names + users.

usage: pinmap.py <pinmap-raw.tsv> <MT6582.fig> > pinmap.tsv
"""
import re
import sys

STOCK = {
    3: "msdc1 card-detect EINT3, active low (msdc_enable_cd_irq; msdc1_hw flags 0x3e3 CD_PIN_EN, cd_level 0)",
    6: "button EINT6 (tpd_probe, kpd_1key)", 7: "button EINT7 (tpd_probe, kpd_2key)",
    8: "AW87559 enable (aw87559_on/off, Speaker_Init)",
    9: "button EINT9 (tpd_probe, kpd_3key)", 10: "button EINT10 (tpd_probe, kpd_4key)",
    15: "CS43131 rail switch (cs43131_on/power_down)", 16: "CS43131 HP detect EINT16 (cs43131_hp_eint_register)",
    17: "USB OTG ID, mode 4 IDDIG, EINT17 (mt_usb_otg_init)",
    18: "CS43131 rail switch", 20: "CS43131 rail switch",
    21: "PWRAP SPI (PMIC)", 22: "PWRAP SPI (PMIC)", 23: "PWRAP SPI (PMIC)", 24: "PWRAP SPI (PMIC)",
    25: "MT6323 IRQ EINT25 (PMIC_EINT_SETTING)",
    26: "MT6323 audio link: built-in mic uplink (stock HAL at record time)",
    27: "MT6323 audio link: built-in mic uplink (stock HAL at record time)",
    28: "MT6323 audio link: built-in mic uplink (stock HAL at record time)",
    29: "SIM (set_sim_gpio), leftover", 30: "SIM alt (set_sim_gpio), leftover", 31: "SIM (set_sim_gpio), leftover",
    32: "SIM (set_sim_gpio), leftover", 33: "SIM, leftover", 34: "SIM (set_sim_gpio), leftover",
    35: "32 kHz from PMIC", 36: "RGU reset output to PMIC", 37: "26 MHz clock request (hal_rtc_bbpu_pwdn drives low)",
    38: "clock request in",
    43: "I2S BCK to CS43131", 44: "I2S LRCK to CS43131", 46: "I2S data to CS43131",
    54: "OK button EINT54 (tpd_probe, kpd_okkey)", 55: "wheel EINT55 (tpd_probe)", 56: "wheel reset (tpd_suspend/resume)",
    74: "keypad row 0 (vol keys)", 75: "keypad col 0 (Vol-)", 167: "keypad col 1 (Vol+) [inf]",
    84: "I2C0 SDA (wheel)", 85: "I2C0 SCL (wheel)", 86: "I2C1 SDA (DAC, amp)", 87: "I2C1 SCL (DAC, amp)",
    91: "CONSYS/MT6627 interface", 93: "USB DRV_VBUS as GPIO (mt_usb_init_drvvbus/set_vbus)",
    94: "CONSYS/MT6627 interface", 95: "CONSYS/MT6627 interface", 96: "CONSYS/MT6627 interface",
    97: "CONSYS/MT6627 interface", 98: "CONSYS/MT6627 interface", 99: "CONSYS/MT6627 interface",
    100: "CONSYS/MT6627 interface", 101: "CONSYS/MT6627 interface", 102: "CONSYS/MT6627 interface",
    103: "CONSYS/MT6627 interface", 104: "CONSYS/MT6627 interface",
    108: "UART0 RX console (mtk_uart_switch_*)", 109: "UART0 TX console", 111: "UART TX switch (mtk_uart_switch_to_tx)",
    112: "LCM reset", 114: "camera VCAMA_LDO_EN (VCAMA_LDO_EN_fuc), leftover",
    119: "camera power (kdCISModulePowerOn), leftover",
}
for p in range(124, 130):
    STOCK[p] = "MSDC1 microSD"
for p in range(130, 141):
    STOCK[p] = "MSDC0 eMMC"
for p in range(157, 163):
    STOCK[p] = "DSI TX lanes 0/1 + clock (panel)"

Y2L = {6: "gpio-keys-polled", 7: "gpio-keys-polled", 9: "gpio-keys-polled", 10: "gpio-keys-polled", 54: "gpio-keys-polled",
       8: "amp enable-gpios", 15: "regulator dac15", 18: "regulator dac18", 20: "regulator dac20",
       25: "pmic-irq EINT", 55: "wheel-irq EINT", 56: "wheel reset-gpios", 112: "lcm-reset", 84: "i2c0", 85: "i2c0",
       86: "i2c1", 87: "i2c1", 43: "i2s-lk (LK mux kept)", 44: "i2s-lk (LK mux kept)", 46: "i2s-lk (LK mux kept)",
       108: "uart0-rx (sleep switch)", 109: "UART0 TX (LK mux kept)"}
for p in range(124, 130):
    Y2L[p] = "msdc1 (broken-cd polling)" if p == 124 else "msdc1"
for p in range(130, 141):
    Y2L[p] = "MSDC0 (LK mux kept)"
for p in range(157, 163):
    Y2L[p] = "DSI (LK mux kept)"
for p in (21, 22, 23, 24):
    Y2L[p] = "pwrap (LK mux kept)"
for p in (74, 75, 167):
    Y2L[p] = "keypad KP_MEM bit0/1 (LK mux kept)"
for p in [91] + list(range(94, 105)):
    Y2L[p] = "connectivity (LK mux kept)"
for p in (35, 36, 37, 38):
    Y2L[p] = "SPM/RGU/PMIC (LK mux kept)"

CLASS = {
    0: "CANDIDATE: input pull-up, no user", 2: "CANDIDATE: input pull-up, no user",
    3: "CANDIDATE: SD card detect (Y2Linux polls)",
    4: "CANDIDATE: output low, no user", 11: "CANDIDATE: output low, no user", 12: "CANDIDATE: output low, no user",
    13: "CANDIDATE: output low, no user (mode2 GPS_FRAME_SYNC; GPS dead)",
    14: "CANDIDATE: output HIGH, no user", 19: "CANDIDATE: output HIGH, no user",
    39: "CANDIDATE: output low, no user",
    30: "check: input, no pull, no user", 117: "check: input, no pull, no user",
    17: "known: OTG ID (usb-audio work)", 93: "known: OTG VBUS drive (usb-audio work)",
    45: "CANDIDATE: I2S data-in muxed, no source known (CS43131 has no SDOUT)",
    88: "template?: I2C2 muxed + pull-up, no stock device", 89: "template?: I2C2 muxed + pull-up, no stock device",
    90: "template?: DISP_PWM muxed, backlight is ISINK", 113: "template?: DSI_TE muxed (video-mode panel)",
    76: "template?: JTAG muxed", 77: "template?: JTAG muxed", 78: "template?: JTAG muxed", 79: "template?: JTAG muxed",
    92: "template?: keypad row 1 muxed, no key mapped", 168: "template?: keypad col 2 muxed, no key mapped",
    110: "unused: input, no pull (URXD1 alt)",
    116: "leftover: MSDC2_DAT0 alone (MSDC2 not wired)", 111: "leftover: modem UART TX",
    26: "PMIC audio link: carries the built-in mic uplink (correction 2026-12-13; no Y2Linux user yet)",
    27: "PMIC audio link: carries the built-in mic uplink (correction 2026-12-13; no Y2Linux user yet)",
    28: "PMIC audio link: carries the built-in mic uplink (correction 2026-12-13; no Y2Linux user yet)",
}
for p in list(range(29, 35)) + [114, 119, 122, 123] + list(range(141, 157)) + [50, 51, 52, 53, 59, 60, 62, 63] + list(range(66, 74)):
    CLASS.setdefault(p, "leftover: phone template (modem/SIM/camera)")


def main():
    fig = {}
    for l in open(sys.argv[2]):
        m = re.match(r"GPIO(\d+)\s*=\s*(.*)", l)
        if m:
            modes = re.findall(r"MODE(\d)\(([^)]*)\)", m.group(2))
            fig[int(m.group(1))] = ([n for _, n in modes], m.group(2).split()[-1])
    rows = [l.rstrip("\n").split("\t") for l in open(sys.argv[1])][1:]
    print("\t".join(["pin", "lk_mode", "lk_function", "dir", "pull", "dout", "reset_pull(fig)", "other_modes",
                     "stock_user", "y2linux_user", "class"]))
    for r in rows:
        p, m = int(r[0]), int(r[1])
        names, dflt = fig[p]
        fn = names[m] or "mode%d(empty)" % m
        d = "out" if r[2] == "1" else "in"
        pull = "none" if r[3] == "0" else ("up" if r[4] == "1" else "down")
        alt = ",".join("%d:%s" % (i, n) for i, n in enumerate(names) if n and i and i != m and not n.startswith("DBG_MON"))
        cls = CLASS.get(p, "")
        if not cls:
            if m == 0 and d == "in" and pull == "down":
                cls = "unused (DWS input pull-down)"
            elif p in Y2L or p in STOCK:
                cls = "used"
        print("\t".join([str(p), str(m), fn, d, pull, r[5] if d == "out" else "-", dflt, alt,
                         STOCK.get(p, ""), Y2L.get(p, ""), cls]))


if __name__ == "__main__":
    main()
