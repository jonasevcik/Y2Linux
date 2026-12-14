# MT6323 PMIC: datasheet sweep

## Sources and method

- **Datasheet:** `MT6323L_PMIC_Data_Sheet_V1.3_20150724` (177 pp.). OCR text plus page images (jp2 to PNG) for the tables
  the OCR mangled, in `dl/ds-mt6323/` and `dl/ds-mt6323-pages/`.
- **Also used:**
  - `MT6323L_for_MT8127_Design_Notice_V0.1` (slides);
  - `MT6582_MB` (reference schematic text);
  - the MT6323 brief (`work/audio-soc/ds/6ydb0z.txt`) for the 145-ball pin map.
- **Stock field map:** every `upmu_set_*`/`upmu_get_*` accessor in the 3.2.8-fm kernel was decoded into its
  (register, mask, shift) pair with `regcalls.py`. The result, 1415 fields, is in `work/ds/pmic/fieldmap.txt`.
  Then all callers with constant arguments were listed (`upmu_set_callers.txt`, `direct_callers.txt`). Names were
  joined to registers with the new `tools/pmicjoin.py`.
- **Stock LK:** the LK ISINK code was decoded with the new `tools/lkpmic.py` (LK Thumb, base 0x81e00000).
- **Other new tools:** `custled.py` (the cust LED table), `mtcdec.py` (the obfuscated `thermal.conf`), `dspage.sh`
  (fetches one datasheet page image).
- **Y2Linux:** read at `upstream/main` b4ce22aa (2 Dec 2026), read-only.

### MT6323 vs MT6323L, and the ID register
- **Two packages:**
  - The L part is the MT8127 tablet variant: VFBGA-158, 7.6 mm, 24 LDOs [ds p.5–6].
  - The MT6323 is VFBGA-145, 5.8 mm, 23 LDOs [brief p.3, Fig 1-1].
  - **Ball numbers in the L datasheet do not apply to the Y2.** Use the brief's Table 1-1.
- **Same register map:**
  - Every stock accessor address matches the L register tables: CHR_CON*, ISINK 0x330–0x356, AUXADC 0x714–0x77E,
    RTC 0x8000–0x803E. The register map is the same.
  - **The L datasheet does not document the ID register.** The TOP block (0x0100–0x0130) is missing from the register
    summary [ds p.57].
  - Stock `upmu_get_cid` reads 0x0100[15:0] [stock-code]. Y2Linux reads 0x2023, the vendor BSP's ">= E2" branch
    (`pmic-lowpower-policy.h`) [repo].
- **Two channel numberings:** the datasheet numbers AUXADC channels 0 BATSNS, 1 ISENSE, 2 VCDT, 3 BATON, 4 THR_SENSE1,
  5 ACCDET, 7 GPS [ds p.45–46]. Stock and Y2Linux use the AP request bit numbers in 0x076E instead:
  - 7 BATSNS, 6 ISENSE, 5 BATON1, 4 VCDT, 3 THR_SENSE1;
  - 0 BATON2, 2 THR_SENSE2, 1 CH6, 8 CH5/ACCDET.

## Table

| Feature | Datasheet ref | Wired? (evidence) | Stock uses? | Y2Linux uses? | What it could give | Confidence |
|---|---|---|---|---|---|---|
| **ISINK current step** (4–24 mA, 6 steps) and **current-double** (8–48 mA) | Table 2-7 p.25; ISINKx_CON2 0x334/0x33C/0x344/0x34C [14:12]; ISINK_ANA0 0x350 [11:8] double_en p.105 | **WIRED**: Y2Linux captures `enable=00ff pwm=1f00 current=5000` (150×) [repo] | **Stock kernel** `mt_brightness_set_pmic`: **staged** 4/8/12/16 mA sinks, **40 mA total at max**, 128 levels, double off [stock-code c0563ae8–c0563c1c]. **Stock LK**: all four at step 5 (24 mA) **plus ISINK0 double_en=1** (LK 0x81e11414), 108-level (current, duty) table (duty @0x81e2c2b8, current @0x81e2c640) [stock-code] | **Duty only.** Inherits LK's step 5 (24 mA), never changes it. The probe checks the step bits but not 0x350 double. Firewall admits only 0x330/0x338/0x340/0x348 mask 0x1F00 and 0x356 [3:0] (`policy.h`) [repo] | Max backlight is 96 mA (4×24), or **120 mA if ISINK0 double is still set**, against stock Android's 40 mA. Reborn's 80 % default is 78–98 mA, about 0.3–0.37 W at 3.8 V, or about 6 %/h of a 1300 mAh pack [inf]. Using current with duty (LK's own table) gives: lower peak current, better LED efficacy, a 6× darker floor (0.25 mA/sink against 1.5 mA at Reborn's 5 %), and one sink no longer at 2× the others | ds + stock-code + repo; double still set at runtime [inf] |
| ISINK PWM frequency and duty | ISINKx_CON1 0x332… FSEL p.95 ("Backlight" column: 2 = 20 kHz with the 2 MHz clock; "Indicator": 0 = 1 kHz with 32 kHz); duty (N+1)/32 at 0x330 [12:8]; 3.2.5.2 p.42 | WIRED | LK and stock kernel both set CK_SEL=1 (0x126 [13:10]) and FSEL=2, about **20.8 kHz** [stock-code] | Inherits it: duty 1..32/32 [repo] | **No visible PWM flicker.** DC dimming is not needed for flicker. The 96–120 mA steps on VBAT at 20.8 kHz are just above the audio band (whether they couple into audio is untested) [inf] | stock-code; FSEL value at runtime unread |
| ISINK breath mode (Trf 0.12–3.1 s, Ton 0.12–3.1 s, Toff 0.25–6.2 s) and register (DC) mode | ISINKx_CON3 0x336… p.96–97; MODE 0x330 [3:2] (00 PWM, 01 breath, 1x register) | WIRED (same sinks) | `mt_led_blink_pmic` exists (generic NLED), not used for LCD [stock-code] | No | A CPU-free fade or pulse on the backlight, such as a charging pulse while dark. Cosmetic | ds + stock-code |
| ISINK soft start, phase delay, chop clock | 0x334 [2:0]; ISINK_PHASE 0x354; 0x356 [7:4] p.105–106 | WIRED | LK: phase delay on all, chop on, soft start off [stock-code] | Inherited (0x356=0x00FF) [repo] | Nothing new | ds |
| **Free ISINK for a status LED** | 4 sinks [ds p.5] | **ABSENT as a free channel.** Cust LED table @0xc0a00f38: red/green/blue/keyboard/button = NONE; `lcd-backlight` = PMIC, data 0 = LCD_ISINK, all four ganged [stock-code `custled.py`]. LK drives all four [stock-code] | All four for the LCD | Requires all four active (`backlight.c` probe) [repo] | None, unless 0x352 shows a sink with no LED (see on-player checks) | stock-code |
| KPLED / flash LED driver | Mentioned in 3.2.5 and the PWM formulas p.41–42 | **ABSENT**: no KP or flash fields among the 1415 stock MT6323 accessors [stock-code] | — | — | — | stock-code |
| **BATON / NTC** network | Fig 3-3 p.32 (BATON interface, RNTC, AUXADC_VREF18); CHR_CON7 0x00E p.66 (bit12 RGS_BATON_UNDET, bit2 TDET_EN, bit1 **RG_BATON_HT_EN** "battery-on HW high temperature", bit0 BATON_EN); [6:4] BATON_HT_TRIM and [7] TRIM_SET appear only in stock accessors (undocumented); design notice "Note 2" | **LIKELY a fixed resistor, not an NTC.** 150 Y2Linux samples read raw **10386–10390**, a 4 LSB (0.22 mV) spread, over 14 Sep–8 Oct, charging and idle, with PMIC die 33–50 °C [repo]. With the reference network (16.9 kΩ up to 1.8 V, 27 kΩ down: MT6582_MB "option 1"; stock `BattVoltToTemp` constants 0x4204/0x6978/0x708 [stock-code]), 570.6 mV means **11.06 kΩ**, which a 10 kΩ B3380 NTC reads at about 22.5 °C. But an NTC there moves about −10.7 mV/K (about −190 LSB/K), so 4 LSB over weeks is about 0.02 K [inf] | **Presence only**: `charging_get_battery_status` sets TDET_EN=1 and BATON_EN=1. `charging_hw_init` **clears BATON_HT_EN**. Public temperature is the constant 25 (`force_get_tbat`, `battery_meter_get_battery_temperature` return 0x19). `BattVoltToTemp`/`BattThermistorConverTemp` have **no callers**. Ch5 is read only through `bm_func[7]` [stock-code]. `thermal.conf` binds `mtktsbattery` to a 60 °C sysrst fed by that constant [stock-code `mtcdec.py`] | Raw ch5 only. Expects 0x00E == 0x0005 (HT off), presence every cycle [repo] | **No cell temperature can be sensed or protected on this board as wired**, by hardware or software. BATON_HT would never trip on a fixed voltage. Cell protection needs a real NTC (hardware change) | ds + stock-code + repo; "fixed resistor" [inf] |
| Charger CV setpoint | CHR_CON3 0x006 [4:0] p.64–65: 3.775–4.325 V (e.g. 23 = 4.000 V, 25 = 4.100 V, 30 = 4.175 V); note "for FT trimming, not customer fine-tuning" | WIRED | Via a CV table [stock-code `charging_set_cv_voltage`] | Fixed 30 (4.175 V) with software termination (`charger-policy.h`) [repo] | **A "battery care" limit** (4.00–4.10 V, about 75–90 %) for a player that often sits on USB. Neither repo has one (grep for charge limit / charge_control: none) | ds + repo |
| Charger watchdog | CHR_CON13 0x01A p.67 (TD 4 s…3000 s), CON15 0x01E; 3.2.11.2 p.51 | WIRED | TD=0 (4 s), petted [stock-code] | Same, petted every cycle [repo] | Nothing new | ds |
| Precharge and dead-battery timers | 3.2.2.1.2–3 p.33–34: trickle 70 mA below 2.2 V; T1 5 min (below 2.7 V); T2 35 min (2.7–3.3 V); UVLO watchdog 3000 s (CON13 note) | WIRED (autonomous) | Hardware | Hardware | Fixed in hardware; nothing to enable | ds |
| **Charger thermal regulation** | Not present. Only THR_H at 125 °C (or 105), THR_L at 110/80 °C [3.2.11.1 p.48], and **150 °C HW power-down** (STRUP_CON0 0x03C bit5) [3.2.1 p.31]. The design notice says 125 °C disables only SPK/VIBR. **The pass element is external**: VDRV ball M13 [brief], "BJT+N-MOSFET" [design notice] | — | THR_HWPDN_EN=1; THR_H/L interrupts disabled (`cust_pmic_interrupt_en_setting`) [stock-code] | Expects 0x03C == 0x0020; software die ladder in `charge-limits.h` [repo] | **There is no hardware current foldback.** The die sensor (THR_SENSE1) is beside the external pass transistor, not on it, so it is a lagging proxy [inf] | ds |
| Input and battery OVP thresholds | CHR_CON1 0x002 VCDT_HV_VTH p.63 (4.2–4.6 V in 50 mV steps, 6–7.5 V in 0.5 V steps, 8.5–10.5 V); VCDT_LV_VTH [3:0]; CHR_CON6 0x00C VBAT_OV 4.2/4.3/4.4/4.45/3.8 V p.66; RG_OVP_TRIM 0x034 [3:0] (stock accessor, undocumented) | WIRED | HV 0xB (7.0 V); VBAT_OV 4.3 V [stock-code] | Same, verified each cycle [repo] | Nothing beyond the known 6.5 V software stop | ds |
| Pre-charge indicator (CHRIND) | CHR_CON22 0x02C [7:6] p.70 | UNKNOWN pin (none listed in the brief) | No | No | — | ds |
| **LBAT hardware low/high-battery detector** | AUXADC_CON3–8 0x746–0x752 (VOLT_MIN/MAX [11:0], EN, IRQ_EN, debounce, period DET_PRD 20 bits), 0x728 OUT_LBAT; interrupts BAT_L/BAT_H 0x160 bits 2/3 [Table 3-6 p.50; 3.2.11.1 group 4 p.48; 0x74E p.153] | WIRED (internal, on VBAT) | **Never armed**: no callers of `upmu_set_rg_lbat_volt_min`/`en_min`; handlers only disable it; init enables BAT_L INT, then the cust setting clears it [stock-code] | No (`roadmap-gap-audit.md:7680` lists "BAT_L interrupt instead of timer wakes" as a GAP) [repo] | A low-battery wake without the 30-min maintenance wake. **Caveat:** stock and Y2Linux suspend set VREF18_ENB=1 (AUXADC reference off), so LBAT probably cannot sample in sleep unless the reference stays on; AUXADC active current is up to 2 mA [Table 3-3 p.46] | ds + stock-code; works in sleep [inf/UNKNOWN] |
| **AUXADC ch7 "GPS" (external pin AUXADC_AUXIN_GPS, ball B1)** | Ch table p.46 (0–1.8 V); out 0x72C–0x730 (GPS path), 0x732/0x734 (MD path); requests 0x76C/0x76A; trim 0x762/0x764 | **UNKNOWN.** The ball exists [brief]. Stock `mtktsxtal_get_temp` (0xc056f04c) reads it through the MD path and converts with `TSX_U2T` (a 26 MHz TSX thermistor) [stock-code], but `thermal.conf` never binds `mtktsxtal` [stock-code] | Code present, not in the policy | No (`mt6323-adc.c` exposes 3, 5, 6, 7 only) [repo] | If a TSX thermistor is wired, a **board/crystal temperature** closer to ambient than the PMIC die | stock-code |
| AUXADC BATON2 (0x720), THR_SENSE2 (0x71E), CH6 (0x72A), INT (0x736) | Internal | Internal | `PMIC_IMM_GetOneChannelValue` supports them; only ch1 (buck current) is called [stock-code] | No | Little | stock-code |
| PWRKEY long-press reset | TOP_RST_MISC 0x011A p.77 (bit6 PWRKEY_RST_EN, bit5 HOMEKEY_RST_EN, [9:8] TD 8/11/14/5 s, reset 0x0011 = disabled); app note 4.1 p.174 | WIRED | Preloader enables it at 11 s; the stock kernel **clears** both enables (`long_press_reboot_function_setting` 0xc050f0f0) [stock-code] | Keeps the preloader's 11 s; clears bit6 only at shutdown (F57) [repo] | Nothing new | ds + repo |
| **HOMEKEY = FCHR_ENB** | Ball M1 [brief]; STRUP_CON3 0x040 bit2 FCHR_PU_EN, bit1 KEYDET; FCHRKEY interrupt 0x166 bit1; CHRSTATUS 0x142 bit2 FCHRKEY_DEB; design notice: floating means "charger auto-on 32 s at 450 mA", or a key or test point | **LIKELY not a user key.** Stock enables the internal pull-up and the IRQ, but `kpd_pmic_rstkey_hal` is an **empty stub**, so no keycode [stock-code]. All Y2 buttons are accounted for elsewhere | Pull-up and IRQ only | DT `mt6323-keys` has `power` only [repo] | None, unless 0x142 bit2 toggles on a press | stock-code |
| LDO low-power (LP_SEL) and SRCLKEN HW control | LDO *_LP_SEL bit0, *_ON_CTRL; TOP_CKCON 0x120 SRCLKEN_HW_MODE/OSC_HW_MODE; 3.2.4 | WIRED | `PMIC_INIT_SETTING_V1` sets them [stock-code] | Replicated: LP_SEL on VA/VIO28/VUSB/VM/VIO18/VMC/VMCH/VEMC; VPROC 0.85 V sleep; VSYS sleep group; VREF18 off; golden table (`pmic-lowpower-policy.h`, `pmic-sleep-policy.h`, `pmic-golden-policy.h`) [repo] | Nothing new. Remaining stock hooks (VEMC off, AUXADC HW mode) are already Y2Linux decisions | repo |
| VSYS sleep voltage below 2.2 V | VSYS VOSEL_SLEEP 0x248 (stock accessor) | WIRED | Same 2.2 V asleep [stock-code] | Same; 0x244–0x24A deliberately unwritable [repo] | Lower LDO headroom loss for VM/VIO18 in sleep. Only fractions of a mW; risks VIO18 regulation | inf |
| LDO and buck OC / EN status and OC interrupts | 0x138/0x13A EN_STATUS, 0x13C/0x13E OC_STATUS (stock accessors); LDO_OC IRQ 0x166 bit0, VPROC/VSYS/VPA OC bits 5–7 [Table 3-6] | WIRED | Interrupts disabled [stock-code] | No | Read-only diagnostics: a shorted SD card (VMCH) or a VGP2 fault shows in power_status. Small | stock-code |
| THR_H/THR_L interrupts, threshold select | STRUP_CON0 0x03C [6:1] (THR_TEMP_SEL, STRUP_THR_SEL, THRDET_SEL); 3.2.11.1 p.48 | WIRED | Disabled | Polls the die every second | 125/105 °C is far above the 50 °C+ software ladder. Low value | ds |
| UVLO low threshold | CHR_CON16 0x020 [1:0] 2.9/2.75/2.6/2.5 V p.68 | WIRED | Default 2.75 V | Reads it (power_status) [repo] | 2.9 V as a hardware backstop. Marginal | ds |
| Internal class-AB/D speaker amp (0.7 W) | 3.2.7 p.44–45; SPK_CON* 0x052–0x06A | **LIKELY ABSENT**: the speaker is on AW87559. `upmu_set_spk_en_l`/`spkmode_l` have no callers; `Sound_Speaker_Turnon` calls `aw87559_on` [stock-code] | Init boilerplate only (thermal shutdown, intg reset) | No | — | stock-code |
| Internal audio codec (HP/receiver/uplink), ACCDET | 3.2.6 p.42–44 | LIKELY ABSENT for the DAC path (CS43131 drives the jack). **The uplink (ADC) is wired to the built-in mic** (correction 2026-12-13, Classy #233 [comm]; AS A2): AU_VIN0 with MICBIAS (`AUDTOP_CON8` bit 3) [lab, 2026-12-13]. A headset mic on MICBIAS1/ACCDET is unknown (HW-FINDINGS, re-graded 2026-12-14). ACCDET is already known | Clocks only (`AudDrv_probe` 0x700–0x70C, `rg_clksq_en_aud`) [stock-code] | Clock gating only (`pmic-sleep-policy.h`) [repo] | — | stock-code |
| **RTC repeat calibration** RTC_CALI | 0x803A [6:0] p.170–171: ±0.244 ms/s, 3.81 µs average step (about 0.12 ppm), two's complement; RTC_DIFF 0x8038 one-time | WIRED (the RTC runs) | **No writes** to 0x8038/0x803A (writes go only to 0x8000–0x8036/0x803C/0x803E) [stock-code] | No (upstream rtc-mt6397; NTP-to-RTC sync exists) [repo] | Offline drift trim: crystal ±20 ppm is about ±1.7 s/day. Calibrate from two NTP syncs | ds |
| FQMTR frequency meter | TOP 0x108 bit5 PDN, 0x114 bit8 RST, FQMTR_* (stock accessors); "turn on AUD 26M before 32k is measured" [3.2.15.4 p.56] | Internal | No callers [stock-code] | No | Measures 32 kHz against 26 MHz for the RTC_CALI above. Only as good as the 26 MHz crystal | stock-code |
| RTC LPD (32 kHz stop detect), BBPU_2SEC battery-reinsert | RTC_CON 0x803E bits 2/3/15 p.171; 0x803A [12:8] p.170 | WIRED | LP IRQ is set by `hal_rtc_set_lp_irq` [stock-code] | Firewall admits 0x8004 LP IRQ enable [repo] | Low (the pack is internal) | ds |
| RTC_GPIO / 32 kHz export (F32KOB, COREDETB), clock buffers RTC_32K1V8 / RTC_32K2V8 | RTC_CON 0x803E, Fig 2–3 p.171–172; brief D5/C4 | WIRED (connectivity needs 32 kHz) | `rtc_gpio_enable_32k` for WMT [stock-code] | Left as LK set it | — | ds |
| PMIC pad "GPIO" list | 3.2.14 p.55 | No GPIO data registers among the stock accessors | — | — | No usable GPIOs | stock-code |
| SIM level shifters, VSIM1/2, VPA buck, EXT_PMIC_EN, camera LDOs | 3.2.12, 3.2.3, Fig 4-2 | ABSENT/unused (no modem, SIM or camera) | Off | Off (`Y2-PLATFORM-V1-SUSPEND-POWER-OPTIMIZATION.md:88`) [repo] | — | repo |
| VIBR LDO | 0x542/0x544; 1.2–3.3 V | WIRED | `vibr_power_set` | Yes, ≤2.8 V, thermal shutdown set [repo] | Nothing new | repo |
| Charger debug flags, CSDAC readback | CHR_CON10/11 0x014/0x016 PCHR_FLAG_SEL/OUT; 0x010 CSDAC_DATA (stock accessors, undocumented) | Internal | No | No | Read-only charger state machine telemetry. Low | stock-code |

## Top candidates (unused by stock and Y2Linux, or used differently; wired or likely)

1. **Backlight current ceiling and current×duty dimming.** Y2Linux kernel `backlight.c` plus `policy.h`, about
   60–100 lines. The host must admit ISINKx_CON2 [14:12] (0x334/0x33C/0x344/0x34C) and clear 0x350 [11:8].
   Optionally a Reborn "max brightness" setting.
   - **Evidence:** Y2Linux keeps LK's 24 mA per sink (inherited `current=5000`) and dims by duty only. LK also sets
     ISINK0 double_en=1 (LK 0x81e11414), so ISINK0 is probably at 48 mA while the other three run at 24 mA.
   - **Compared with stock:** stock Android's kernel never goes past 40 mA in total (4/8/12/16 mA staged, double off,
     `mt_brightness_set_pmic`).
   - **Gain:**
     - about half the backlight power at the same slider position, if capped at stock's 40 mA;
     - a much darker minimum;
     - no sink driven at 2× the others.
   - **Reuse:** LK's own 108-entry (current, duty) table can be reused as is: duty @0x81e2c2b8, current @0x81e2c640 in
     3.2.8-fm `lk.bin`.
2. **"Battery care" charge limit** through the CV options (4.00/4.10 V) or an earlier software termination. In
   Y2Linux `charger-policy.h` the expected CV of 30 becomes a choice, plus a sysfs knob, plus a Reborn toggle. Small:
   about 40 lines kernel, about 30 lines UI.
3. **LBAT low-battery interrupt** (0x746–0x752, BAT_L 0x160 bit2), awake first. In suspend it depends on keeping
   VREF18 on, so measure that cost. Y2Linux kernel, 50–80 lines. Already named as a gap in Y2Linux's roadmap. The
   datasheet gives the registers; stock never armed it.
4. **AUXADC ch7 (AUXIN_GPS / TSX thermistor) as a board temperature**, only if the on-player read shows a live,
   plausible voltage. Y2Linux `mt6323-adc.c`, add a channel (about 30 lines; needs the GPS/MD request bits in the
   firewall).
5. **Read-only PMIC diagnostics:** EN_STATUS and OC_STATUS (0x138–0x13E) plus PCHR flags in
   `/sys/firmware/y2_pmic/power_status`. Y2Linux, about 15 lines.
6. **RTC_CALI drift trim** from successive NTP syncs (optionally FQMTR). Y2Linux RTC patch plus a userspace helper,
   about 60 lines. Low priority.

**Not a candidate: hardware battery-temperature protection.** BATON reads a fixed ~11 kΩ-equivalent network (inferred),
so it is impossible on this board without a pack NTC.

## On-player checks

### Read-only first
```sh
# PMIC regmap through debugfs (CONFIG_DEBUG_FS=y in production.config; RTC_IRQ_STA 0x8002 is excluded)
mountpoint -q /sys/kernel/debug || mount -t debugfs none /sys/kernel/debug
R=$(ls -d /sys/kernel/debug/regmap/*pwrap* | head -1); echo "$R"
# 1. Backlight: double-current bits (0x350), FSEL (0x332...), clock select (0x126), sink status (0x352),
#    phase (0x354), enables (0x356). Take one reading at full brightness and one at 5%.
grep -E '^(0330|0332|0334|0338|033a|033c|0340|0342|0344|0348|034a|034c|0350|0352|0354|0356|0126|010e|0108):' "$R/registers"
#    0x350 bit11 = 1 means ISINK0 is at 48 mA. 0x332 = 0002 with 0x126 bits13:10 = 1111 means about 20.8 kHz.
#    0x352 bits3:0 (NI_ISINKx_STATUS): one sink different from the others hints at an unconnected sink.
# 2. FCHR_ENB (HOMEKEY): read, then hold each physical button and read again. bit2 = FCHRKEY_DEB, bit1 = PWRKEY_DEB.
cat /sys/firmware/y2_pmic/power_status
# 3. Rail enable/OC status, charger flags, CSDAC
grep -E '^(0010|0014|0016|0138|013a|013c|013e|0140|0142):' "$R/registers"
# 4. LBAT: confirm unarmed (EN bits 13 of 0x74c/0x74e = 0); AUXADC ch7 stale results (GPS/MD paths)
grep -E '^(0728|072c|072e|0730|0732|0734|0746|0748|074a|074c|074e|0750|0752|0768|0778):' "$R/registers"
# 5. RTC calibration state
grep -E '^(8026|8038|803a|803e):' "$R/registers"
# 6. BATON vs temperature: 30 samples cold (case at room temperature for 1 h, unplugged), then 30 warm
#    (after 1 h charging). An NTC moves about 190 LSB/K; a fixed resistor stays within a few LSB.
D=$(grep -l mt6323-auxadc /sys/bus/iio/devices/iio:device*/name | xargs dirname)
for i in $(seq 30); do echo "$(cat $D/in_voltage5_raw) $(cat $D/in_temp3_input 2>/dev/null)"; sleep 1; done
```

### Write tests (owner consent; need a debug build that widens `policy.h`)
- **ISINK current at fixed luminance:** compare step 5 at duty 8/32 with step 1 (8 mA) at duty 24/32 by eye or with a
  phone-camera luminance reading. Compare battery-voltage slope (or ISENSE drop while charging) at stock's 40 mA
  equivalent against the current 96 mA.
- **LBAT, awake:** set VOLT_MIN just above the present VBAT code, enable MIN and IRQ_EN_MIN, BAT_L INT. Expect an IRQ
  on 0x172 bit2. Then repeat across one suspend with VREF18 kept on.
- **AUXADC ch7:** set 0x10A bit14 (CLKSQ_EN_AUX_MD_SET), clear 0x778 bit15 (VREF18_ENB_MD), pulse 0x76A bit15
  (MD_RQST), poll 0x734 bit15, read 0x732. Undo in reverse order. That is the exact `mtktsxtal_get_temp` sequence.

## Dead ends
- **KPLED / flash driver:** not present in the MT6323 register set.
- **Spare ISINK for a status LED:** all four sinks drive the LCD in stock (cust LED table, LK).
- **Internal speaker amp, HP/receiver outputs:** the board uses AW87559 and CS43131. (Corrected 2026-12-13: this
  line also listed mic/uplink. The uplink carries the built-in mic, see AS A2.)
- **BATON_HT hardware hot cutoff:** useless on a fixed BATON voltage; stock disables it.
- **Charger thermal foldback:** none in silicon. 125 °C THR_H only gates SPK/VIBR; 150 °C is the hardware power-down.
- **Charger precharge, timers and watchdog:** autonomous or already used.
- **OVP thresholds:** already set and verified by both. RG_OVP_TRIM is an undocumented trim; leave it.
- **PWM flicker:** the inherited ISINK PWM is about 20.8 kHz.
- **Long-press reset:** Y2Linux already keeps it (11 s from the preloader). FCHR/HOMEKEY combos need a key that isn't
  there.
- **LP_SEL / SRCLKEN / VPROC and VSYS sleep:** Y2Linux already matches the stock golden table.
- **VSYS sleep voltage under 2.2 V:** sub-mW gain, VIO18 headroom risk.
- **SIM level shifters, VSIM, VPA, EXT_PMIC_EN, camera LDOs, PMIC pad GPIOs:** no board use.
- **CHRIND pre-charge indicator:** no documented pin; the sinks are the backlight.
- **UVLO 2.9 V, THR_H/L interrupts, VBATON_UNDET/BVALID/OV interrupts:** marginal over Y2Linux's polling.
- **BBPU_2SEC battery-reinsert power-down:** internal pack.
