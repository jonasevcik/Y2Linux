/* SPDX-License-Identifier: GPL-2.0-only */
/* MT6323 fields of the Y2 built-in microphone uplink. Register meanings from
 * the GPL-2.0 MT8127 + MT6323 codec (bq aquaris-M10 sound/soc/mediatek/mt8127
 * mt_soc_codec_63xx.h and .c, (c) MediaTek 2017); 0x102..0x710 are also
 * named in upstream include/linux/mfd/mt6323/registers.h. kernel/platform/
 * policy.h admits exactly these fields. Pure helpers shared with host tests.
 */
#ifndef Y2_MT6323_MIC_H
#define Y2_MT6323_MIC_H
#define MIC_TOP_CKPDN0 0x0102
#define MIC_CLKSQ_AUD 0x0001	/* rg_clksq_en_aud (mt_afe_ana_clk_on) */
#define MIC_TOP_CKPDN1 0x0108
#define MIC_AUD26M_PDN 0x0100	/* AUD 26 MHz clock power-down (Topck_Enable) */
#define MIC_AUDTOP_CON0 0x0700	/* L: input mux [3:0], PGA gain [6:4], ADC/PGA [8:7], references [14:9] */
#define MIC_AUDTOP_CON1 0x0702	/* R: input mux [7:4], PGA gain [10:8] */
#define MIC_AUDTOP_CON2 0x0704	/* R: ADC/PGA [1:0], references [7:0] */
#define MIC_AUDTOP_CON3 0x0706	/* input switches [9:8] */
#define MIC_AUDTOP_CON8 0x0710
#define MIC_MICBIAS 0x0008
#define MIC_ABB_AFE_CON0 0x4000
#define MIC_ABB_UL_ON 0x0002
#define MIC_ABB_AFE_CON1 0x4002
#define MIC_ABB_UL_48K 0x0010
#define MIC_ABB_AFE_CON11 0x4016
#define MIC_ABB_TOP_TRIGGER 0x0100	/* TopCtlChangeTrigger: bit 8 = !bit 0 */
#define MIC_ABB_NEWIF_CFG2 0x4028
/* PGA gain index: -6, 0, +6, +12, +18, +24 dB (SetMicPGAGain). The Y2 lab
 * capture at +24 dB gave speech peaks near 1650 of 32768 at 20-30 cm and a
 * quiet-room noise of about 4 RMS, so +24 dB is the default. */
#define MIC_GAIN_MAX 5
#define MIC_GAIN_DEFAULT 5
/* ABB_AFE_PMIC_NEWIF_CFG2: up8x rx interface in voice mode, 1 up to 32 kHz, 3 at 48 kHz. */
static inline unsigned y2_mic_newif(unsigned rate)
{
	return 0x302f | (rate == 48000 ? 3U : 1U) << 10;
}
#endif
