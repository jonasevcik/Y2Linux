# Second pass: what the datasheets offer that stock and Y2Linux don't use (2026-12-02)

The first pass (HW-FINDINGS.md, posted as SchulzCode/Y2Linux#172) looked for what stock uses and Y2Linux doesn't.
This pass starts from the chip datasheets and asks two questions for each feature: is it wired on the Y2 board, and
does anyone use it? A datasheet feature counts as a finding only when board evidence backs it: a pin-mux setting, a
powered rail, a stock driver, or a Y2Linux capture. **Nothing ran on a player.** (The microphone was later tested on
a player, 2026-12-13. On 2026-12-14 the absence claims were re-graded in HW-FINDINGS.md, and the I2C2 and LED
lines below were corrected.)

Detail files:
- [DS-PMIC.md](DS-PMIC.md): MT6323.
- [DS-SOC.md](DS-SOC.md): MT6582 and the board pin map; full table in [ds-pinmap.tsv](ds-pinmap.tsv).
- [DS-PERIPH.md](DS-PERIPH.md): panel, speaker amp, MT6627, CS43131 leftovers, eMMC.
- New scripts are in [tools/](tools/). The LK ones are needed because LK is position-independent Thumb-2.

Sources:
- archive.org item [`mediatek_202304`](https://archive.org/details/mediatek_202304): MT6323L PMIC Data Sheet v1.3,
  MT6323L Design Notice, MT6582 Technical Brief v1.0, MT6592 Datasheet, MT6625L, and the `MT6582_MB` reference
  schematic. These are copies of MediaTek "Confidential" documents, so only facts and register addresses are cited
  here.
- MediaTek DCT `MT6582.fig` (DrvGen 03.13.6), as found in MT6582 KitKat kernel source trees, for the pin modes.
- [ST7701S SPEC v1.4](https://dl.espressif.com/AE/esp-iot-solution/ST7701S_SPEC_%20V1.4.pdf), GC9503V DS v1.00.
- Awinic AW87559 DS v1.4 and OCS OCA72559 v1.0.
- CS43131 DS1155F2.
- JEDEC eMMC 5.1.
- Stock LK, preloader and kernel 3.1.7 to 3.2.8.
- Y2Linux `upstream/main` b4ce22aa.

## The board, as far as the firmware shows it
- **The pin map is decoded.** LK writes every pin's mode, direction, pull and output on each boot
  (`mt_gpio_set_default_chip`). The decode matches every pin Y2Linux already knows: I2C0/1, wheel EINT55/reset 56,
  I2S 43/44/46, amp GPIO8, buttons 6/7/9/10/54, MSDC1, LCM reset 112, the CS43131 rails 15/18/20, PMIC IRQ 25, UART0,
  2-lane DSI, OTG ID 17.
  - The tables are byte-identical in all six LK images, so pin settings can't tell board revisions apart.
- **DRAM** is the LPDDR3 die of a Samsung eMCP. The preloader's EMI table pairs both Y2 eMMC names (FNX2MB, FN62MB)
  with one 1 GiB LPDDR3 rank. The part is likely KMFNX0012M / KMFN60012M [inf from Samsung naming].
- **No indicator LED that stock drives.** The stock LED table has only the LCD backlight, on all four PMIC current
  sinks. Whether an LED is fitted, for example one the charger lights by itself, was not checked.
- **No battery thermistor** [inf]. Y2Linux logged BATON for nearly four weeks; it stayed within 0.22 mV while the
  PMIC die went from 33 to 50 °C. An NTC would move about 190 LSB/K. So hardware cell-temperature protection isn't
  possible on this board. Stock also clears the PMIC's battery-hot cutoff.
- **EINT16 is the CS43131 interrupt pin**, not a jack switch (stock: level-low, 32 ms debounce).
- **The charger's pass transistor is outside the PMIC.**
  - The MT6323 design notice gives a "pulse charger" with an external pass element (BJT + N-MOSFET) driven from the
    VDRV ball [ds].
  - The charging heat is therefore made in that transistor on the board. The PMIC die only warms with it, after a
    lag.
  - This corrects the wording "turns into heat in the PMIC" in #172, and "the die dissipates" in Y2Linux
    `docs/knowledge/charging-current-policy.md:59`.
  - The heat figures still stand. The PMIC-die ladder is a weaker guard than it looks.

## Worth doing, ranked (value against size)
"Beyond stock" means stock doesn't use the feature either.

| # | What | Beyond stock? | Evidence | Size, repo | First check on a player |
|---|---|---|---|---|---|
| 1 | **Backlight current.** Y2Linux keeps LK's 24 mA per sink on all four sinks and dims only by duty, so 96 mA at 100 % and about 78 mA at Reborn's 80 % default. LK also sets ISINK0's double-current bit (0x350 bit 11). If that bit is still set, one LED string runs at 48 mA, twice the others. Stock Android sets 4/8/12/16 mA, 40 mA in all at full brightness, with double off. Fix: lower or stage the sink current, clear the double bit, or reuse LK's own 108-step current+duty table. That also gives a much darker minimum. | No (stock Android does it) | [stock-code] `mt_brightness_set_pmic` c0563aec–c0563c1c, LK 0x81e11414; [repo] `backlight.c` (fixed inherited current), capture `current=5000` | Y2Linux `backlight.c` + `policy.h`, 60–100 lines | Read PMIC 0x334/0x33C/0x344/0x34C, 0x350, 0x352 (DS-PMIC on-player check 1). If 0x350 bit 11 = 1, this is a fix |
| 2 | **6.5 V input cutoff in hardware.** CHR_CON1 VCDT_HV_VTH offers 6.0/6.5/7.0/7.5 V. Stock sets 7.0 V (0xB) and stops at 6.5 V in software from the VCDT reading. Y2Linux sets and checks 0xB. Code 0xA would give stock's 6.5 V limit in hardware, with no ADC code. Open question: false trips from plug-in ringing (comparator debounce). | Yes (stock does it in software) | [ds] CHR_CON1 0x002 p.63; [repo] `charger-policy.h:134,174` | Y2Linux, 2 lines + a test | Plug in 5 V chargers and cables and check that no HV fault latches; a bench supply at 6.6 V should trip |
| 3 | **OCA72559 amp tuning.** Stock picks the amp table by chip ID, and Y2Linux copied both tables. The AW87559 table runs speaker mode at 18 dB, with a 1.0 W speaker guard and low-battery protection. The OCA72559 table runs **receiver mode at 1.5 dB with all limiters and the battery safeguard off**. So OCA units are about 3 dB quieter and have no brown-out protection. The ODM may have meant this; ask before changing it. | Yes | [ds] OCA p.16–23, AW p.29–34; [stock-code] `aw87559_on`@c054acc4; [repo] `kernel/audio/aw87559.c` | Y2Linux, about 15 table lines; listening test on an OCA unit | `dmesg` chip ID; speaker level against an AW unit |
| 4 | **SD card-detect interrupt** on GPIO3/EINT3, active low. Stock uses it; Y2Linux polls every second (`broken-cd`). | No | [stock-code] DWS pull-up on a pin that defaults to pull-down, `msdc1_hw` CD flags, EINT3 registration; [repo] `innioasis-y2.dts:464` | Y2Linux DT + pinctrl allow-list, 10–20 lines | `devmem 0x10005500` bit 3 with the card in and out |
| 5 | **Turn the CS43131 CLKOUT off.** Stock and Y2Linux both leave it running at 11.29 MHz, and nothing shows the pin goes anywhere. Its 8th and 9th harmonics (90.32 and 101.61 MHz) land in the FM band [inf]. Cheap to try on the first-revision player that receives no FM. | Yes | [ds] DS1155F2 CLKOUT; [repo] `0030-cs43130-system-pm.patch:112,135` | Y2Linux, about 5 lines | FM signal level at 90.3/101.6 MHz with CLKOUT on and off |
| 6 | **CS43131 I2S clock-error status** (INT_STATUS_2: LRCK late, early or missing; DAC overflow). Nobody reads it. It would be the DAC's own record of I2S glitches, useful for pop and dropout reports. It is a separate register from the crystal-ready bits (#52). | Yes | [ds] DS1155F2 §7; [repo] not read | Y2Linux, about 30 lines (counter in the error report) | Read 0xF0001 after a playback with a known pop |
| 7 | **Panel health check.** Stock has no panel ESD check (NULL slots). Y2Linux restarts the DSI host only when frames stop. Reading DCS 0Ah after init (expect 0x9C) and the 05h DSI error count would catch a panel that is running but wrong. | Yes | [ds] ST7701S 0Ah/05h; [stock-code] LCM esd slots NULL | Y2Linux `panel.c`, about 40 lines | Read 0Ah/05h after boot and after resume |
| 8 | **Hardware low-battery interrupt (LBAT).** Stock never arms it, and Y2Linux lists "BAT_L instead of timer wakes" as a gap. Awake, it replaces polling for the low-battery threshold. In suspend it needs the ADC reference on, a cost to measure. | Yes | [ds] 0x746–0x752, BAT_L 0x160 bit 2; [repo] `roadmap-gap-audit.md:7680` | Y2Linux, 50–80 lines; after 1.0 (power is frozen) | Write test: arm it just above the current voltage, expect IRQ 0x172 bit 2 |
| 9 | **ST7701S at its own timing.** Stock drove ST7701S units at about 42 Hz (porches 80/80/100/100). Y2Linux drives both panels with the GC9503V mode at about 63 Hz. A per-panel mode could save panel and DSI power. | No | [stock-code] `lcm_get_params`@c04a25f8 (Hz figure [inf]); [repo] `panel.c:527` (one mode) | Y2Linux `panel.c`, small | Battery current at 63 Hz against 42 Hz on an ST7701S unit |
| 10 | **Pins nobody uses that the board designer set on purpose.** GPIO14 and GPIO19 are outputs held high. GPIO0 and GPIO2 are pulled-up inputs that nothing reads; they could be board-ID straps that tell first-revision boards apart. GPIO30 and GPIO117 are inputs with the pull disabled. | Yes | [stock-code] LK DWS tables; no kernel, LK, modem or userspace user | Identify first; then 0–20 lines | DS-SOC on-player checks 1 and 6 (pull-flip test). GPIO14/19 low only with care |
| 11 | **Board temperature on AUXADC ch7.** Stock has code that reads a 26 MHz crystal thermistor there (`mtktsxtal_get_temp`), but no thermal policy uses it. If a live voltage is there, it is a temperature closer to the cell than the PMIC die. | Partly | [ds] AUXIN_GPS ball B1; [stock-code] c056f04c, `thermal.conf` | Y2Linux `mt6323-adc.c`, about 30 lines | DS-PMIC write test, ch7 sequence |

After 1.0, or larger:
- **PTP-OD adaptive CPU voltage.** Stock enables it per chip from a fuse bit (devinfo[0x10] bit 0). Y2Linux runs a
  fixed 1.15 V. Medium-large Y2Linux port. [stock-code `ptp_probe`]
- **Display warmth and gamma.** Stock uses the DISP_BLS gamma table and the COLOR PQ engine; Y2Linux's route
  bypasses both. This would allow a night/warm setting. Y2Linux DRM (medium) plus a Reborn setting.
- **ST7701S sunlight-readable and colour enhancement.** These are registers in a bank stock never selects; ST7701S
  units only. About 40 lines plus a setting.
- **Watchdog pretimeout.** Stock takes the watchdog interrupt as an FIQ; Y2Linux's node has none. With it, a hang
  would leave a ramoops record. Small, debug value.
- **Plug detection while idle.** The CS43131 standby detector costs about 0.6 mW, so a plug-in is seen while the codec
  is down. Medium.
- **CS43131 programmable filter** (added 2026-12-03). One first-order and three second-order stages run inside the
  DAC, after the 16-bit link. Neither stock nor Y2Linux programs them. They could hold a fixed player correction or
  part of the equalizer. Whether they have the headroom and precision for that needs an analog measurement. Y2Linux
  0030 plus Reborn (DS-PERIPH §4).
- **eMMC wear in Settings or the health report.** `life_time` and `pre_eol_info` are already collected
  (`facts.rs:281`). About 30 lines in Reborn.
- **Small ones:**
  - read-only PMIC rail and over-current status (0x138–0x13E) in diagnostics;
  - FM forced mono (stock has it) and the 76–108 MHz band;
  - the MT6627 temperature over WMT (stock reads it);
  - RTC drift trim (RTC_CALI 0x803A);
  - ISINK breathing for a fade;
  - a CS43131 2 Vrms level (+1dB_EN) for headphones of 600 Ω or more, and its de-emphasis for CD rips made with
    pre-emphasis (44.1 kHz only; the kernel already offers the control, and FFmpeg can do it in software). Both added
    2026-12-03.

## Not worth it, or not possible
- **Battery-care charge limit.** The PMIC offers 4.00 and 4.10 V charge targets (CHR_CON3), but "stop charging at 80
  or 90 %" is NOT-PLANNED (Y2Reborn #64). A voltage target doesn't depend on the accuracy of the percentage, which
  was the reason given, but it is the same feature to a user. Only worth raising if the maintainer reopens #64.
- **Hardware battery-temperature protection:** no NTC (see above).
- **Panel CABC and 51h–53h dimming:** the backlight is the PMIC's current sinks, which have no PWM input from the
  panel.
- **TE, idle and partial modes:** of no use in DSI video mode for this UI.
- **FM transmit:** the MT6627 is receive-only.
- **5 GHz Wi-Fi:** absent.
- **eMMC HS400:** no data-strobe pin.
- **GCPU:** not on this SoC. **PWM, SPI0, UART1–3, MSDC2:** no pins muxed.
- **I2C2:** muxed with pull-ups, but stock registers no device on it. Whether one is fitted is unknown (re-graded
  2026-12-14; DS-SOC).
- **The MT6323 speaker amp and DAC path:** unused; the CS43131 feeds the jack and the AW87559 speaker amp, so the
  MT6323 outputs are likely not wired [inf]. (Corrected
  2026-12-13: the codec's ADC uplink is wired, to the built-in mic; see AS A2.)
- **A spare current sink for an LED:** none.
- **No charger die-temperature foldback in silicon:** only a 125 °C interrupt and a 150 °C power-down.
- **CS43131 VP:** the DT models VP on VGP2 at 1.8 V, but the datasheet needs VP ≥ 3.0 V (≥ 3.3 V for HV_EN). VP is
  probably the battery [inf]. That's a DT-model correction, and it only matters below about 3.3 V.
  - The datasheet also supports HV_EN=1 only for loads of 600 Ω or more, while Medium and High turn it on for any
    load, as mainline's table does above 50 Ω. Medium's 1.41 Vrms is characterised with HV_EN=0 too (Table 3-5).
    A question for a measurement, not a known fault (DS-PERIPH §4, added 2026-12-03).
- **CS43131 channel copy as a mono setting:** COPY_CHAN copies left over right, so it drops the right channel. Mono
  for one-ear listening needs a software sum.

## On-player checks, in order (read-only first)
Y2Linux kernels have no `devmem`, so the GPIO and MMIO reads below need a test module. `tools/hw-probe.sh` covers
the PMIC and I2C reads from userspace.

1. PMIC backlight registers (DS-PMIC check 1). This decides whether #1 is a fix.
2. SD detect: GPIO3 level with the card in and out (DS-SOC check 2).
3. Amp chip ID, AW or OCA (DS-PERIPH).
4. FM level with CLKOUT on and off, on the first-revision player.
5. The GPIO register dump and the pull-flip test for GPIO0/2/30/117 and I2C2 (DS-SOC checks 1, 6).
6. BATON cold against warm, to confirm the fixed resistor (DS-PMIC check 6).
