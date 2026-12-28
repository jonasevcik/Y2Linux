// SPDX-License-Identifier: GPL-2.0-only
/* Innioasis Y2 built-in microphone: the MT6323 ADC uplink as an ASoC codec.
 * The sequences follow the GPL-2.0 MT8127 + MT6323 codec driver (bq
 * aquaris-M10 sound/soc/mediatek/mt8127/mt_soc_codec_63xx.c, (c) MediaTek
 * 2017: TurnOnADcPowerACC for ADC1, SetMicPGAGain, Topck_Enable,
 * TopCtlChangeTrigger; mt_soc_afe_clk.c mt_afe_ana_clk_on). The board wiring
 * is from a register-level lab capture on a Y2: the main-mic input (mux 0),
 * MICBIAS on (without it the input sits at the rail), signal on the left
 * channel only. See docs/knowledge/microphone.md. The codec's DAC and
 * headphone half is not wired on the Y2 and is never touched here.
 * The SoC half (ADDA uplink, VUL memory interface) is mt6582-afe.c.
 */
#include <linux/mfd/mt6397/core.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/platform_device.h>
#include <linux/regmap.h>
#include <sound/pcm_params.h>
#include <sound/soc.h>
#include <sound/tlv.h>
#include "y2-mt6323-mic.h"

struct y2_mic {
	struct device *dev;
	struct regmap *map;
	struct mutex lock; /* rate, gain and the powered state */
	unsigned rate, gain;
	bool powered, clocked;
	unsigned clksq, pdn; /* the clock bits found at power-up, given back at power-down */
};

/* SetMicPGAGain: the same index on both PGAs. */
static int y2_mic_gain_apply(struct y2_mic *m)
{
	int ret = regmap_update_bits(m->map, MIC_AUDTOP_CON0, 0x0070, m->gain << 4);

	return ret ? ret : regmap_update_bits(m->map, MIC_AUDTOP_CON1, 0x0700, m->gain << 8);
}

/* Uplink rate and the top-control trigger that latches it. Needs the audio clock. */
static int y2_mic_rate_apply(struct y2_mic *m)
{
	unsigned con11;
	int ret = regmap_write(m->map, MIC_ABB_NEWIF_CFG2, y2_mic_newif(m->rate));

	if (!ret)
		ret = regmap_update_bits(m->map, MIC_ABB_AFE_CON1, MIC_ABB_UL_48K,
					 m->rate == 48000 ? MIC_ABB_UL_48K : 0);
	if (!ret)
		ret = regmap_read(m->map, MIC_ABB_AFE_CON11, &con11);
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_ABB_AFE_CON11, MIC_ABB_TOP_TRIGGER,
					 (con11 & 1) ? 0 : MIC_ABB_TOP_TRIGGER);
	return ret;
}

/* TurnOnADcPowerACC(ADC1, false) with the downlink off, then the clocks as
 * found. Every step runs even after a failed one: this is also the unwind. */
static void y2_mic_power_off(struct y2_mic *m)
{
	regmap_update_bits(m->map, MIC_AUDTOP_CON0, 0x0180, 0);
	regmap_update_bits(m->map, MIC_AUDTOP_CON2, 0x0003, 0);
	regmap_update_bits(m->map, MIC_AUDTOP_CON0, 0x7f80, 0x6000);
	regmap_update_bits(m->map, MIC_AUDTOP_CON2, 0x00ff, 0x00c0);
	regmap_update_bits(m->map, MIC_AUDTOP_CON3, 0x0100, 0);
	regmap_update_bits(m->map, MIC_AUDTOP_CON0, 0x000f, 0x0003);
	regmap_update_bits(m->map, MIC_AUDTOP_CON3, 0x0200, 0);
	regmap_update_bits(m->map, MIC_AUDTOP_CON1, 0x00f0, 0x0020);
	regmap_update_bits(m->map, MIC_AUDTOP_CON8, MIC_MICBIAS, 0);
	if (m->clocked)
		regmap_update_bits(m->map, MIC_ABB_AFE_CON0, MIC_ABB_UL_ON, 0);
	m->clocked = false;
	regmap_update_bits(m->map, MIC_TOP_CKPDN1, MIC_AUD26M_PDN, m->pdn);
	regmap_update_bits(m->map, MIC_TOP_CKPDN0, MIC_CLKSQ_AUD, m->clksq);
	m->powered = false;
}

static int y2_mic_power_on(struct y2_mic *m)
{
	unsigned ck0, ck1;
	int ret = regmap_read(m->map, MIC_TOP_CKPDN0, &ck0);

	if (!ret)
		ret = regmap_read(m->map, MIC_TOP_CKPDN1, &ck1);
	if (ret)
		return ret;
	m->clksq = ck0 & MIC_CLKSQ_AUD;
	m->pdn = ck1 & MIC_AUD26M_PDN;
	m->powered = true;
	/* mt_afe_ana_clk_on, Topck_Enable: the ABB_AFE block runs from this clock. */
	ret = regmap_update_bits(m->map, MIC_TOP_CKPDN0, MIC_CLKSQ_AUD, MIC_CLKSQ_AUD);
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_TOP_CKPDN1, MIC_AUD26M_PDN, 0);
	m->clocked = !ret;
	if (!ret)
		ret = y2_mic_rate_apply(m);
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_ABB_AFE_CON0, MIC_ABB_UL_ON, MIC_ABB_UL_ON);
	if (!ret)
		ret = y2_mic_gain_apply(m);
	/* L and R 1.4 V / 2.4 V references, then the main-mic input. */
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_AUDTOP_CON0, 0x7f80, 0x7800);
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_AUDTOP_CON2, 0x00ff, 0x00f0);
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_AUDTOP_CON3, 0x0100, 0);
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_AUDTOP_CON0, 0x000f, 0);
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_AUDTOP_CON8, MIC_MICBIAS, MIC_MICBIAS);
	/* ADC and PGA, left then right, as the donor; the board uses the left. */
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_AUDTOP_CON0, 0x0180, 0x0180);
	if (!ret)
		ret = regmap_update_bits(m->map, MIC_AUDTOP_CON2, 0x0003, 0x0003);
	if (ret)
		y2_mic_power_off(m);
	return ret;
}

static int y2_mic_event(struct snd_soc_dapm_widget *w, struct snd_kcontrol *kcontrol, int event)
{
	struct y2_mic *m = snd_soc_component_get_drvdata(snd_soc_dapm_to_component(w->dapm));
	int ret = 0;

	mutex_lock(&m->lock);
	if (SND_SOC_DAPM_EVENT_ON(event) && !m->powered)
		ret = y2_mic_power_on(m);
	else if (SND_SOC_DAPM_EVENT_OFF(event) && m->powered)
		y2_mic_power_off(m);
	mutex_unlock(&m->lock);
	if (ret)
		dev_err(m->dev, "uplink power-up: %d\n", ret);
	return ret;
}

static int y2_mic_params(struct snd_pcm_substream *substream, struct snd_pcm_hw_params *params,
			 struct snd_soc_dai *dai)
{
	struct y2_mic *m = snd_soc_component_get_drvdata(dai->component);
	unsigned rate = params_rate(params);
	int ret = 0;

	if (rate != 8000 && rate != 16000 && rate != 32000 && rate != 48000)
		return -EINVAL;
	mutex_lock(&m->lock);
	m->rate = rate;
	/* A new rate on a stream DAPM kept powered (hw_params again without a close). */
	if (m->powered && m->clocked)
		ret = y2_mic_rate_apply(m);
	mutex_unlock(&m->lock);
	return ret;
}

static int y2_mic_gain_get(struct snd_kcontrol *kcontrol, struct snd_ctl_elem_value *ucontrol)
{
	struct y2_mic *m = snd_soc_component_get_drvdata(snd_kcontrol_chip(kcontrol));

	mutex_lock(&m->lock);
	ucontrol->value.integer.value[0] = m->gain;
	mutex_unlock(&m->lock);
	return 0;
}

static int y2_mic_gain_put(struct snd_kcontrol *kcontrol, struct snd_ctl_elem_value *ucontrol)
{
	struct y2_mic *m = snd_soc_component_get_drvdata(snd_kcontrol_chip(kcontrol));
	long value = ucontrol->value.integer.value[0];
	unsigned gain;
	int ret = 0, changed;

	if (value < 0 || value > MIC_GAIN_MAX)
		return -EINVAL;
	gain = value;
	mutex_lock(&m->lock);
	changed = m->gain != gain;
	m->gain = gain;
	/* Idle: the next power-up applies it, no PMIC write now. */
	if (changed && m->powered)
		ret = y2_mic_gain_apply(m);
	mutex_unlock(&m->lock);
	return ret ? ret : changed;
}

static const DECLARE_TLV_DB_SCALE(y2_mic_tlv, -600, 600, 0);
static const struct snd_kcontrol_new y2_mic_controls[] = {
	SOC_SINGLE_EXT_TLV("Mic Capture Volume", SND_SOC_NOPM, 0, MIC_GAIN_MAX, 0,
			   y2_mic_gain_get, y2_mic_gain_put, y2_mic_tlv),
};

static const struct snd_soc_dapm_widget y2_mic_widgets[] = {
	SND_SOC_DAPM_MIC("Built-in Mic", NULL),
	SND_SOC_DAPM_ADC_E("Uplink ADC", NULL, SND_SOC_NOPM, 0, 0, y2_mic_event,
			   SND_SOC_DAPM_PRE_PMU | SND_SOC_DAPM_POST_PMD),
	SND_SOC_DAPM_AIF_OUT("AIF Out", "Capture", 0, SND_SOC_NOPM, 0, 0),
};
static const struct snd_soc_dapm_route y2_mic_routes[] = {
	{ "Uplink ADC", NULL, "Built-in Mic" },
	{ "AIF Out", NULL, "Uplink ADC" },
};

static const struct snd_soc_component_driver y2_mic_component = {
	.name = "y2-mt6323-mic",
	.controls = y2_mic_controls, .num_controls = ARRAY_SIZE(y2_mic_controls),
	.dapm_widgets = y2_mic_widgets, .num_dapm_widgets = ARRAY_SIZE(y2_mic_widgets),
	.dapm_routes = y2_mic_routes, .num_dapm_routes = ARRAY_SIZE(y2_mic_routes),
};

static const struct snd_soc_dai_ops y2_mic_dai_ops = { .hw_params = y2_mic_params };
static struct snd_soc_dai_driver y2_mic_dai = {
	.name = "y2-mt6323-mic",
	.capture = { .stream_name = "Capture", .channels_min = 1, .channels_max = 1,
		     .rates = SNDRV_PCM_RATE_8000 | SNDRV_PCM_RATE_16000 |
			      SNDRV_PCM_RATE_32000 | SNDRV_PCM_RATE_48000,
		     .formats = SNDRV_PCM_FMTBIT_S16_LE },
	.ops = &y2_mic_dai_ops,
};

static int y2_mic_probe(struct platform_device *pdev)
{
	struct mt6397_chip *chip = dev_get_drvdata(pdev->dev.parent);
	struct y2_mic *m;
	int ret;

	if (!chip || !chip->regmap)
		return -EPROBE_DEFER;
	m = devm_kzalloc(&pdev->dev, sizeof(*m), GFP_KERNEL);
	if (!m)
		return -ENOMEM;
	ret = devm_mutex_init(&pdev->dev, &m->lock);
	if (ret)
		return ret;
	m->dev = &pdev->dev;
	m->map = chip->regmap;
	m->rate = 16000;
	m->gain = MIC_GAIN_DEFAULT;
	/* No PMIC write at probe: the uplink is touched only while a capture runs. */
	platform_set_drvdata(pdev, m);
	return devm_snd_soc_register_component(&pdev->dev, &y2_mic_component, &y2_mic_dai, 1);
}

static const struct of_device_id y2_mic_match[] = { { .compatible = "innioasis,y2-mt6323-mic" }, {} };
MODULE_DEVICE_TABLE(of, y2_mic_match);
static struct platform_driver y2_mic_driver = {
	.probe = y2_mic_probe,
	.driver = { .name = "y2-mt6323-mic", .of_match_table = y2_mic_match },
};
module_platform_driver(y2_mic_driver);
MODULE_DESCRIPTION("Innioasis Y2 built-in microphone (MT6323 ADC uplink)");
MODULE_LICENSE("GPL");
