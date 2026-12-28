# Built-in microphone

<!-- knowledge-base-scope: retained-research-/-scoped-evidence -->

The Y2 has a built-in microphone. Our stock hardware notes said it didn't: the stock firmware never opens it at boot,
only when an app records. Classy's voice search (pull request 233 in ClassyPlayer/Classy, release `20261213-beta`)
records from it on a Y2 with plain Android `AudioRecord(MIC, 16 kHz, mono)`. It measured 5–30 of 32768 in a quiet
room and above 1000 for speech.

## What Linux offers

| | |
|---|---|
| ALSA device | card `Y2Audio`, PCM 3, "Y2 Mic Capture" (`hw:0,3`) |
| Format | S16_LE, mono, 8000, 16000, 32000 or 48000 Hz |
| Control | "Mic Capture Volume", 0..5 = −6..+24 dB in 6 dB steps, default 5 (+24 dB) |
| Shared | FM capture (`hw:0,2`) uses the same IRQ: opening one while the other is open gives `EBUSY` |

Example: `arecord -D hw:0,3 -f S16_LE -r 16000 -c 1 -d 5 /tmp/mic.wav`.

The microphone is powered only while a capture stream runs (DAPM). Nothing is written to the PMIC at boot or when the
gain changes on an idle microphone.

## Signal path

```
mic capsule -> MT6323 AU_VIN0 (main-mic input, MICBIAS) -> PGA -> ADC -> ABB_AFE uplink
  -> AUD_CLK / AUD_MISO / AUD_MOSI (GPIO 26-28, mode 1, set by LK)
  -> MT6582 AFE ADDA UL -> I03/I04 -> O09/O10 -> VUL (memif 2, mono = O09) -> DMA
```

- `kernel/audio/y2-mt6323-mic.c`: the MT6323 half, an ASoC codec component. It is an MFD child of the PMIC
  (`innioasis,y2-mt6323-mic`, cell in `kernel/patches/0024-mt6323-power-children.patch`).
- `kernel/audio/mt6582-afe.c`: the SoC half, the "MIC" capture DAI on VUL.
- `kernel/audio/y2-cs43131.c`: link 3 joins them, when the `sound` node has `audio-mic`.
- `kernel/platform/policy.h`: the PMIC fields the codec may write. `kernel/platform/pwrap.c` lets it read 0x4000–0x402E
  and keeps that block out of regmap debugfs dumps, because the block is clocked only while the microphone runs.

## Register sequences

From the GPL-2.0 MT8127 driver, which pairs the MT8127 with the same MT6323 PMIC. Its AFE tables match the MT6582 ones
Y2Linux already uses (DL1 route bits 5|22 in CONN0, FM route bits 16|22 in CONN2, AWB on DAC_CON0 bit 6).

**MT6323, power-up** (`TurnOnADcPowerACC` for ADC1, main mic):

1. Clocks: `0x102` bit 0 (`rg_clksq_en_aud`) on, `0x108` bit 8 (AUD 26 MHz power-down) clear. The bits found are
   given back at power-down. On a Y2 at idle, bit 0 is already 1 and bit 8 is 1.
2. Uplink: `0x4028` = `0x342F` (up to 32 kHz) or `0x3C2F` (48 kHz). `0x4002` bit 4 set for 48 kHz. `0x4016` bit 8 = not
   bit 0 (the top-control trigger). `0x4000` bit 1 (uplink on).
3. Gain: `0x700` bits 6:4 and `0x702` bits 10:8, the same index.
4. References: `0x700` bits 14:7 = `0x7800`, `0x704` bits 7:0 = `0xF0`, `0x706` bit 8 clear.
5. Input: `0x700` bits 3:0 = 0 (main mic). MICBIAS: `0x710` bit 3.
6. ADC and PGA: `0x700` bits 8:7, then `0x704` bits 1:0.

**MT6323, power-down**: ADC/PGA off, references to `0x6000` / `0xC0`, input switches open (`0x700` mux 3, `0x702` mux 2),
MICBIAS off, uplink off, then the clock bits as found. The sleep golden check (`0x700` & `0x1980` = 0) holds afterwards.

**MT6582 AFE** (`SetI2SAdcIn`, `SetI2SAdcEnable`, `mt_soc_pcm_capture.c`):

- prepare (every start of a capture, so it also holds after a system sleep): `AUDIO_TOP_CON0` bit 24 clear (ADC clock; LK already leaves it clear, it is never set). `AFE_ADDA_TOP_CON0`
  bit 0 clear (internal ADC). `AFE_ADDA_UL_SRC_CON0` bits 20:17 = voice mode (8k 0, 16k 1, 32k 2, 48k 3, twice).
  `AFE_ADDA_NEWIF_CFG0` = `0x03F87201`. `AFE_ADDA_NEWIF_CFG1` bits 11:10 = 1, or 3 at 48 kHz. `AFE_CONN3` bits 0 and 3
  (I03→O09, I04→O10). VUL base/end. `AFE_DAC_CON1` bits 19:16 = rate code (8k 0, 16k 4, 32k 8, 48k 10), bit 27 = mono.
- trigger: IRQ2 count and rate, `AFE_ADDA_UL_SRC_CON0` bit 0, `AFE_ADDA_UL_DL_CON0` bit 0, `AFE_DAC_CON0` bit 3 (VUL),
  IRQ2 on. Stop and runtime suspend undo it.

## Lab evidence (2026-12-13)

A lab module (`tools/development/mic-lab/`) wrote these registers directly, on one Y2 running the 9.3.39 test kernel.
It was loaded with `insmod`; nothing was flashed. Each capture restored every register it touched and checked them;
a register dump before and after the sweep differed only in the read-only DMA position.

| Capture (16 kHz) | Left channel | Right channel |
|---|---|---|
| quiet, input 0, no MICBIAS | pinned at +30719 | flat −115 |
| quiet, input 0, MICBIAS, +12 dB | DC −96; 20 ms RMS median 4, max 6 | flat −115 |
| quiet, input 1 or 4, either bias | flat −77 | flat −132 |
| speech at 20–30 cm, input 0, MICBIAS, +0 dB | frame RMS p90 24, peak 112 | flat |
| same, +12 dB | frame RMS p90 136, peak 508 | flat |
| same, +24 dB | frame RMS p90 398, peak 1650 | flat |

So: an electret capsule on input 0 that needs MICBIAS. Inputs 1 and 4 are not connected, and the right channel carries
nothing. +24 dB leaves about 26 dB of headroom for loud speech and gives about 28 dB from room noise to speech.
There is a small DC offset (about −96, 0.3 %). The donor sets no uplink high-pass filter, so software removes it.
Mono capture worked at 8, 16, 32 and 48 kHz, each holding exactly rate × time samples.

## Donor provenance

`github.com/bq/aquaris-M10`, branch `aquaris-M10_3.x`, commit `ab0f5a519edaf314e9b537e448838ec9a4a9a3c8`. The files
last changed in `d4cdc86605b5141adbab6339940c3a84b510d3f9`. Path `sound/soc/mediatek/mt8127/`, GPL-2.0-only,
© 2017 MediaTek Inc. Nothing was copied; the Y2Linux code follows these sequences and register meanings:

| File | SHA-256 | Used for |
|---|---|---|
| `mt_soc_codec_63xx.c` | `d21a8b8bff8568e137fb0335ea75af42b823ed6d11238c288557add184761039` | `TurnOnADcPowerACC`, `SetMicPGAGain`, `Topck_Enable`, `TopCtlChangeTrigger` |
| `mt_soc_codec_63xx.h` | `f9c1640ed9995e2d0652020260ed283fe721576cd7a4364aa74d84f568c44784` | PMIC register addresses |
| `mt_soc_afe_control.c` | `18ddf76d6d0799242fc24d75f99778bef9677e1f91d93cf3b3d86ab4a28c64d6` | `SetI2SAdcIn`, `SetI2SAdcEnable` |
| `mt_soc_afe_clk.c` | `b49c1beac41c7b41b414716dbfe1bd319a6f1685977d6fc4c6656506c749ab0e` | `mt_afe_ana_clk_on` |
| `mt_soc_pcm_capture.c` | `2f167014a09f21fba3581dacc675da7c197a7fd73b6769e862178c626d278add` | VUL setup order |
| `mt_soc_afe_connection.c` | `ed5dd5938e6193a84a11aed704c616c4b334b1fbb36497ee805bb1a233483130` | I03/I04 → O09/O10 bits |

## Checked on a player (2026-12-13)

A later-revision Y2 running the 9.3.65 userland with this driver (kernel built from the 9.3.65 tree plus this
commit, device tree with the `audio-mic` nodes added):

- The card registers with the fourth link: `Y2 Mic Capture` is PCM 3 (`hw:0,3`); headphone and speaker playback
  are unchanged.
- `arecord -D hw:0,3 -f S16_LE -r 16000 -c 1` records, 3 s, 8 s and 12 s. Idle noise is RMS about 12, speech RMS
  200 to 900 with peaks to about 5000 of 32768 at the default +24 dB, no clipping. DC offset about -115.
- The first 0.1 s of every capture is a power-up pop (a DC shift and a peak past full scale): a recorder must drop
  about 250 ms before it looks for speech.
- `Mic Capture Volume` (numid 13, 0 to 5) changes the level.
- Opening the FM capture (`hw:0,2`) while the microphone records returns `EBUSY`, as designed.
- After a capture the AFE is runtime-suspended and the PMIC uplink registers are back at their power-off values
  (0x700 = 0x6053 with gain 5, 0x704 = 0x00c0, 0x108 bit 8 set again).
- A capture after a screen-off and wake works.
- The offline recognizer (`tools/asr`, Moonshine tiny English) understood spoken artist and title recorded this
  way: Voice Search in Y2Reborn found and played the song.

## Not checked yet

- A deep system sleep with a capture before and after it. The player refused deep sleep while it was on USB power
  (`refused_charger_active`), so only screen-off was exercised.
- Only one player was measured. Whether the microphone hole or capsule varies between units is unknown.
