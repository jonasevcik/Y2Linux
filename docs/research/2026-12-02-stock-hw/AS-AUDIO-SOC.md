# Y2 audio/SoC capability RE: what stock has that Y2Linux does not use yet

Offline only. Sources: stock kernel 3.2.8-fm (`work/k-3.2.8-fm/vmlinux`, Linux 3.4.67, symbols), stock system.img 3.2.8,
CS43131 DS1155F2 (text extracted with macOS PDFKit: `work/audio-soc/ds/l0guwh.txt`; the PDF is AES-encrypted, so
there is no pdftotext route), MT6323 technical brief (`ds/6ydb0z.txt`), Linux 6.18 tree in
`worktrees/hires-24bit/Y2Linux/.cache/sources/linux-6.18` (read only), Y2Linux/Y2Reborn `upstream/main` (read only).
Confidence tags: [stock-code] disassembly, [datasheet], [repo] Y2Linux/Reborn git, [inferred].
Helpers added: `tools/regcalls.py` (constant args at BL sites), `tools/mmio_scan.py` (loads/stores in an MMIO
range), `tools/pdftext.py` (unused: the PDF is encrypted), `tools/pdf2txt.js` (JXA/PDFKit text dump). The S1 fork
added `tools/basescan.py` and wrote `S1-jpeg-mdp.md`.

---

## A1 CS43131

### (a) The on-demand load measurement was never removed. It was decoupled from the level, then parked. [repo]
- `c852008b` (2026-10-13, from contributor PR #38 / issue #37). It added `y2_hp/hpload_measure`, `hpload_dc`,
  `hp_gain` and the module param `y2_hpload_offset_ohm` (default 102). It skips AC steps unless `cirrus,ac-measure`
  ("never complete on this board"). It also fixed two upstream bugs: HP_STATUS/HP_LOAD_STAT were not volatile, and the
  dc-threshold/ac-freq defaults were inverted.
- `2c59a31e` (2026-10-18) added the ALSA `HP Output Level` control. From then on `hpload_measure` "reports the load and
  writes the requested level back", so a measurement no longer picks the level.
- It is still in `upstream/main:kernel/patches/0030-cs43130-system-pm.patch` (lines ~808-1016).
  docs/HEADPHONE-OUTPUT.md:37 says "`y2_hp/hpload_measure` still measures the load but no longer changes the level".
- **No contradiction.** HEADPHONE-OUTPUT.md:25 ("It has no impedance measurement") is in the *Stock* paragraph and
  describes the vendor driver.
- Reasons given for not using it:
  - Release audit F100 (docs/release/Y2-COMMUNITY-BETA-FEATURE-AUDIT.md:241) says "IMPLEMENTED_DISABLED ... DT omits
    IRQ/load properties ... Misleading detection or unsafe gain if guessed ... Keep disabled; no impedance project".
  - platform-v1-hardware-gates.md:83 says the same.
  - HEADPHONE-DRIVE-PLAN.md:32-37 reads the 102 Ω offset as a possible real ≈100 Ω output resistance and plans
    "suggest Low <50 Ω, never raise" once jack detection exists (Phase 4).
- New check [repo+datasheet]: the offset is **not** caused by the CS43130 hidden trims. Linux uses `hpload_seq2` for
  CS43131_CHIP_ID (cs43130.c:2155). That sequence has no DXD17/18/19 writes and matches DS1155F2 §5.14.1 exactly
  (0xF0013=0, 0xE0000=0x00/0x80/0x81, then 0x10/0x90/0x91, read 0xE000D/E). The decode is also right:
  RL_DC_STAT_1[7:0]:STAT_0[7:3] is the integer ohms, and the driver does `reg>>3 | reg2<<5`. The datasheet specifies
  ±10 % gain and ±1 Ω offset over 8-1200 Ω. A constant +102 Ω therefore points to the board, most likely a series
  resistor or the FM-antenna network. [inferred]

### (b) Datasheet: load detect, filters and DSD, and what stock touches
**DC load detect** (§4.5.2, §5.14.1; registers §7.5.13-7.5.19) [datasheet]
- Preconditions: crystal or MCLK running, PDN_HP=1, HP_IN_EN=0, HPDETECT high, HPLOAD_EN set and HPLOAD_ON_INT
  confirmed, DC_DONE unmasked.
- HP_LOAD_1 0xE0000: bit7 HPLOAD_EN, bit4 CHN_SEL (0=A, 1=B), bit1 AC_START, bit0 DC_START.
- The measurement ramps a voltage for 200 ms, holds 100 ms, then ramps down 200 ms. That is about 0.5 s per channel,
  ≈1.1 s for both.
- Result in RL_DC_STAT 0xE000D/0xE000E (13.3 fixed point, ohms). Status in INT_STATUS_4 0xF0003 / mask 0xF0013.
  The error bits (UNPLUG, OOR, HPON, NO_DC) are sticky.
- AC detect: HPLOAD_MEAS_FREQ 0xE0003/4 at 5.94 Hz/LSB with a 22.5792 MHz MCLK. It needs HPLOAD_DC_ONCE first, plays
  an audible tone, and returns RL_AC_STAT 0xE0010/11.

**Filters**
- PCM_FILT_OPT 0x90000: b7 FILTER_SLOW_FASTB, b6 PHCOMP_LOWLATB, b5 NOS (ignores b7/b6), b2 PCM_WBF_EN (192 kHz only,
  change with PDN_HP=1), b1 HIGH_PASS (default 1), b0 DEEMP_ON. Reset value 0x02.
- §5.9 gives a pop-free NOS on/off sequence: soft-ramp mute through 0x90003, wait 150 ms, change, unmute.

**DSD**
- Pins DSDCLK/SCLK2, DSDA/SDIN2 and DSDB/LRCK2 are shared with the XSP (§4.1.5).
- Registers: DSD_INT_CFG 0x70003 (M/S, PM), DSD_PATH_CTL_2 0x70004 (DSD_PRC_SRC b6:5 = 00 DSD pins / 10 ASP / 11 XSP,
  DSD_EN b4, DSD_SPEED) and the PDN_DSDIF bit in PWDN_CTL.
- DoP over the ASP goes up to 128·Fs (LRCK 352.8 kHz).

**Every register the stock driver touches** [stock-code] (`regcalls.py`, `work/audio-soc/cs43131-calls.txt`; the I2C
frame is [MAP23:16, MAP15:8, MAP7:0, ctrl INCR=1, data] per §4.13, so r0 is the register)
- Writes:
  - Clocks and serial port: 0x10006=0x04, 0x1000B=1/rmw, 0x1000C=0x05, 0x40018=0x0C.
  - Hidden-register unlock: 0x10010=0x99/0x00.
  - PWDN_CTL 0x20000: =0, plus rmw in on/off.
  - ASP channels: 0x50000=0, 0x50001=0, 0x5000A=6, 0x5000B=0x0E/0x06.
  - Headphone: 0x80000 OUT_FS rmw (`cs43131_apply_out_fs`), 0x80032 (DXD13)=0x20/0x00.
  - PCM: 0x90000=**0x02** (the reset default) in `cs43131_hw_init@c054c164`, 0x90001/2 volume, 0x90004 path (0x00/0x05).
  - Detect and interrupts: 0xD0000=0xCA, 0xF0010=0x9F.
- Reads: 0x10000, 0x1000B, 0x20000, 0x80000, 0xD0001, 0xF0000-0xF0004.
- `cs43131_debug_store@c054b584` can write any register from sysfs; that is debug only.
- The ioctl surface `cs43131_ioctl@c054ca70` (HAL `/dev/cs43131_dac`) offers hw_init, set_freq, on, off,
  voice_volume, set_stereo and set_mono.
- **Never touched**: DSD 0x7xxxx, XSP 0x40020-29 and 0x6xxxx, HP load 0xExxxx, CLASS_H 0xB0000, PCM_PATH_CTL_1 0x90003,
  PLL 0x3xxxx, CRYSTAL_SET, PAD_INT_CFG 0x1000D, CLKOUT, the programmable filter 0x9000A-0x90041.
- Stock therefore never selects a filter, never measures a load, never programs the filter and never uses DSD.
- The features that neither stock nor Y2Linux uses (programmable filter, 2 Vrms mode, de-emphasis) are listed in
  [DS-PERIPH.md §4](DS-PERIPH.md#4-cs43131-leftovers) (added 2026-12-03).

**Already in Y2Linux/Reborn** [repo]
- The upstream controls `PCM Filter Speed/Phase Compensation/Nonoversample Emulate` are a Reborn setting, "DAC Filter".
  `reborn-audio/native/audio.c:135-139` sets them in `wired_apply()` before a stream starts (HEADPHONE-OUTPUT.md:67).
- Small gap: if any path ever changes NOS while a stream runs, use the §5.9 mute/150 ms sequence.

### (c) The DSD pins
- Stock never configures the XSP/DSD registers. The stock kernel sets no I2S pin mux at all (the preloader/LK does).
  [stock-code]
- Y2Linux pinctrl touches only I2S GPIO43/44/46 (stock-suspend-re-ledger F26). [repo]
- Nothing shows SCLK2/SDIN2/LRCK2 reaching the MT6582, and the MT6582 AFE has no DSD output anyway. Treat them as
  **not usable** (pin wiring undetermined).
- The only DSD route is DoP on the existing ASP (Linux DAI `cs43130-asp-dop`, DSD_PRC_SRC=10). DSD64 needs
  176.4 kHz × 24-in-32 frames on the MT6582 I2S, which is the same open high-rate gate as 88.2/96 kHz.

**What "headphone-aware gain" would take** [repo+inferred]
- The kernel side mostly exists: `hpload_measure` and `hpload_dc`, refused while a stream is open (EBUSY), plus the
  jack poll from `204f2b61`. That poll runs only while the codec is powered, so an idle plug-in creates no event.
- Reborn: on the first wired stream after a new plug (or a "Measure headphones" button), call `hpload_measure`
  (≈1 s with the amplifier down), read `hpload_dc`, and *suggest* or *lower* to Low below ~50 Ω after the offset,
  never raise. About 150-250 lines plus settings UI.
- Optional kernel change: start the measurement in the poll's plug path and emit a uevent. About 50 lines.
- Before trusting it: calibrate the 102 Ω offset on a bench with 16/33/150/300 Ω resistors, and decide whether the
  offset is real output impedance (it changes the IEM response).

---

## A2 Mic / line-in: a built-in microphone exists (Classy #233); no line-in

**Correction 2026-12-13.** The first version of this section said "no microphone or analog line input is wired that
stock uses" and was wrong about the microphone. It rested on [stock-code] evidence that the mic paths are never
armed, plus an [inferred] step from there to "physically absent". The inference was wrong.

- **Classy PR #233** (Voice Search, release `20261213-beta`) records the Y2's built-in microphone on stock Android
  with plain `AudioRecord(MediaRecorder.AudioSource.MIC, 16 kHz, mono, 16-bit)` [comm]:
  - its code gives quiet-room noise of about 5–30 of 32768, and speech near the player above 1000;
  - the PR tested 13 spoken phrases on a Y2;
  - it pauses playback while recording because "the speaker is next to the microphone".
- **Why the static reading missed it.** The KK audio HAL writes the codec registers itself, through the AudDrv ioctls,
  and only when a capture stream opens. No boot or init code arms the uplink. The stock launcher's only recorder is FM,
  so nothing in stock ever opened the mic.
- **Path** [lab, 2026-12-13: a test module on a Y2 running Y2Linux, insmod only, nothing flashed]:
  - MT6323 AU_VIN0, the main-mic input (+ MICBIAS) → PGA → ADC → the PMIC's `ABB_AFE` uplink;
  - → AUD_CLK/AUD_MISO/AUD_MOSI (GPIO 26–28, mode 1 from LK);
  - → MT6582 AFE ADDA UL → I03/I04 → O09/O10 → VUL memif.
- **Register sequence:** a GPL-2.0 MediaTek kernel for MT8127 + MT6323 (`bq/aquaris-M10`,
  `sound/soc/mediatek/mt8127/`):
  - `mt_soc_codec_63xx.c` `TurnOnADcPowerACC`: PMIC 0x700–0x710 and the 0x4000 `ABB_AFE` block;
  - `mt_soc_afe_control.c` `SetI2SAdcIn`/`SetI2SAdcEnable`: AFE 0x114–0x13C;
  - its AFE interconnect table matches Y2Linux's DL1 and FM routes bit for bit.
- **Lab results** (16 kHz captures in a quiet room and with speech at 20–30 cm):
  - The mic is on input 0 (`AUDTOP_CON0[3:0] = 0`). Inputs 1 and 4 read flat, with or without bias, with no
    headset plugged in.
  - It needs MICBIAS (`AUDTOP_CON8` bit 3): it is an electret capsule, and without bias the input sits at the rail.
  - It is mono, on the left ADC channel. The right channel carries nothing.
  - Gain: +24 dB (PGA index 5) gives speech peaks of about 1650 and leaves about 26 dB of headroom. Classy's
    levels on stock are higher, so the stock HAL probably adds digital gain.
  - A constant DC offset of about −96 remains (no uplink high-pass filter is set), so software removes it.
  - The VUL DMA pointer advanced at exactly 16 kHz × 4 bytes a second. Mono mode works at 8, 16, 32 and 48 kHz.
  - GPIO 26–28 are already in mode 1 from LK, so a driver needs no pin setup.
- A capture driver built on this is on the fork branch `voice-search` (`docs/knowledge/microphone.md`), not
  upstream.

What still stands below: there is no analog line input. The only line-level input is FM, as I2S inside the SoC from
the MT6627 ("Y2 FM Capture" in Y2Linux). A **headset mic is unknown** (re-graded 2026-12-14): stock could never use
one, but the lab measured input 1 only with no headset plugged in. See HW-FINDINGS.md, "Absence claims, re-graded".

- **audio_policy.conf** is the unmodified generic MTK/goldfish template. It lists EARPIECE, BUILTIN_MIC, BACK_MIC,
  MATV, VOICE_CALL and FM, so it is no wiring evidence. factory.ini is the generic MTK list too (GPS, NFC, SIM).
- **HAL** `libaudio.primary.default.so` (757 172 B) is the generic MTK KK HAL: AudioMTKStreamIn, HD record,
  `AudioFtmBase::HeadsetMic_*_Loopback`, dual-mic NVRAM. The Y2-specific part is `AudioCustomization::EXT_DAC_*` on
  `/dev/cs43131_dac`.
  - It also opens `/dev/accdet`.
  - Y2Linux's earlier RE of the same HAL (BETA-8-FM-PLAN.md:39): `InitAudioFMInfo` asserts that FM is *not* analog.
    FM arrives as I2S on I00/I01.
- **Launcher** `priv-app/MyLauncher.apk` (com.innioasis.y1/y2) declares RECORD_AUDIO. Its only recorder is the FM
  recorder (`fm_recording`, `com.mediatek.fm.SAVE_A_RECORDING`, `FmRadioService`). It has no voice memo.
- **ACCDET** [stock-code]
  - `mt_board_init@c095c1f4` registers the device and `accdet_mod_init@c0492638` the driver.
  - `mt_accdet_probe@c0562b10` creates the input device, workqueues and `/dev/accdet`, and writes only PMIC
    0x77A=0x1A10 ("ACCDET use in 1.9V mode").
  - Nothing in ACCDET registers an EINT. The only EINT16 owner is `cs43131_hp_eint_register@c054b888`
    (`mt_eint_registration(16, 8)`).
  - The ACCDET interrupt enable (INT_CON0 0x166 bit2, set through 0x168=4) and ACCDET_EN (0x77C) are written only in
    `accdet_eint_work_callback@c05626fc`. That work is queued only from the missing EINT path.
  - **ACCDET is therefore never armed.** Headset-mic or key detection on MT6323 ACCDET/MICBIAS1 never runs. That
    fits a 3-pole jack wired to the CS43131 tip-sense only, but doesn't prove it [inferred].
  - Rechecked 2026-12-14: stock's jack driver reports every plug as switch state 2, Android's "headphones, no mic"
    (`cs43131_hp_switch_to_hp`, `cs43131_i2c_probe`, `cs43131_force_unplug_restore`). So stock Android never routes
    a recording to the jack, whatever the jack is wired to.
- **Kernel AudDrv** (the old ioctl driver; the HAL writes the registers): `AudDrv_ADC_Clk_On`, `AudDrv_Linein_Clk_On`
  and `Auddrv_UL_Interrupt_Handler` exist. They are generic, but the HAL uses them for the built-in mic (above).
- MT6323 has AU_VIN0/1/2 and MICBIAS0/1 balls [datasheet]. No stock code routes them at boot; the HAL selects one at
  record time. The built-in mic is on AU_VIN0 [lab].
- Y2Linux work: a capture driver for the MT6323 uplink + AFE VUL. On upstream `main`, Y2Linux's pwrap regmap can't
  read the 0x4000 `ABB_AFE` block, and its PMIC write list has no AUDTOP/ABB_AFE fields. The `voice-search` branch
  adds both.

---

## S1 Hardware JPEG and MDP: there is no JPEG *decoder* on the MT6582. Skip it. [stock-code] (fork; details in `S1-jpeg-mdp.md`)
**Why there is no decoder**
- `jpeg_drv_dec_power_on/off@c0509dbc/dcc` are empty stubs.
- `jpeg_probe@c0509c00` requests only the encoder IRQ (GIC SPI 141).
- The dead decoder code targets PA 0x15009000, which is VENC on this chip.
- The M4U port list has no JPGDEC port, and DEVAPC lists only IMGSYS_JPGENC.
- Stock's "Skia JPEG HW decoder" decodes in software (libSwJpgCodec/libmtkjpeg). Only colour conversion and resizing
  go to the MDP, through libdpframework and `/proc/mtk_mdp_cmdq` and `/proc/M4U_device`.

**What the chip does have**
- Encoder: PA 0x1500A000, registers matching mainline mtk-jpgenc.
- MDP: RDMA 0x14001000, RSZ0/1 0x14002000/3000, WDMA 0x14004000, ROT 0x14005000, TDSHP 0x14006000, CMDQ 0x1400F000.

**Mainline and Reborn**
- Mainline mtk-mdp needs the MT8173 VPU firmware, mdp3 needs an SCP, and both need SMI/IOMMU. None of that fits.
- Reborn already decodes with FFmpeg MJPEG at reduced IDCT scale (lowres up to 1/8, `reborn-media/native/media.c`
  `artwork_lowres`), then swscale to 180 px (commit `4895db4`).
- Measured on the player: 492.6 ms → 75.3 ms for a 4096² fixture with lowres (Y2-PLATFORM-V1-GRAPHICS.md:141).
- Gain is about 0, since the Huffman decode cannot be offloaded. An MDP driver would be 2-4 kLOC.

---

## S2 TRNG: a DT node, a clock-consumer fix and a config switch away, at about 70 % odds [stock-code for address and clock; inferred for compatibility]
- Stock has no TRNG driver. Its only references are the DEVAPC module name `INFRASYS_TRNG` and krng, the software
  RNG.
- Address: the stock DEVAPC module table lists INFRASYS modules in address order (MCUSYS_CONFIG 0x10200000, CONTROL,
  BOOTROM/SRAM, EMI, CIRQ, M4U 0x10205000, **EFUSEC 0x10206000** ✓, DEVAPC_MON, MCU_BIU, **AP_MIXED 0x10209000** ✓,
  AP_CCIF, MD_CCIF, GPIO1, MBIST, DRAMC_NAO, then **TRNG**). That places the TRNG at **0x1020F000**, the same address as
  mainline MT7623/MT2701 (`rng@1020f000`, `mediatek,mt7623-rng`, `CLK_INFRA_TRNG`).
- Clock: in Y2Linux the gate is `y2-trng-unused` = INFRACFG_AO (0x10001000) PDN0 **bit 13**
  (`clocks.c:349 y2_unused_bits[15]`). The `mt6582-clk.h:76` value 7 is only the binding index. Y2Linux currently gates
  this clock off as unused.
- Mainline `drivers/char/hw_random/mtk-rng.c`: CTRL 0x00 (bit0 EN, bit31 READY), DATA 0x08, compatible
  mt7623/mt7986-rng.
- Stock runs no TEE (no SMC/TZ symbols), so a secure-only TRNG is unlikely. DEVAPC permission for this domain is
  unverified.
- Work:
  - DT node `rng@1020f000 {compatible="mediatek,mt7623-rng"; reg=<0x1020f000 0x100>; clocks=<&y2clk Y2_CLK_TRNG>; clock-names="rng";}`.
  - Turn the unused gate into a real consumer clock.
  - `CONFIG_HW_RANDOM_MTK=y`.
  - About 30 lines.
- Benefit: faster CRNG seeding at boot (Wi-Fi/SSH keys). It is small, because jitter entropy already works.

## S3 eFuse unique ID: yes, a 64-bit per-chip HRID at 0x10206140/0x144 [stock-code]
- `masp_hal_get_uuid@c0560d1c` reads VA 0xF0206140/0xF0206144 (PA 0x10206140/0x10206144) into [w0, w1, w0, w1].
- `sec_get_random_id@c055e12c` returns SHA1(those 16 bytes)[0:16]. `sec_proc_rid@c0552938` serves it as `/proc/rid`
  (registered by `masp_probe`).
- A full MMIO scan of the kernel (`mmio_scan.py`, `efuse-access.txt`) finds only two other direct eFuse reads:
  - 0x10206060 bit1 = secure-boot enabled (`masp_hal_sbc_enabled`).
  - Y2Linux already uses the 8 thermal-calibration bytes at 0x10206100.
- Every other fuse value comes from LK through ATAG `g_devinfo_data` (22 words, `mt_fixup`):
  - idx 3 = bin/segment (L2CTLR, PTP, Mali)
  - idx 7-9 = thermal
  - idx 0xE = USB PHY
  - idx 0xF and 0x10-0x13 = PTP
  - The kernel never learns those fuse offsets; the mapping lives in LK.
- `get_serial@c001cb50` (a chip-ID-to-serial encoder) has no callers.
- Mainline nvmem `mtk-efuse` has compatibles `mediatek,efuse`/mt8173/mt8186. Y2Linux has its own read-only
  `mediatek,mt6582-efuse` node limited to `<0x10206100 8>`.
- Work: a second region or a widened node with a cell `hrid@140 {reg=<0x40 8>}` (aligned 32-bit reads, as for the
  thermal words). Userspace then derives stable per-device USB gadget MAC/iSerial (dev builds use the fixed
  `02:42:00:00:00:01` / `Y2LINUX-DEV-01`) and a device name or BT fallback. Kernel about 20 lines, userspace about 30.
- Privacy: hash it, as stock does.

## S4 Coulomb counter: there is none. A sense resistor exists, but only in the charge path [stock-code+repo]
- In `bm_ctrl_cmd@c04caf1c` (table at 0xc07571d0), commands 0-4 and 10 (`fgauge_initialization`, `read_current`,
  `read_current_sign`, `read_columb` (CAR), `hw_reset`, `dump_register_fgadc`, @c04ca9f0-c04caa54) are all
  `return 0` stubs.
- `battery_meter_get_car@c039ced4` returns the SW value [+0x668] or the CAR stub. The SOC_BY_SW_FG ("OAM") algorithm
  is active: `oam_init`, `oam_run`, `mtk_imp_tracking`, and the "SW_CoulombCounter" integrates a modelled current.
- The MT6323 has no FGADC. Its "fuel gauge" means the ISENSE/BATSNS AUXADC channels.
- The charge-current formula `(ISENSE(ch6) − BATSNS(ch7) + off) × 1000 / 68` (constant 0x78787879>>5 = 1/68) shows
  that stock compiles CUST_R_SENSE = 68 mΩ.
- Y2Linux measured ≈0.21 Ω (charging-current-policy.md:73-80). The resistor is fitted but sits only in the charger
  path, so it never sees discharge current. Y2Linux already knows this (ledger F27/F33).
- Nothing new to use. Already ported: stock profile tables plus the OAM charging correction.

## S5 VCDT and RTC spares: stock uses both; Y2Linux reads no VCDT, and of the spares uses only the battery % [stock-code]
**VCDT (charger voltage)**
- `battery_meter_get_charger_voltage@c039cf38` → cmd 8 → `read_adc_v_charger@c04caa68` =
  `PMIC_IMM_GetOneChannelValue(4)` × 36900/3900, i.e. R_CHARGER 330k/39k, ×9.46.
- `mt_battery_GetBatteryData@c03a06d8` reads it every BAT_thread tick.
- `mt_battery_notify_check@c03a08a4` raises "Charger over voltage" and stops charging above 0x1964 = 6500 mV.
- Y2Linux reads no VCDT (charging-current-policy.md:83, m4-charging.md:55).
- Heat (theory, not measured): the charger is linear, so it dissipates (Vbus - I*0.2 ohm - Vbat)*I
  (charging-current-policy.md, "Thermal reality of a linear charger", which assumes 5.0 V because VBUS is not read).
  At 6.9 V, just under the 7 V hardware cutoff, that is about 2.7x the heat: 1.94 W instead of 0.71 W at 650 mA, and
  1.36 W instead of 0.51 W at 450 mA after the 60 C step. Correction (second pass, DS-PMIC.md): the pass element
  is external (BJT + N-MOSFET from the VDRV ball, MT6323 design notice), so this heat is made in that transistor and
  the PMIC die only follows it, after a lag. Only the PMIC die temperature limits it; no pack temperature
  is read (stock's is a constant 25 C). Stock's 6.5 V stop guards this band; USB allows at most 5.25 V, so it takes
  a broken charger.
- Work:
  - Add channel 4 to the mt6323-auxadc IIO driver with a scale of 369/39 (check against a USB meter).
  - Report it as the USB supply's voltage_now.
  - Copy stock's 6.5 V stop.
  - Optionally step the charge current down when VBUS sags below about 4.5 V; that would unlock the 650/1100 mA
    policy safely.
  - About 60-120 lines.

**RTC spares** (MT6323 RTC at 0x8000; `hal_rtc_get/set_register_status@c0540cf8/dd4`, `hal_rtc_mark_mode@c054105c`,
`hal_rtc_save_pwron_time@c054173c`)

| Field | Stock use |
| --- | --- |
| AL_HOU 0x801C [15:8] | Battery SOC (`set_rtc_spare_fg_value` from `mt_battery_update_status`; `dod_init` reuses it if within 40 points: ledger F29 "main cause of ≈80 % after restart"). Stock writes mask 0xFF1F and keeps the alarm hour [4:0]. |
| PDN1 0x802C [5:4]=01 | Recovery boot (`arch_reset` → `rtc_mark_recovery`) |
| PDN1 bit13 | Fast boot (`rtc_mark_fast`) |
| PDN1 bit14 | KPOC, power-off charging (`rtc_mark_kpoc`) |
| PDN1 bit7 | Power-on-alarm time valid |
| PDN2 0x802E | [14:8] year, [3:0] month, [15] flag (power-on alarm time) |
| PDN2 [6:5] | LK UART select |
| PDN2 bit7 | AUTOBOOT |
| SPAR0 0x8030 | [5:0] sec (power-on alarm), bit6 XTAL, bit7 LPD |
| SPAR1 0x8032 | DOM[15:11], HOU[10:6], MIN[5:0] (power-on alarm) |
| OSC32CON 0x8026 | Keys 0x1A57/0x2B68 (ABB 32k) |

- Y2Linux: the kernel makes "No spare/boot word changes" (m4-end-user-power.md), but the platform already keeps
  the shown battery % in the stock spare (`y2-platform` `battery/display.rs`, commit 0f67aadf, ledger F29/F54).
- Opportunities, kernel/userspace about 40 lines each:
  - `reboot recovery`/KPOC via PDN1, if the Y2's LK honours the bits (LK not checked).
  - Wake from power-off at an alarm time (PDN1/PDN2/SPAR fields plus BBPU alarm-power-on).
  - Always use read-modify-write that preserves the alarm bits Y2Linux already uses.

---

## On-player checks for later (read-only unless noted)
1. `cat /sys/devices/.../cs43130*/y2_hp/hpload_dc` after `echo 1 > hpload_measure` with no stream (EBUSY otherwise).
   Repeat with 16/33/300 Ω resistors on a 3.5 mm breakout to fit gain and offset (bench, not read-only on the codec).
2. `amixer -c Y2Audio contents | grep -A2 -E 'Filter|Nonoversample|HP Output'`: confirm the filter controls follow the
   Reborn setting.
3. PMIC through the Y2Linux pwrap regmap debugfs, if exposed: read 0x077A, 0x077C, 0x0166 (expect ACCDET_EN=0 and
   INT_CON0 bit2=0) and RTC 0x801C, 0x802C, 0x802E, 0x8030, 0x8032. AL_HOU[15:8] should hold the last stock SOC on a
   unit fresh from stock.
4. eFuse HRID (Y2Linux kernels have no `devmem`, so this needs a read-only test module, or a kernel built with
   `CONFIG_DEVMEM`): `busybox devmem 0x10206140 32; busybox devmem 0x10206144 32`. EFUSE clock is on, since
   thermal reads 0x10206100. Compare two units, and compare `sha1(w0w1w0w1)` with stock `/proc/rid` if a stock unit
   is available.
5. TRNG (needs the clock on first, so not read-only: an unclocked read may hang): with INFRA PDN0 bit13 enabled,
   `devmem 0x1020F000 32` (CTRL); set bit0, poll bit31, read `0x1020F008` several times and check that the values
   change. Then run `rngtest`.
6. VCDT: read the AUXADC channel 4 raw value with USB unplugged and plugged, and compare ×369/39 with a USB meter.
7. S1: `grep -i -E 'jpg|jpeg|1500a000|14001000' /proc/iomem` should show nothing.
