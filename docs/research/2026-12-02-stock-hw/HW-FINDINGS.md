# Y2 hardware that Y2Linux and Y2Reborn don't use yet: findings from the stock firmware (2026-12-02)

This started from Y2Reborn PR #241, the Wheel Test screen copied from Classy. The question: what else does the
Y2 hardware do that Y2Linux and Y2Reborn don't use?

Everything here comes from primary sources: the five public stock releases, Classy, and datasheets. Y2Linux was
used only as the baseline of what is already known (`upstream/main` a001484a, 2026-12-01). **Nothing ran on a
player.** Every "on-player" item is a proposal.

**Correction 2026-12-13:** the Y2 has a working built-in microphone. These notes first listed it as a dead end.
Classy PR #233 records it on stock Android, and it was tested on a Y2 [comm]. See #16 below and AS-AUDIO-SOC.md A2.

Against [FEATURE-BASELINE.md](https://github.com/SchulzCode/Y2Linux/blob/main/docs/FEATURE-BASELINE.md):
- The kernel, device tree, drivers, charging and sleep are frozen until 1.0, and take only fixes for a proven
  fault. So most items below are for after 1.0, or count as a fix only once a player shows the fault.
- Waking with the wheel or the centre button is in
  [NOT-PLANNED.md](https://github.com/SchulzCode/Y2Linux/blob/main/docs/NOT-PLANNED.md) (Y2Linux #71).
- Headphone measurement is on the After 1.0 list.

Detail files in this folder:
- [W-WHEEL.md](W-WHEEL.md): wheel controller.
- [R-RADIO.md](R-RADIO.md): GPS, RDS, BLE.
- [AS-AUDIO-SOC.md](AS-AUDIO-SOC.md) and [S1-jpeg-mdp.md](S1-jpeg-mdp.md): audio, SoC blocks, PMIC.

Scripts are in [tools/](tools/); they rebuild symbols from the public kernels and disassemble ARM and 8051 code.

Sources:
- `y1-community/y1-stock-rom` releases 3.1.7, 3.2.0-fm, 3.2.1, 3.2.4-fm, 3.2.8-fm (boot.img; 3.2.8 system.img);
- `y1-community/updater-ce-neo/firmware/rom_y2`;
- `ClassyPlayer/Classy` (tools/y2_wheel, AGENTS.md, PRs #197–#210; PR #233 for the microphone correction);
- datasheets: CS43131 DS1155F2, MT6323 brief.

Confidence:
- **[code]**: read from stock machine code or config.
- **[ds]**: datasheet.
- **[inf]**: inferred.
- **[comm]**: community, measured by others.

## Worth building, ranked (value against size)

| # | What | Evidence | Repo, rough size | First check on a player |
|---|---|---|---|---|
| 1 | **Front buttons as interrupts.** Stock uses EINT = GPIO for OK 54 (16 ms debounce) and 6/7/9/10 (32 ms), falling edge, pull-ups. This removes the 20 ms polling (`gpio-keys-polled`, `innioasis-y2.dts:187-189`). It also gives the hardware evidence the audit asks for (`roadmap-gap-audit.md:9952`). **Wake stays on Power only**: waking by other buttons is NOT-PLANNED (Y2Linux #71, "so the player can't wake in a pocket or bag"). | [code] W-WHEEL W6 | Y2Linux DT/pinctrl + gpio-keys, small | Press a button with the screen off |
| 2 | **Hardware wheel sensitivity.** Firmware 20260810: reg9 = 1/2/3 sets the touch threshold to 3000/5000/7000; reg10 reads it back. Unused by every stock kernel. | [code] W4/W5 | Y2Linux driver attribute + Reborn setting, small | reg9 = 2 → reg10 = 2, a light touch is ignored |
| 3 | **Wheel firmware detection** without the 0x60 port: reg10 = 0xFF means 20251218, 0–3 means 20260810. Needed by #2 and by any test-mode feature. | [code] W3 | Y2Linux driver, tiny | `i2ctransfer -y 0 w1@0x51 0 r11` |
| 4 | ~~Battery % across restarts~~ **Already in Y2Linux**: the platform keeps the shown % in the stock RTC spare (`battery/display.rs`, commit 0f67aadf, ledger F29/F54). | [code] AS S5 | none | none |
| 5 | **Charger-voltage monitoring.** AUXADC channel 4 (VCDT, ×9.46); stock stops charging above 6.5 V. Y2Linux already keeps the PMIC's 7 V hardware input cutoff (`CHR_CON0` bit 0, checked every cycle), so the safety gain is the 6.5–7 V band plus a second check if that bit is lost (the one 0x80 fault). In that band the linear charger makes about 2.7x the heat upstream's 5 V model assumes (1.9 W instead of 0.7 W at 650 mA), and no battery temperature is measured (theory, AS S5). The main gain is speed: without a VBUS reading Y2Linux caps chargers that are neither SDP/CDP nor DCP at 450 mA, where stock asks 1100 mA (`source-policy.h:98-104`). | [code] AS S5 | Y2Linux IIO + charger, 60–120 lines | Raw channel 4 against a USB meter |
| 6 | **Per-chip ID from eFuse** 0x10206140/0x144 (stock `/proc/rid` = SHA1 of it), for a per-device USB MAC and serial. | [code] AS S3 | Y2Linux, about 50 lines | `devmem` on two units differs |
| 7 | **Wheel interrupt edge.** Stock: EINT55 rising, no debounce. Y2Linux: falling (`innioasis-y2.dts:416`). May remove Reborn's 8 ms de-duplication. | [code] W6 | Y2Linux DT, one line | Events per detent, rising vs falling |
| 8 | **FM short-antenna bit.** Stock sets reg 0x61 bit 4 when no headphones are plugged; Y2Linux never does. A cheap try on the first-revision player that receives nothing. | [code] R4 | Y2Linux FM, tiny | RSSI with and without the bit |
| 9 | **RDS station names.** The stock kernel has the full path: op 0x0d events, enabled by reg 0x80 = 6 and reg 0x63 bit 4. The Y2's own UI never shows it. | [code] R2 | Y2Linux 100–150 + decoder about 250 + Reborn UI, medium | Later-revision player, strong station |
| 10 | **Finer wheel without flashing.** The test-mode pad mask gives about 30 positions a turn plus touch/lift, against the firmware's 9 steps. The driver computes steps itself and suppresses the stale keys. | [code] W8 | Y2Linux driver + Reborn, medium | Battery cost of test mode (unknown) |
| 11 | **Wake on wheel touch.** The firmware's sleep mode polls a hardware touch flag and pulses data-ready on a touch. NOT-PLANNED as a product feature (Y2Linux #71 covers the wheel); listed only as a fact about the chip. | [code, inf] W4 | Y2Linux, small once proven | reg5 = 1, touch, watch GPIO55 |
| 12 | Headphone-aware gain (after 1.0: headphone measurement is on the baseline's After 1.0 list): `y2_hp/hpload_measure` already exists. The +102 Ω offset is most likely board resistance, not driver trim. | [repo, ds] AS A1 | Reborn 150–250 lines after a bench calibration | Resistors 16/33/300 Ω |
| 13 | TRNG at 0x1020F000 (mainline mt7623 layout likely); its clock is INFRA PDN0 bit 13, which Y2Linux gates off. | [code, inf] AS S2 | Y2Linux about 30 lines, small gain | Enable the clock first, then `rngtest` |
| 14 | BLE: stock `LESupport=1`, HOGP host in mtkbt. | [code] R3 | Buildroot HOG plugin + platform + Reborn keys, small–medium | `btmgmt info`, LE scan |
| 15 | RTC PDN1 boot flags (recovery, power-off charging, power-on alarm). | [code] AS S5 | Y2Linux about 40 lines each; LK must honour them | Check against LK |
| 16 | **Built-in microphone** (added 2026-12-13). Stock opens it only when an app records (Classy #233: `AudioRecord` MIC, 16 kHz mono; quiet room 5–30 of 32768, speech above 1000). The likely path is the MT6323 ADC uplink into the AFE VUL memif. A GPL MT6323 register sequence exists (MT8127 kernel, AS A2). | [comm] Classy #233; [inf] the path | Y2Linux: MT6323 uplink codec + AFE capture + PMIC access list, medium | Capture with each MT6323 input selected; compare quiet and speech levels |

## Second pass: the datasheets
[DS-DATASHEET-SWEEP.md](DS-DATASHEET-SWEEP.md) checks chip features that even stock doesn't use. It covers:
- the backlight current;
- a 6.5 V hardware input cutoff;
- the OCA72559 amp tuning;
- the SD card-detect interrupt;
- CLKOUT and FM;
- the board pin map, DRAM, and the missing battery NTC.

It also corrects #5 below: the charger's pass transistor is outside the PMIC.

## Corrections to what the repos assume today
- The wheel chip is an **SPT511x** (8051), not an APT32F. "APT32F" is the stock driver name. [code + comm]
- **reg6 is not a firmware version.** Both firmwares write 0x01 and rewrite it on every scan. Stock's reg6 = 0x55
  "charger present" write is ignored by the chip. [code]
- The Y2 wheel firmware **never sends PAGEUP/PAGEDOWN (codes 2/4), button events (classes 1/2) or r3**. The
  kernel's button-bitmask path is Y1 code. [code]
- Stock's 3.2.0 "Click Wheel Sensitivity" is **host-side key thinning**: level 1 every tick; level 2 weight 3 in
  120 ms; level 3 weight 2 in 180 ms. [code]
- **Every stock boot reflashes the wheel chip** to the kernel's firmware (0x60 port, tag at EEPROM 0x1100, config
  at 0x1080), downgrades included.
  - 3.1.7 writes `20251218_b9cdb6ae`.
  - 3.2.0 through 3.2.8 write `20260810_74c50539`.
  - **Classy's patch only fits 20251218.** The register file moved from 0x75 to 0x79, and its helper addresses
    overlap the new code. [code]

## For Y2Reborn PR #241
1. Call the chip SPT511x in the docs and comments.
2. Note that test mode makes the kernel emit stale step keys on each mask change. The screen already ignores them.
3. The late wake is already handled by the `valid` check. A 1 s hold after screen-on, as in Classy #210, is
   optional insurance.
4. The production section could name reg-10 detection, the reg-9 threshold and wake-on-touch as driver-owned
   attributes.

## Dead ends (no need to revisit)
- **GPS:**
  - The stock HAL is an empty stub, there is no `mnld`, the LNA is "not defined" in the kernel and off in
    `WMT_SOC.cfg`, and the gpsdrv driver isn't built. Probably no antenna [inf].
  - Powering it in Y2Linux is about 100 lines, but no fix is possible without MediaTek's closed engine.
- **Hardware JPEG decode:** there is none; stock "HW" JPEG is software plus MDP colour conversion. Reborn already
  cut cover decoding from 492 ms to 75 ms.
- **Coulomb counter:** none; the sense resistor is only in the charger path.
- **DSD:** the pins are shared with the second serial port and never configured, and the MT6582 has no DSD output.
- **Line-in and headset mic:** none. ACCDET is registered but never armed (3-pole jack). (Corrected 2026-12-13: this
  line said "Microphone or line-in: none". The built-in microphone is real, see #16.)
- **Others:** BT 3.0 HS (`/dev/ampc0`, `30HSSupported=0`); Wi-Fi Direct is software only; 2G modem (no SIM/RF);
  camera, sensor and flashlight drivers are leftovers of the ODM's phone build.

## Parked area (not researched)
Boot and debug, except the button interrupts in #1. Leads for later:
- SD-card boot through the BootROM (`SDMMC_BOOT` header, arklese1zure/y2-sdboot);
- 1.8 V UART pads (115200 baud in the BootROM, 921600 later);
- eMMC `PERM_WRITE_PROTECT` on worn chips.
