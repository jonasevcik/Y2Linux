# Peripherals: panel, speaker amp, MT6627, CS43131 leftovers, eMMC

Offline pass, 2026-12-02. Nothing ran on a player. Baseline: Y2Linux `upstream/main` b4ce22aa, Y2Reborn `upstream/main`.

Sources (each download in its own `dl/ds-*` dir; text dumps in `work/ds/`):
- ST7701S SPEC v1.4 (308 pp., `st7701s.txt`); GalaxyCore GC9503V DS V1.00 (169 pp., `gc9503v.txt`).
- Awinic DS_AW87559_EN_V1.4 (45 pp., `aw87559.txt`); OCS OCA72559FQAD V1.0 (27 pp., `oca72559.txt`).
- MT6582 Technical Brief §1.4 "BT/WLAN/GPS/FM with MT6627" (`dl/ds-mt6582/MT6582_djvu.txt`); MT6625L datasheet OCR;
  `dl/ds-mt6627cafe/MT6627.pdf` (really a WBW5210 MT6572+MT6627 reference schematic; page 10 has the MT6627 QFN40 pinout).
- **The FCC MT6627 PDF could not be fetched**: fcc.report, fccid.io and apps.fcc.gov all answer 403 (Cloudflare
  challenge), and the Wayback Machine has only 2411911, not 2411916. The MT6627 rows rest on the TB, the reference
  schematic and MT6625L.
- CS43131 DS1155F2 (`work/audio-soc/ds/l0guwh.txt`); MT6323 datasheet (`dl/ds-mt6323/mt6323l.txt`, ISINK only).
- Stock 3.2.8-fm kernel + `lk.bin`. New tool: `tools/lcmtab.py` (dumps MTK `LCM_setting_table` rows). LK and kernel
  ST7701S init/resume tables are byte-identical (`work/ds/lk-st7701-tables.txt`).

Tags: [ds] datasheet, [stock-code] disassembly/stock config, [repo] Y2Linux/Y2Reborn git, [inf] inferred.

## 1. Panel: ST7701S (owner's unit) and GC9503V

What stock sends [stock-code]: LCM_DRIVER structs at 0xc0a00ee8 (ST7701) / 0xc09fff5c (GC9503V) fill only name,
set_util_funcs, get_params, init, suspend, resume and compare_id. The set_backlight, esd_check and esd_recover slots
are NULL, and `DISP_EsdRecoverCapbility`@c0513574 also finds the LCM_PARAMS ESD/TE words zero, so stock never runs a
panel ESD check. ST7701S init: Cmd2 BK0 C0/C1/C2/CC/B0/B1, BK1 B0–D0 then E0–EF (GIP), BK3 EF/E8, SLPOUT, DISPON.
Suspend: DISPOFF, SLPIN, then the datasheet's deep-standby flow. No 36h/3Ah/39h/51h–55h/35h is ever sent. Y2Linux
`kernel/platform/panel.c` replays exactly these tables [repo].

| Feature | Datasheet ref | Wired? (evidence) | Stock uses? | Y2Linux uses? | What it could give | Confidence |
|---|---|---|---|---|---|---|
| Deep standby (DSTB: `FF 77 01 00 00 00 80`, then `FF 77 01 00 00 80`) | ST §12.3.2.23–24 p.285–286 (exit by RESX only, §10.1 p.164) | WIRED: stock suspend rows | Yes | Yes (`power_down`, on by default for confirmed panels, contract.json:2076) | already used | [ds][stock-code][repo] |
| CABC 55h CABC_MD, 5Eh min brightness, 53h BCTRL/DD/BL dimming, 51h DBV | ST §11.2–11.3 p.175–183, §12.2.32–36 p.220–225; GC 51h p.131 | ABSENT path: these act only on the LEDPWM/LEDON pins. Stock lcd-backlight is `MT65XX_LED_MODE_PMIC` (cust_led_list@c0a00f38: mode 3, data 0) and set_backlight is NULL. MT6323 ISINK modes are PWM/breath/register only, with no external PWM input (MT6323 ISINK0_CON0[3:2]) | No | No | nothing: without LEDPWM reaching the backlight, CABC only brightens the image | [ds][stock-code] |
| **Colour enhancement 55h CE_ON + CEMD (low/med/high)** | ST §12.2.36 p.225 | LIKELY: on-chip image processing that needs only DSI writes, which both firmwares already send | No | No | a "vivid colours" option | [ds][inf] |
| **Sunlight Readable Enhancement BK0 E0h (SRE + 16 levels)**; E1h noise reduction, E2h sharpness, E3h colour calibration, E4h skin tone | ST §12.3.2.16–20 p.278–282 | LIKELY: stock writes E0–EF only after selecting BK1 (GIP rows 22–34), never in BK0 | No | No | an "Outdoor" display mode for a player used outside; ST7701S only | [ds][stock-code] |
| Digital gamma B8h DGMEN + B9h/BAh LUTs (R, B) | ST §12.3.2.3–5 p.265–267 | LIKELY (BK0, unwritten) | No | No | warm/night tint done in the panel | [ds] |
| Colour inversion 21h INVON | ST §12.2.19 p.205 | LIKELY | No | No | free "invert colours" accessibility mode | [ds] |
| Idle mode 39h / DSI Colour Mode On (8 colours) | ST §10.1 p.164, §8.7.2.3 (Colour Mode packets); GC features p.6, p.129 | LIKELY | No | No | 8 colours is unusable for the UI. No idle current is given (v1.4 lists sleep-in only) | [ds] |
| Partial mode 12h + C5h PARCTRL / GC 30h | ST §12.3.2.11 p.273 | LIKELY | No | No | little in video mode | [ds] |
| Tearing effect 34h/35h | ST §8.7.2.2.3.2 p.89, note 5: "TE cannot be used in MIPI video mode" | n/a | No (TE params zero) | No | moot: the panel has no GRAM and the host streams every frame | [ds][stock-code] |
| Sleep-in current | ST §7.4 Table 3 p.46: MIPI IDDI 5 µA / IDD 70 µA typ (10/150 max). GC §9 sleep-in and DSTB ≈10 µA (OCR garbled) | — | — | — | normal/idle currents are not in either datasheet | [ds] |
| Display ID 04h, ST 0xA1 | ST §12.2.3 p.189, §12.2.56 p.247 | WIRED | compare_id | Yes (identify) | — | [stock-code][repo] |
| **RDDPM 0Ah (BSTON/SLPOUT/DISON), RDDSDR 0Fh (RLD/FUND), RDNUMED 05h (DSI parity errors)** | ST §12.2.8 p.194, §12.2.13 p.199, §12.2.4 p.190; GC 0Ah p.115 | WIRED: DCS reads work (Y2Linux reads 04h/A1h). Y2Linux skips them only on boots that need doubled DSI register reads (0017-mt6582-dsi.patch:454) | No (no esd_check) | No: only a host-side "no frames → DSI restart" (0017) | after init, check 0Ah = SLPOUT+DISON and replay the init otherwise; put the 05h DSI error count in the report | [ds][stock-code][repo] |
| **Frame rate / porches (ST in video mode follows host timing)** | ST C0/C1/C2 p.269–271, §8.7.2.4 | WIRED: stock kernel ST params (`lcm_get_params`@c04a25f8): HSA 10, HBP/HFP 80, VSA 8, VBP/VFP 100, pll_div1 2, fbk_div 15. GC (@c04a2314): 200/200, 60/60, div1 1, fbk 13 | ST at ≈42 Hz | GC timing for both, ≈63 Hz (panel.c mode; BETA-8.1 "Known gaps") | a stock-timing ST7701S mode, about 1/3 fewer frames to fetch, send and drive while the screen is on | [stock-code], Hz [inf]: lane rate ∝ (fbk+1)/div1_real = 4/7 of GC; frame cost 650×568 vs 890×488 px → 0.67 × 63 Hz |
| Inversion C2h NLINV (1-dot, 2-dot, column) | ST §12.3.2.9 p.271 | WIRED | 2-dot (0x21) | same | column inversion would lower source-driver power, but crosstalk risk and no numbers | [ds] |
| Spread spectrum CEh (DSSE) | ST §12.3.2.15 p.277 | LIKELY | No | No | less panel-oscillator EMI (FM desense?); unmeasured | [ds][inf] |

GC9503V (minority panel): its command set has 0Ah, 39h, 12h/30h and 51h→LEDPWM, but no 53h/55h CABC, no
sunlight/CE block and no TE in video mode (§6.1 p.111–138) [ds]. The only usable leftover is the 0Ah check.

## 2. Speaker amp: AW87559 (ID 0x5A) / OCA72559 (ID 0x09), I2C1 0x58, enable GPIO8

The stock `aw87559_on`@c054acc4 picks a table by chip ID, and Y2Linux `kernel/audio/aw87559.c` copies both tables
verbatim with no ALSA controls [stock-code][repo]. Neither had decoded the tables, so they are decoded here against the
two datasheets:

| Feature | Datasheet ref | Wired? (evidence) | Stock uses? | Y2Linux uses? | What it could give | Confidence |
|---|---|---|---|---|---|---|
| Mode, SYSCTRL 0x01 | AW p.29; OCA p.16–17 | WIRED (stock probe, Y2Linux donor log: OCA72559) | AW: **0x78 speaker mode**. OCA: **0x7C = RCV_MODE_EN=1, receiver mode** | same as stock | — | [ds][stock-code] |
| PA gain 0x06 | AW p.31; OCA p.19 | WIRED | AW 0x0C = 18 dB. OCA 0x01 = **1.5 dB** (receiver range) | same | — | [ds][stock-code] |
| Boost 0x03/0x05/0x0C/0x0D/0x0F | AW p.30, 33–34; OCA p.18, 22–23 | WIRED | AW: 9.0 V, 3.5 A, adaptive MD2 (7.0 V step above 0.4 W, full above 2.0 W, 40 ms timers). OCA: 9.0 V, 3.75 A, **0x0C=0 direct pass (VBST=VDD)** | same | AW already adaptive; the 1.0 W guard keeps it at ≤7 V, so there is no battery gain left | [ds][stock-code] |
| Speaker guard / AGC 0x07–0x0B | AW p.31–33; OCA p.20–22 | WIRED | AW: AGC3 1.0 W@8 Ω, AGC2 1.8 W, AGC1 on. OCA: **slow AGC off (0x07 b4), fast AGC off (0x09=0x0B), limiter off (0x0B b0)** | same | — | [ds][stock-code] |
| Battery safeguard 0x02 | AW p.30; OCA p.17 ("prevents high current when the battery is low") | WIRED | AW 0x16: on, 3.5 V, cap 6 Vp, 1 ms. OCA 0x09: **off** | same | — | [ds][stock-code] |
| **OCA72559 parity** (speaker mode + slow AGC at 1.0 W + battery tracking, as the AW table) | OCA p.16–23 | WIRED | No | No | OCA units: about +3 dB speaker headroom (≈0.5 W at 1.5 dB from the 1.73 Vrms route vs the AW's 1.0 W guard) plus brown-out protection at low battery | [ds][stock-code], dB [inf] |
| Louder AW: AGC3 guard up to 2.0 W, gain to 27 dB | AW p.31 | WIRED | No | No | louder, but the speaker rating is unknown and stock chose 1.0 W | [ds][inf] |
| Receiver mode on AW (0–10.5 dB, 11–19 µV noise) | AW p.1, p.29 | WIRED | No | No | quiet "night speaker"; low value | [ds] |
| OCP/OTP/SCP, thermal AGC 150 °C | AW p.1, 29; OCA p.5–6 | automatic | — | — | no status register in either map, so nothing to read | [ds] |
| Hidden registers (AW 0x04, 0x0E, 0x10, 0x58, 0x60–0x79) | AW p.29 ("reserved for debugging and testing") | — | vendor trims | copied | do not touch | [ds][stock-code] |
| Shutdown (RSTN = GPIO8 low, 0.1 µA) | AW p.1 | WIRED | Yes | Yes | used | [ds][repo] |

## 3. MT6627 (with CONSYS)

| Feature | Datasheet ref | Wired? (evidence) | Stock uses? | Y2Linux uses? | What it could give | Confidence |
|---|---|---|---|---|---|---|
| FM transmit | TB §1.4 p.9 and MT6625L §1.1, §3.8.1: "complete FM receiver"; QFN40 pinout: FM_LANT_N/P (37/38) inputs only | **ABSENT**: no TX pin; stock `fm_tx_support`@c03df7e4 calls a chip op that the MT6627 table leaves NULL (no `mt6627_*tx*` symbol) | No | No | nothing. FM-core TX code is generic MTK (MT6620/6628). Legal: EU/US low-power FM TX rules would apply anyway | [ds][stock-code] |
| FM band 76–108 MHz (TB), 65–108 MHz, 50 kHz steps (MT6625L) | TB §1.4 p.9; MT6625L §1.2.2 p.7 | LIKELY: same tuner/antenna; channel register counts from 64 MHz (`y2_fm_channel_reg`) | stock band not checked | No: 87.5–108 fixed (`fm-protocol.h:15-16`) | Japan 76–95 MHz region | [ds][repo] |
| **Forced mono** (top 0x50, reg 0x75 bit 3) | MT6625L §1.2.2 "stereo noise reduction" | WIRED | Yes: `mt6627_SetMonoStereo`@c03e8780; launcher calls setStereoMono (R-RADIO) | No (fm.c has no 0x75) | mono toggle for weak, hissy stations | [stock-code][repo] |
| Soft-mute, CQI-adaptive demod, stereo NR, anti-jamming | MT6625L §3.8.1 p.27 | WIRED | automatic in DSP | automatic (same patch/coeff) | already used | [ds] |
| **Thermal sensor + ADC (−40…120 °C)** | MT6625L §3.6.2 p.15 | LIKELY: the WMT link is live in Y2Linux | Yes: `opfunc_therm_ctrl`@c03f5970 sends `01 11 01 00 02` (read), event `02 11 02 00 <temp>` (table @c09fae74); `wmt_dev_tm_temp_query`@c0412c60 feeds the `mtktswmt` zone | No (no therm in connectivity/) | radio-chip temperature in thermal and diagnostics, ≈40 lines | [ds][stock-code][repo] |
| Wi-Fi 5 GHz | TB §1.4: "Single-band (2.4 GHz)" | **ABSENT** (MT6625L is the 5 GHz part) | — | — | — | [ds] |
| Wi-Fi HT40 (20/40 coexistence) | TB §1.4 | LIKELY | NVRAM | NVRAM (`uc2G4BwFixed20M`, wlan_lib.c:5173) | no real gain in 2.4 GHz | [ds][repo] |
| Wake-on-WLAN / packet filter | — | UNKNOWN | — | `CFG_ENABLE_WAKEUP_ON_LAN 0` (config.h:1226); ARP filter code present | low for a player | [repo] |
| Wi-Fi power save (Fast-PSP / MAX-PSP) | — | WIRED | Yes | Yes (gl_cfg80211 set_power_mgmt; platform `wifi_power_save`) | used | [repo] |

## 4. CS43131 leftovers

| Feature | Datasheet ref | Wired? (evidence) | Stock uses? | Y2Linux uses? | What it could give | Confidence |
|---|---|---|---|---|---|---|
| INT pin (27/C5, open drain, active low, VP domain) | DS1155F2 pin table §2 | **WIRED to GPIO16/EINT16**: stock `cs43131_hp_eint_register`@c054b888 sets mode 0, input, pull off (external pull-up), 32 ms HW debounce, level-low, and reads INT_STATUS_1..5 (clear-on-read) before unmask. HP_DETECT (22/F4) is the codec's tip-sense *input*, so EINT16 is INT, not the jack switch | Yes | Knows it; leaves it unwired and polls (DT comment, 0030:1102) | — | [ds][stock-code][repo] |
| **Plug detect with the codec idle**: HPDETECT_CTRL=11, RCO MCLK, PDN_XTAL=1 | Table 3-19 case 2: VD 256 µA + VP 32 µA = **576 µW**; §7.5.11 0xD0000 | WIRED (INT above) | while powered | No: "powered down, nothing polls" | idle plug/unplug events (output shown or switched before Play); needs EINT16 plus handling of the XTAL bits in the IRQ (#52) and VD/VL kept up | [ds][repo] |
| **CLKOUT** (33/B2, CLKOUT_SEL default XTAL ÷2 = 11.29 MHz) | §7.3.1 0x40004; PDN_CLKOUT in 0x20000 | pin destination UNKNOWN | on (PWDN_CTL=0) | on with the crystal (0030:112-135) | turn it off after the crystal starts: less power and EMI. 8×/9× = 90.32/101.61 MHz fall in the FM band | [ds][stock-code][repo]; EMI [inf] |
| **ASP error and DAC overflow status** (INT_STATUS_2 0xF0001: NOLRCK/EARLY/LATE/ERROR/OVFL; INT_STATUS_1 b7 DAC_OVFL) | §7.6.1–2 p.134–135 | WIRED (I2C) | read only to clear | never read | per-stream LRCK error counter in `y2_hp` diagnostics, a DAC-side witness for I2S glitches/pops. INT_STATUS_2 is separate from the XTAL bits, so no #52 conflict | [ds][stock-code][repo] |
| Auto-mute PCM_AMUTE (8192 static samples) | §7.5.5 0x90003 (default 1) | WIRED | default on | default on | already used | [ds] |
| PLL / MCLK (XTAL 22.5792 MHz; PLL makes 24.576) | §7.1.6, §7.2, Table 3-15 | WIRED | direct XTAL (0x10006=0x04) | PLL for the 48 kHz family (0030:502-510) | used | [ds][repo] |
| ASP master (codec clocks the I2S from its crystal) | §7.3.10 ASP_M/SB | UNKNOWN: needs MT6582 I2S slave input | slave (0x40018=0x0C) | slave | parked | [ds][stock-code] |
| Over-current / short protection | §4.3.3 p.36, Table 3-18 (limiter 120–160 mA) | built in | — | — | no interrupt or status bit exists (§7.6), so nothing to read | [ds] |
| Alternate HP path (HPIN, 625 µW) | Table 3-19 case 4 | UNKNOWN (HPIN wiring) | never HP_IN_EN | No | — | [ds] |
| VP vs the DT's VGP2 1.8 V | Table 3-1: VP ≥ 3.0 V (HV_EN=0), ≥ 3.3 V (HV_EN=1); §4.3 p.33 | DT says `VP-supply = <&vgp2>`, but working 1.41/1.73 Vrms levels with HV_EN=1 need VP > 3.3 V, so VP is battery/VSYS | — | — | HP_DETECT/INT/RESET (VP domain) stay powered from the battery. Below about 3.3 V the Medium/High levels (HV_EN=1) are out of spec, so the datasheet-correct behaviour is a low-battery fallback to HV_EN=0 | [ds][repo]; wiring [inf] |
| **Programmable filter**: 1 first-order and 3 second-order IIR stages (a 7th-order filter), Q1.17 coefficients as LSB, MSB and sign bytes | §4.14 p.62; §7.5.7–7.5.9 p.130 (0x9000A stage enables, 0x9000B coefficient source, 0x9000C–0x90041 coefficients) | WIRED (inside the DAC, I2C) | never (no write in 0x9000A–0x90041, AS A1) | never (not in 0030 or mainline cs43130) | runs inside the DAC at the input rate, after the 16-bit link. It could hold the fixed "player correction" of HEADPHONE-OUTPUT.md's measurement plan, or take up to 3 of the equalizer's biquads out of the 16-bit stream, so a boosting profile needs less preamp. It can be programmed only with PDN_HP set, and must be off for the load measurement and WBF. Unknown: where it sits against the volume and how much headroom it has inside (the §4.2.1 figure doesn't place it), and whether Q1.17 is precise enough for bass shelves at 44.1 kHz. A kernel change, so after 1.0; prove it with an analog measurement first | [ds][stock-code][repo] |
| **2 Vrms full scale** (+1dB_EN, 0x80000 bit 0) | §7.5.1 p.127 | WIRED | never (writes 0x10 and 0x30) | never (the levels write 0x10/0x20/0x30) | a level above High for headphones of 600 Ω or more. Works only with OUT_FS=11 and HV_EN=1 (VP > 3.3 V). A new setting, so after 1.0; niche | [ds][stock-code][repo] |
| **De-emphasis** (DEEMP_ON, 0x90000 bit 0; 44.1 kHz only) | §7.5.2 p.128; Table 3-9 note 9 | WIRED | off (0x90000=0x02) | the kernel offers mainline's ALSA control `PCM De-emphasis Filter` (0030:768); Reborn never sets it | correct playback of CD rips made with pre-emphasis (a cue-sheet flag). 44.1 kHz is the only wired rate now, so it would work. FFmpeg's `aemphasis` does the same in software for every output, so the DAC isn't needed | [ds][repo] |
| Channel swap, copy and invert (PCM_PATH_CTL_2 0x90004) | §4.2.1 p.31; §7.5.6 p.129 | WIRED | speaker 0x05, headphones 0x00 | the same (0030:633-637) | the speaker's mono differential already uses it. COPY_CHAN copies left over right; it isn't a mono mix, so a mono setting for one-ear listening still needs a software sum | [ds][repo] |
| Class H adapt-to-signal (ADPT_PWR=111) | §4.3.1 p.33; §7.5.10 p.131 | WIRED | never writes CLASS_H; the reset value 0x1E keeps 111 | 0x1C and 0x1E keep 111 | already used | [ds][repo] |
| Soft-ramped volume (PCM_SZC=10, about 1 dB/ms) | §4.2.1 p.31; §7.5.5 p.129 | WIRED | default | default (mainline's 0xA8); volume and balance live in the DAC Master since Y2Reborn #207 | already used | [ds][repo] |
| HV_EN against the load | §4.3 p.33; §7.5.10 bit 1; Table 3-5 | — | never writes CLASS_H (0x1E: HV_EN on) | Medium and High set HV_EN on, following mainline's `hv_seq` (0030:614-617) | the datasheet text supports HV_EN=1 only for loads of 600 Ω or more. Mainline (written by Cirrus) turns it on above a measured 50 Ω and uses 1.73 Vrms above 120 Ω. Table 3-5 characterises OUT_FS=10 (Medium's 1.41 Vrms) with HV_EN=0, so Medium would be in spec at any load and battery level with HV_EN off; High has no HV_EN=0 form. The suspected ≈100 Ω in series with the jack (HEADPHONE-OUTPUT.md) raises the load the chip sees. A question for a measurement, not a known fault | [ds][repo] |

The rows from "Programmable filter" down were added on 2026-12-03, from DS1155F2, mainline cs43130 (Linux 6.18) and
Y2Linux `upstream/main` 42c8a819 (the `0030:` line numbers are in that revision's patch file). Nothing ran on a player.

## 5. eMMC (Samsung FNX2MB / FN62MB, EXT_CSD card type 0x57)

| Feature | Datasheet ref | Wired? (evidence) | Stock uses? | Y2Linux uses? | What it could give | Confidence |
|---|---|---|---|---|---|---|
| **Life time A/B [268/269], PRE_EOL [267]** | JEDEC 5.1 | WIRED | — | Captured in the report (`y2-platform` facts.rs:265-290, plus debugfs `ext_csd`). Not in `health`, not shown in Reborn (client.rs shows eMMC mode/card/tuning/faults only) | storage wear in Settings → About, and a health warning at PRE_EOL ≥ 2 | [repo] |
| Cache [249–252] / CACHE_CTRL [33], FLUSH [32] | JEDEC 5.1 | WIRED | — | kernel default; firewall admits 32/33 (storage-policy.h:76-77) | used (if CACHE_SIZE > 0: check) | [repo] |
| POWER_OFF_NOTIFICATION [34] | JEDEC 5.1 | WIRED | — | admitted 1..3 (storage-policy.h:78) | used | [repo] |
| Sleep notification (value 4) / CMD5 sleep | JEDEC 5.0+ | WIRED | — | CMD5 admitted, value 4 refused | low | [repo] |
| Auto-BKOPS (BKOPS_EN [163] AUTO_EN) | JEDEC 5.1 | WIRED | not seen | firewall refuses index 163 | idle GC; little write load on a player | [repo] |
| HS400 | JEDEC 5.1 | **ABSENT** on the host: MT6582 MSDC0 pins are CLK/CMD/DAT0-7/RSTB, with no data strobe | — | HS200 (Y2-STORAGE-CEILING.md) | — | [ds TB pin list][repo] |
| FFU, sanitize/secure erase/TRIM, RPMB (512 KiB / 4 MB) | JEDEC 5.1 | WIRED | — | refused by policy (production-storage-v1.md:118-121) | none worth the risk | [repo] |

## Top candidates (unused by both, wired or likely)

1. **OCA72559 parity**: speaker mode, slow AGC at 1.0 W and battery tracking on, like the AW87559 table. Small:
   about 15 table lines in Y2Linux `kernel/audio/aw87559.c`. Needs an OCA72559 unit and a listening test (the donor
   unit is OCA).
2. **ST7701S display options**: sunlight-readable enhancement (BK0 E0h) and colour enhancement (55h CE). Small:
   module parameters written in `prepare()`, about 40 lines in Y2Linux `kernel/platform/panel.c`, plus a Reborn
   Display setting (about 30 lines).
3. **ST7701S at stock timing (≈42 Hz)**: a per-panel `drm_display_mode` with porches 80/80/100/100. Small, in Y2Linux
   panel.c and DSI. Measure the current on vs off first.
4. **Panel health check**: read 0Ah after init (replay the init if SLPOUT/DISON is missing) and report the 05h DSI
   error count. About 40 lines in Y2Linux panel.c.
5. **CS43131 ASP/DAC error counters** (INT_STATUS_2, DAC_OVFL) in `y2_hp` diagnostics. About 30 lines in Y2Linux 0030.
6. **CLKOUT off after the crystal starts**, plus an FM noise-floor check at 90.3/101.6 MHz. About 5 lines in Y2Linux 0030.
7. **FM forced mono + 76–95 MHz region**. About 30 lines in Y2Linux `connectivity/fm.c`, plus a Reborn toggle.
8. **Radio-chip temperature** via WMT 0x11. About 40 lines in Y2Linux `connectivity/wmt.c`, as hwmon or a report field.
9. **eMMC wear in Settings and health** (life_time/pre_eol_info are already read). About 30 lines in Reborn plus a
   platform health rule.
10. **Idle jack detection** (EINT16 + HPDETECT standby, ≈0.6 mW). Medium size, Y2Linux 0030 + DT; after 1.0.
11. **CS43131 programmable filter** for a fixed player correction or part of the equalizer, after the 16-bit link.
    Y2Linux 0030 (coefficient upload while PDN_HP is set) plus Reborn; after 1.0, and only after an analog measurement
    shows the headroom and precision are good enough (added 2026-12-03).

## On-player checks (read-only first)

```sh
# Panel: which one, refresh rate (count DSI/OVL vblank IRQs over 10 s)
cat /sys/module/panel/parameters/panel_kind
grep -i -E 'dsi|ovl|rdma' /proc/interrupts; sleep 10; grep -i -E 'dsi|ovl|rdma' /proc/interrupts
# Amp: which chip this unit has
dmesg | grep -i -E 'aw87559|oca72559|chip id'
i2cdetect -l
# while the speaker plays (the amp answers only then):
i2cget -f -y 1 0x58 0x01; i2cget -f -y 1 0x58 0x02; i2cget -f -y 1 0x58 0x06
# CS43131 jack state and EINT16 line
cat /sys/bus/i2c/devices/1-0030/y2_hp/jack
cat /sys/kernel/debug/gpio | grep -i -E 'gpio-?16\b' || true
# eMMC health and EXT_CSD bytes (CACHE_CTRL 33, PON 34, BKOPS_EN 163, REV 192, CACHE_SIZE 249-252, EOL 267-269, BKOPS_SUPPORT 502)
C=/sys/class/mmc_host/mmc0/mmc0:0001; cat $C/life_time $C/pre_eol_info $C/rev $C/fwrev
x=$(cat /sys/kernel/debug/mmc0/mmc0:0001/ext_csd)
for i in 33 34 163 192 249 250 251 252 267 268 269 502; do echo "$i $(echo $x | cut -c$((2*i+1))-$((2*i+2)))"; done
```

Not read-only (test builds; ask first):
- Panel: write BK0 E0h = 0x1F (SRE max), and separately 55h = 0xB0 (CE high), at screen-on; then read 0Ah, expecting
  0x9C. Compare the ST7701S at stock porches with screen-on current on a USB meter.
- OCA72559 unit: speaker-mode table (SYSCTRL 0x01 = 0x78, gain 0x06 = 0x0C (18 dB), slow AGC 0x07 = 0x45 (on,
  1.0 W@8 Ω), adaptive boost 0x0C = 0x03, battery tracking 0x02 = 0x16); compare the level and listen for distortion.
- CS43131: `i2ctransfer` read of 0xF0001 after a stream (clear-on-read; never read 0xF0000 while the crystal starts).
  CLKOUT: set PDN_CLKOUT (0x20000 bit 1) during FM on a later-revision player and compare `fm/signal` at 90.3 and
  101.6 MHz.
- MT6627: a test module that sends WMT `01 11 01 00 02` and logs the `02 11 02 00 xx` byte.

## Dead ends

- CABC / 51h–53h dimming: LEDPWM has no path to the MT6323 ISINK backlight (PMIC mode, no external PWM input).
- Panel idle mode / partial mode: 8 colours or a partial window is no use for this UI; no current figures to justify it.
- TE: unusable in MIPI video mode (ST §8.7.2.2.3.2).
- GC9503V extras: no CABC/CE/sunlight registers; only 0Ah applies.
- FM transmit: MT6627 has no TX path (RX-only pins, NULL TX op).
- Wi-Fi 5 GHz: single-band chip. HT40 and WoWLAN: no gain for a music player.
- CS43131 short/over-current interrupts: none exist (limiter only). HPIN alternate path: wiring unknown.
- CS43131 native DSD, rates above 48 kHz, wideband flatness (192 kHz only) and PCM/DSD alert mixing (needs DSD): the
  MT6582 I2S stops at 48 kHz, DoP needs 176.4 kHz frames, and the DSD pins' wiring is unknown (AS A1 (c)).
- AW87559 battery saving: adaptive boost is already on, and the 1.0 W guard keeps VBST ≤ 7 V.
- Amp fault readback: no status register on either chip.
- eMMC HS400 (no data strobe), FFU, sanitize/secure erase, RPMB: absent or refused by policy.
- FCC MT6627 PDF: blocked by Cloudflare (403); replaced by TB §1.4, the reference schematic and MT6625L.
