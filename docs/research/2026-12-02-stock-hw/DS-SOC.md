# MT6582 SoC and board wiring map

Scope: the MT6582 blocks and the board pin map. Offline only; nothing ran on a player.

**Re-graded 2026-12-14:** GPIO 26–28, filed here as "template", carry the built-in microphone. A pin that LK
muxes is evidence about the board, so GPIO45 and I2C2 below are open again. See HW-FINDINGS.md, "Absence claims,
re-graded".

Sources:
- the MT6582 Technical Brief (archive.org `MT6582.pdf`, text via PDFKit in `work/ds/mt6582-pdfkit.txt`; the OCR
  `_djvu.txt` mangles every table);
- the MT6592 datasheet OCR (sister SoC);
- MediaTek's DCT pin-mode file `MT6582.fig` (DrvGen 03.13.6, `dl/ds-mt6582fig/`), because the Tech Brief has no
  per-GPIO mode table (its Table 2-4 gives only primary pin names, pp. 22-29);
- the stock LK images of 3.1.7, 3.2.0, 3.2.1, 3.2.4, 3.2.8 and neo `rom_y2`;
- the 3.2.8 preloader (`preloader_eastaeon82_wet_kk.bin`, pulled with `remotezip.py` into `dl/ds-preloader/`);
- the stock 3.2.8-fm kernel;
- Y2Linux `upstream/main` b4ce22aa (git grep only).

Tags: [ds] datasheet, Tech Brief or DCT file; [stock-code] disassembly or stock config; [repo] Y2Linux/Y2Reborn git;
[inf] inferred.

New tools in `tools/`:
- `lkdis.py` and `lk.sh`: LK is position-independent Thumb-2 at 0x81E00000, so it reaches data with `ldr`+`add rX, pc`
  and through a GOT. The old literal-pool search finds nothing in LK.
- `lkgpio.py`: extracts the DWS GPIO tables from any LK image.
- `lkgpiocalls.py`: constant-argument GPIO calls in LK.
- `pinmap.py`: builds the pin map.

## 1. The board wiring map (DWS GPIO defaults)

**Where it lives** [stock-code]:
- LK's `mt_gpio_set_default_chip` (0x81E11E10) runs on every boot from platform early init (0x81E002FC → 0x81E11F6C).
  So this is the pin state Linux inherits.
- It copies u16 arrays to GPIO base 0x10005000, through GOT 0x81E3AEF8:
  - DIR +0x000 (11 words, @0x81E35A5C);
  - PULLEN +0x100 (@0x81E35A00);
  - PULLSEL +0x200 (@0x81E359D0);
  - DOUT +0x400 (@0x81E359E8);
  - MODE +0x600 (34 words of five 3-bit fields, @0x81E35A18).
  The loop writes 36 MODE words, so it runs two words into the DIR array; pins 170-179 do not exist, so that is harmless.
- Then it sets the pull of the special keypad/USB pads 74, 75, 92, 93, 167 and 168 one by one.
- It writes no DINV, IES or SMT.
- **The tables are byte-identical in all six LK images** (3.1.7 through 3.2.8 and neo). The DWS therefore cannot tell
  board revisions apart.
- LK itself changes only GPIO108/109 (UART0, mode 1) at UART init. Its LCM drivers drive reset through the DSI/MMSYS
  `LCM_RST_B` register, not a GPIO, and read the panel ID over DSI (GC9503V reg 0x04, ST7701S reg 0xA1).

**Validation against known pins** (LK mode → DCT name). Every known pin matches:

| Pins | LK state | Expected |
|---|---|---|
| 84/85, 86/87 | mode 1 SDA0/SCL0, SDA1/SCL1, pull-up | I2C0 wheel, I2C1 DAC/amp ✓ |
| 55 | GPIO input, pull-up | wheel EINT55 ✓ (EINT works in mode 0; there is no separate EINT mode, which matches the comment at `pinctrl.c:94`) |
| 56 | output low | wheel reset (held until the kernel releases it) ✓ |
| 43/44 | mode 4 I2SOUT_BCK/LRCK | ✓ |
| 46 | mode 3 I2SOUT_DATA_OUT | ✓ |
| 8 | output low | amp enable, off by default ✓ |
| 6/7/9/10/54 | GPIO input, pull-up | buttons ✓ |
| 124-129 | mode 1 MSDC1_CMD/CLK/DAT0-3 | ✓ |
| 112 | mode 1 LCM_RST, output high | ✓ |
| 15/18/20 | GPIO outputs (15 and 20 high, 18 low) | CS43131 rails ✓ |
| 16 | GPIO input, pull-up | HP detect EINT16 ✓ |
| 25 | GPIO input, pull-down | PMIC IRQ, active high ✓ |
| 108/109 | mode 1 URXD0/UTXD0 | console ✓ |
| 157-162 | mode 1 TDP0/TDN0/TDP1/TDN1/TCP/TCN; 163-166 (DSI lanes 2/3) are GPIO pull-down | 2-lane DSI ✓ |
| 17 | mode 4 IDDIG | OTG ID, as in stock `mt_usb_otg_init` ✓ |
| 93 | GPIO | stock `mt_usb_init_drvvbus` ✓ |

**Full table**: `work/ds/pinmap.tsv`, one row per pin 0-168. Columns: LK mode and function, dir, pull, dout, reset
pull, the other modes, stock user, Y2Linux user, class.

**Classification rule** [inf]: the reset default of almost every pad is pull-down (DCT `PD`).
- DWS "unused" is GPIO input with pull-down (28 pins besides the active-high PMIC IRQ 25, e.g. 1, 5, 40-42,
  47-49, 80-83, 105-107).
- An input with a **pull-up**, an **output**, or a pin with its **pull disabled** is a deliberate choice by the board
  designer.

## 2. MT6582 table

| Feature | Datasheet ref | Wired? (evidence) | Stock uses? | Y2Linux uses? | What it could give | Confidence |
|---|---|---|---|---|---|---|
| **microSD card detect, GPIO3 / EINT3** | DCT GPIO3 (mode 3 SPI_MI, 6 KCOL5) | **LIKELY**. DWS sets GPIO3 to input with **pull-up** (the reset default is PD). Stock `msdc1_hw` flags 0x3E3 include `MSDC_CD_PIN_EN` and `cd_level=0` (card in = low). `msdc_enable_cd_irq` 0xC04E90DC registers EINT3 level-low with debounce 0 and flips polarity in `msdc1_eint_handler` | yes, insert/remove IRQ | no: `broken-cd` polling (`innioasis-y2.dts:464`); no doc mentions GPIO3 | IRQ hot-plug instead of the 1 s poll: no MSDC wake-ups while idle, instant insert/remove; `cd-gpios = <&pio 3 GPIO_ACTIVE_LOW>` plus the pin in pinctrl | [stock-code] |
| Unused SD flags | — | stock `msdc1_hw` also has `MSDC_WP_PIN_EN`, but no WP GPIO in the DWS (microSD has no WP switch) | template | n/a | nothing | [stock-code, inf] |
| **GPIO14: output HIGH, no software user** | DCT: 2 DAC_DAT_OUT, 3 ANT_SEL3, 4 MD_EINT2 | **LIKELY**: a deliberate high output from the DWS. No call in the stock kernel (mt_set_gpio_*, *_base, gpiolib, WMT, modem GPIO table = `GPIO_MD_TEST` only) or LK. The only userspace `/dev/mtgpio` users are generic META tools | only the LK default | not touched (stays high from LK, also in suspend) | something kept on (an enable or a strap). If it gates a load, Y2Linux could switch it in suspend. Must be identified first | [stock-code] + [inf] |
| **GPIO19: output HIGH, no user** | DCT: 1 UCTS1, 2 BSI_B_EN, 3 I2SOUT_BCK, 4 CLKM1 | **LIKELY**, same evidence as GPIO14 | LK default only | not touched | same as GPIO14 | [stock-code] + [inf] |
| GPIO4, 11, 12, 13, 39: outputs LOW, no user | DCT: GPIO4 SPI_MO/CLKM2; 11 PWM2/KROW3; 12 PWM0/KCOL3; 13 GPS_FRAME_SYNC; 39 URXD2/KROW4 | **UNKNOWN**: deliberate outputs (default is input PD), but driven low (an inactive enable, or simply parked) | LK default only | not touched | maybe a disabled optional part. GPIO13 is probably the GPS sync of the dead GPS (WMT `gps_sync_ctrl` is a stub) | [stock-code] + [inf] |
| **GPIO0, GPIO2: inputs with pull-up, no user** | DCT: GPIO0 PWM1/DPI_D4; GPIO2 CLKM0/KCOL4/MD_EINT2 | **LIKELY** something hangs there: a pull-up is deliberate, like the button and detect lines. Nothing reads them (no EINT registration except the debug sysfs `cur_eint_reg_isr_store`) | no | no | a switch or detect line to ground, or **board-ID straps** (an ID scheme with external resistors would explain "pull-up, read by nobody") | [stock-code] + [inf] |
| GPIO30, GPIO117: inputs, pull disabled | DCT: GPIO30 SIM1/2_SRST, PWM3; GPIO117 MSDC2_DAT1/PWM0/URXD0 | **UNKNOWN**: pull disabled means "externally driven" or "external resistor" in the DWS convention | no | no | the same strap or ID role as GPIO0/2 | [stock-code] + [inf] |
| GPIO45 I2SIN1_DATA_IN | DCT GPIO45 mode 3 | **UNKNOWN**: muxed as I2S data-in, no pull. The CS43131 has no SDOUT (DS1155F2 pin list: SDIN1/SDIN2 only), and FM reaches the AFE inside CONSYS (`fm.c:6`) | no | no (`i2s-lk` claims 43/44/46 only) | unknown: LK muxes it, the same kind of evidence that was wrongly dismissed for GPIO 26–28 (re-graded 2026-12-14); if it is wired, an I2S input | [ds, repo, inf] |
| I2C2 (GPIO88/89 SDA2/SCL2) | DCT, Tech Brief "3 I2C" p.6 | **UNKNOWN**: mode 1 with internal pull-ups, but no stock `i2c_register_board_info` on bus 2 (bus 0: 0x51/0x60 wheel; bus 1: 0x30 DAC, 0x58 amp, 0x36/0x50 camera leftovers) | no | no (`y2-i2c2-unused` gate) | unknown: a bus LK muxes with pull-ups is board evidence (re-graded 2026-12-14). Settled by a scan with the clock on, or the pull-up test | [stock-code] |
| Keypad matrix | DCT KROW0-7/KCOL0-8; Tech Brief block diagram "8x8 keypad" p.11 | **WIRED**: KROW0 (74), KCOL0 (75), KCOL1 (167) plus KROW1 (92) and KCOL2 (168) are muxed. Stock `kpd_keymap` has only index 0 = KEY_VOLUMEDOWN and index 1 = KEY_VOLUMEUP | 2 keys | the same 2 keys (KP_MEM1 bit 0/1, `keypad.c`) | nothing more unless KP_MEM shows another populated position (KROW1/KCOL2 are probably template) | [stock-code, repo] |
| DISP_PWM (GPIO90) and DISP_BLS PWM | DCT GPIO90 mode 1 | **UNKNOWN**: muxed as output. The stock cust LED table has only `lcd-backlight` with mode 3 (PMIC ISINK); red/green/blue/keyboard/button/jogball are all NONE (kernel `cust_led_list` 0xC0A00F38 and the LK table). PWM only reaches `mt_led_set_pwm`/`mt_backlight_set_pwm`, which this table never selects | no (backlight is ISINK) | no (BLS retired, `mm-clocks.c:205`) | nothing; **stock drives no indicator LED**. Whether one is fitted (for example on the charger's CHRIND) was not checked | [stock-code] |
| DSI_TE (GPIO113) | DCT mode 1 | UNKNOWN: muxed, input pull-down. Video-mode panels need no TE | no | no | only for a command-mode panel driver | [stock-code] |
| JTAG (GPIO76-79) | DCT mode 1 JTMS/JTCK/JTDI/JTDO | UNKNOWN: left in JTAG mode, JTCK/JTDI pull-up (MTK template) | no | no | hardware debug, if test pads exist | [stock-code] + [inf] |
| SoC AUXADC AUX_IN0/AUX_IN1 | Tech Brief §2.5.3.5, Table 2-13 p.42: ch0/1 external, ch2-11 NA, ch12-15 touch XM/XP/YP/YM; 12-bit, 0.05-1.45 V (Table 2-14) | **UNKNOWN**. Stock kernel: `IMM_GetOneChannelValue` is called only from `get_md_adc_val` (modem request), with sysfs debug and the calibration ioctl besides. The channel-name table that `IMM_get_adc_channel_num` searches is empty (no `ADC_RFTMP`/`ADC_FDD_*` strings, so the DWS defines no ADC channel). LK has no SoC AUXADC code at all (no 0x11001000 access; its `[AUXADC]` code is PMIC channel 7). The LCM ID is read over DSI | no | ch11 only, through the thermal controller (`thermal.c` reads DAT11 0x11001040) | a board-revision ID, **if** AUX_IN0/1 carry a divider. No stock evidence of one | [ds, stock-code] |
| DRAM | Tech Brief p.6: LPDDR2/3 up to 2 GB, 32-bit, 533 MHz | **WIRED**. The preloader EMI table (11 MCP entries, selected by eMMC CID) lists the Y2 eMMCs **FN62MB and FNX2MB as type 0x0203 = MCP(eMMC+LPDDR3)**: one rank of 0x40000000 (1 GiB), EMI_CONA 0x312E, LPDDR3 MR5 = 0x01 (Samsung) | yes | DT `memory@80000000` 0x3E000000 | answers "part unknown": the DRAM is the **LPDDR3 die in a Samsung eMCP**. FNX2MB ≈ KMFNX0012M-B214, FN62MB ≈ KMFN60012M-B214 (8 GB eMMC + 8 Gb LPDDR3) [inf from the Samsung PNM naming]. The other ODM entries (F722MB, Q7XSAB, Q72SMB, Hynix JHAG4d/JH8G1e, Kingston V10008, KUS00M, 05FSMA) are alternatives this preloader would also accept | [stock-code] + [inf] |
| **PTP-OD (adaptive CPU voltage)** | Tech Brief p.6: DVFS "adaptive operating voltage 1.05-1.26 V"; DEVAPC module 46 "PTP" = 0x1100B000, the same block as the thermal monitor | **WIRED** (on die). Stock `ptp_probe` 0xC0046298 reads devinfo 0x10-0x13 and 0xF. **If devinfo[0x10] bit0 (PTPINITEN)** is set, it requests hwirq 0x75 (GIC SPI 85) `mt_ptp_isr` and runs `PTP_INIT_01/02` and `PTP_MON_MODE`, then `PTP_set_ptp_volt` lowers VPROC per OPP | yes, when the fuse enables it | no. Y2Linux uses only the bin (`PTP_get_ptp_level`, `hardware-final-dvfs.md:40`) and runs a fixed 1.15 V up to 1040 MHz | per-chip lower VPROC at the same frequency, so less CPU power. The stock envelope proves it safe on fused chips | [stock-code, repo] |
| DISP_BLS gamma LUT and DISP_COLOR PQ | Tech Brief p.8: "embedded LCD gamma correction", "colour enhancement", "adaptive contrast", "dynamic backlight scaling" | **WIRED** (display pipe). Stock `disp_path_reset`→`disp_bls_init`→`disp_bls_update_gamma_lut`/`disp_bls_config_full`; `disp_color_set_pq_param` through ioctls | yes (PQ ioctls; gamma at path reset) | no. The route OVL→RDMA→COLOR→DSI bypasses BLS, and LK's BLS enables are retired (`mm-clocks.c:205-222`). COLOR is mainline `mtk_disp_color` in bypass (patch 0013); no gamma/CTM | night-light/warmth, gamma or saturation as a Reborn display setting (DRM `GAMMA_LUT` via BLS needs a route change; COLOR PQ needs a driver) | [ds, stock-code, repo] |
| OVL layers | Tech Brief p.8: 4 layers, per-pixel alpha | WIRED | yes | yes: `layer_nr = 4` (patch 0014) | already available as planes; whether Reborn composes with them is a Reborn question | [repo] |
| Watchdog interrupt (pretimeout) | Tech Brief p.6 "watchdog" | LIKELY: stock runs the WDT in dual mode with the IRQ as **FIQ hwirq 0x96** (`spm_wdt_register_fiq`, GIC SPI 118) for AEE dumps | yes (AEE) | WDT yes (`MEDIATEK_WATCHDOG=y`, patch 0037 carries `set_pretimeout`), but the `rgu` node has no `interrupts`, so pretimeout is unusable | a pretimeout panic → ramoops record of hard hangs | [stock-code, repo] |
| HACC/SEJ AES engine | DEVAPC module 10 `INFRA_AO_SEJ` = 0x1000A000 | WIRED (on die). Stock kernel `hacc_do_aes`/`masp_hal_sp_hacc_enc/dec` (SECRO decrypt); LK about 38 accesses to 0x1000A000 | yes (secure storage) | no | a device-bound AES key, but slow PIO; little use | [stock-code] + [inf] |
| GCPU crypto | — | **ABSENT**: no GCPU in the stock DEVAPC module list (90 entries, 0xC0760AE4) | — | — | — | [stock-code] |
| PWM block (0x11006000) | DCT: PWM0-4 on several pins | **ABSENT** at the pins: no pin is in a PWM mode | no | gated (`y2-pwm*-unused`) | nothing | [stock-code, repo] |
| SPI0 | Tech Brief p.6 | **ABSENT**: SPI pins 80-83 are GPIO pull-down; the only board info is MTK's `spi-ut` test | no | gated | nothing | [stock-code] |
| UART1/2/3 | Tech Brief p.6 "4 UARTs" | ABSENT. UART1 RX 110 is GPIO; 111 is mode 3 **MD_UTXD** (modem log TX, template). UART2/3 pins 39-42 are GPIO; stock prints `GPIO_UART_URXD2/3_PIN is not properly set` | no | gated | nothing (the console is UART0) | [stock-code] |
| MSDC2 | Tech Brief p.6 "3 card controllers" | ABSENT: only GPIO116 is MSDC2_DAT0; CMD/CLK/DAT1-3 are GPIO; 114/119 belong to camera leftovers | no | gated | nothing | [stock-code] |
| Camera ISP/CSI, VENC, JPEG enc | Tech Brief p.8 | ABSENT: CSI 147-152 and CMDAT pins are muxed, but no sensor (the camera drivers are leftovers) | leftovers | no | nothing | [stock-code] |
| PCM/DAI/MRG (BT voice) | Tech Brief p.8 "DAI, I2S, PCM" | the external PCM pins are unmuxed; BT SCO would run inside CONSYS | BT HFP only | no | Bluetooth voice (HFP) would need the built-in mic (it exists: correction 2026-12-13, AS A2) and SCO inside CONSYS | [ds, inf] |
| AFE formats and rates | Tech Brief p.8: 8-48 kHz, 8/16-bit; MT6592 datasheet: external I2S up to 24-bit | WIRED | 16-bit | 24-bit work exists (hires worktree) | known area | [ds] |
| Video decoder, Mali, idle states, thermal, CMDQ | Tech Brief p.8 | WIRED | yes | vdec (`vdec*.c`); Mali = **lima** (`CONFIG_DRM_LIMA=y` in production.config); dpidle/slidle/SODI tracked in `hardware-final-idle-evidence.md`. Stock has `spm_go_to_sodi`/`dpidle`/`slidle` and **no MCDI**. Two-sensor thermal plus PMIC temperature; CMDQ off (`MTK_CMDQ=n`), and stock uses it only for MDP/PQ | already covered, nothing new | [repo, stock-code] |
| OTG (GPIO17 IDDIG, GPIO93 DRV_VBUS) | DCT | WIRED (DWS mode 4 IDDIG with pull-up; stock OTG code) | yes | not upstream (the usb-audio worktree has it) | known | [stock-code] |
| Phone template pins | DCT | ABSENT in practice: SIM 29-34, BPI/BSI 50-73, camera 114/119/122/123/141-156 are all muxed by the MTK template. (PMIC audio 26-28 were also in this list until 2026-12-14: they carry the built-in microphone, AS-AUDIO-SOC A2) | leftovers | no | nothing | [stock-code] + [inf] |

## 3. Top candidates (unused by both, wired or likely)

1. **SD card-detect interrupt on GPIO3/EINT3, active low** (LIKELY):
   - Evidence: DWS pull-up on a PD-default pin; stock `MSDC_CD_PIN_EN` with `cd_level=0`; EINT3 registration.
   - Change: Y2Linux DT `cd-gpios`, drop `broken-cd`, add GPIO3 to the pinctrl group allow-lists (`pinctrl.c`
     `mux_gpio_request` / `pin_config_set` reject unknown pins). About 10-20 lines in Y2Linux kernel/DT.
   - Gain: no 1 s card polling while idle, instant insert/remove.
2. **The pin map itself** (`pinmap.tsv`): Y2Linux has no DWS or default-pin knowledge (no hit for "DWS",
   `gpio_init` or GPIO0/2/3/4/11-14/19/30/39 in docs or kernel). It is the reference for any pinctrl or power audit.
   Docs only, small.
3. **Identify GPIO14 and GPIO19** (outputs kept high, no software user) and **GPIO0/GPIO2** (pulled-up inputs that
   nobody reads; possible board-ID straps that could tell first-revision boards apart).
   - Needs the on-player checks below first.
   - If 14/19 gate a load, switching it off in suspend is a small Y2Linux kernel change.
   - If 0/2 are straps, a Y2Linux sysfs board ID is about 20 lines.
4. **PTP-OD adaptive voltage**: on-die; stock enables it when devinfo[0x10] bit0 is set.
   - Gain: lower VPROC per chip.
   - Size: a Y2Linux kernel port of medium-large size (`mt_ptp.c` state machine plus the existing SPM/PWRAP DVFS
     path). After 1.0 (FEATURE-BASELINE freeze on power).
5. **Display gamma/warmth through DISP_BLS or COLOR PQ** (WIRED, stock-used, bypassed by Y2Linux).
   - Size: Y2Linux DRM medium (route BLS in, or add COLOR PQ), plus a Y2Reborn UI setting.
   - Gain: modest.
6. **WDT pretimeout** (FIQ hwirq 0x96 as a normal IRQ) so that hangs leave a ramoops record. Y2Linux DT plus a check
   that SPI 118 reaches Linux; small, debug value.

## 4. On-player checks (read-only first; `busybox devmem`)

Y2Linux kernels are built without `CONFIG_DEVMEM`, so these need a small test module that does the same reads and
writes, or a kernel built with `CONFIG_DEVMEM` (noted 2026-12-14).

GPIO register layout:
- DIR 0x10005000, PULLEN +0x100, PULLSEL +0x200, DOUT +0x400, DIN +0x500;
- word = pin/16 × 0x10, bit = pin%16; SET = +4, CLR = +8;
- MODE 0x10005600 + (pin/5)×0x10, 3 bits at (pin%5)×3.

Read-only:
1. LK state still in place: `for a in 0x10005000 0x10005100 0x10005200 0x10005400 0x10005500 0x10005510 0x10005520
   0x10005550 0x10005570; do busybox devmem $a 32; done`.
   - Expect DIR0 = 0xF910 and DOUT0 bits 14/15 set (bit 15 follows the DAC rail).
   - Expect DIN0 bits 0, 2, 3 = 1 with no card, and DIN1 (0x10005510) bit 3 (GPIO19) = 1.
2. **SD detect**: `busybox devmem 0x10005500 32` with the card in and out. Bit 3 should go 0 with the card in.
3. **eMMC/DRAM**: `cat /sys/class/mmc_host/mmc0/mmc0:0001/name` (FNX2MB or FN62MB → the 1 GiB LPDDR3 eMCP entry).
4. **Keypad**: `for o in 4 8 c 10 14; do busybox devmem 0x100110$(printf %02x 0x$o) 32; done` while pressing every
   button and switch. Only KP_MEM1 bits 0/1 should change.
5. **Watchdog**: `ls /sys/class/watchdog/watchdog0/` (no `pretimeout` file today).

Low-risk writes (input pads only; restore afterwards):

6. **Pull-flip test** for GPIO0/2/30/117 and I2C2 88/89: switch the internal pull to down, read DIN, restore.
   - GPIO0 (pull already enabled and up): `busybox devmem 0x10005208 32 0x1` (pull-down),
     `busybox devmem 0x10005500 32` (bit 0), then restore with `busybox devmem 0x10005204 32 0x1`.
   - GPIO2 is the same with value 0x4.
   - I2C2, only while I2C2 is idle (it is unused): PULLSEL CLR 0x10005258 / SET 0x10005254, value 0x300; DIN
     0x10005550 bits 8/9.
   - If DIN stays 1 under the internal pull-down, something external drives or pulls the pin: the pin is wired.
   - GPIO30 and 117 have their pull disabled, so for each: enable it (PULLEN SET), read with pull-up and then
     pull-down, then disable it again (PULLEN CLR).
     - GPIO30: PULLEN 0x10005114/0x10005118, PULLSEL 0x10005214/0x10005218, value 0x4000, DIN 0x10005510.
     - GPIO117: 0x10005174/0x10005178, 0x10005274/0x10005278, value 0x20, DIN 0x10005570.
     - A level that does not follow the pull means the pin is driven.
   - Compare two units, a first revision (no FM) and a later one, for GPIO0/2/30/117.
7. **AUXADC AUX_IN0/1**: `busybox devmem 0x1100100c 32 3; busybox devmem 0x11001008 32 3; sleep 0.01;
   busybox devmem 0x11001014 32; busybox devmem 0x11001018 32`.
   - The registers are the same CON1 SET/CLR and DAT layout `thermal.c` uses for ch11.
   - Bit 12 = ready; mV ≈ code × 1500/4096 [inf from the MTK BSP].
   - Compare across units and revisions.
8. **PTP fuse**: extend Y2Linux's existing LK-ATAG devinfo parse (cpu-dvfs admission) to log index 16; bit0 =
   PTPINITEN.

Invasive, last and with care: GPIO14/19 identification.
- Drive the pin low for 2 s while watching the screen, audio, wheel and Wi-Fi, and reading battery current. For
  GPIO14: `busybox devmem 0x10005408 32 0x4000`, then restore with `busybox devmem 0x10005404 32 0x4000`. GPIO19 is
  bit 3 of 0x10005418/0x10005414.
- Risk: an unknown load loses power.

## 5. Dead ends

- Tech Brief pin-mode table: none exists. Table 2-4 lists primary names only; `MT6582.fig` supplies the modes.
- Board-revision ID in stock software: nothing reads an AUXADC channel or ID GPIO in the kernel, LK or modem table
  (`GPIO_MD_TEST` only). The DWS is identical in every release.
- Indicator LEDs driven by stock: none. The cust LED table has only the PMIC ISINK backlight. (Whether an LED is
  fitted is not checked.)
- GCPU: not on this SoC. PWM, SPI0, UART1-3 and MSDC2: no pin muxed. IrDA/HDMI pins: none in the DCT.
- MCDI: not in the MT6582 stock kernel (dpidle/slidle/SODI only, already tracked by Y2Linux).
- WMT GPIOs: `wmt_plat_gps_sync_ctrl` is a stub, the GPS LNA is "not defined" and I2S control only prints.
- Preloader GPIO table: not stored as the same u16 arrays (byte search failed). LK rewrites every pin anyway.
- CMDQ, VENC, JPEG encoder, camera ISP: no Y2 use without a camera.
