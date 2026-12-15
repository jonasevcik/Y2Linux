"""Built-in microphone codec (kernel/audio/y2-mt6323-mic.c) against a PMIC model.

Every access goes through the real pwrap rules: reads only where wrap_readable
allows, writes only inside policy.h's masks and values, as wrap_reg_write checks
them. The ABB_AFE block is only touched while the PMIC audio clock runs. The
start state is the idle state read on a Y2 in the lab (docs/knowledge/microphone.md).
"""
from pathlib import Path
import re
import subprocess
import tempfile
import unittest
from test_audio import function

ROOT = Path(__file__).resolve().parents[1]


def struct(source, name):
    match = re.search(r'^struct ' + name + r' \{\n.*?^\};\n', source, re.M | re.S)
    return match.group(0)


class Microphone(unittest.TestCase):
    def test_uplink_power_sequence_policy_and_gain(self):
        mic = (ROOT / 'kernel/audio/y2-mt6323-mic.c').read_text()
        wrap = (ROOT / 'kernel/platform/pwrap.c').read_text()
        fixture = r'''
#include <assert.h>
#include <stdbool.h>
#include <string.h>
#include "policy.h"
#include "y2-mt6323-mic.h"
#define EINVAL 22
#define EIO 5
#define SND_SOC_DAPM_PRE_PMU 0x1
#define SND_SOC_DAPM_POST_PMU 0x2
#define SND_SOC_DAPM_PRE_PMD 0x4
#define SND_SOC_DAPM_POST_PMD 0x8
#define SND_SOC_DAPM_EVENT_ON(e) ((e) & (SND_SOC_DAPM_PRE_PMU | SND_SOC_DAPM_POST_PMU))
#define SND_SOC_DAPM_EVENT_OFF(e) ((e) & (SND_SOC_DAPM_PRE_PMD | SND_SOC_DAPM_POST_PMD))
#define dev_err(...) ((void)0)
struct device;
struct regmap { int unused; };
struct mutex { int held; };
static void mutex_lock(struct mutex *l) { assert(!l->held); l->held = 1; }
static void mutex_unlock(struct mutex *l) { assert(l->held); l->held = 0; }
'''
        fixture += function(wrap, 'wrap_abb_afe') + function(wrap, 'wrap_readable')
        fixture += struct(mic, 'y2_mic')
        fixture += r'''
struct snd_soc_component { struct y2_mic *m; };
struct snd_soc_dapm_context { struct snd_soc_component *c; };
struct snd_soc_dapm_widget { struct snd_soc_dapm_context *dapm; };
struct snd_kcontrol { struct snd_soc_component *c; };
struct snd_ctl_elem_value { struct { struct { long value[1]; } integer; } value; };
struct snd_pcm_substream { int unused; };
struct snd_pcm_hw_params { unsigned rate; };
struct snd_soc_dai { struct snd_soc_component *component; };
#define params_rate(p) ((p)->rate)
static struct snd_soc_component *snd_soc_dapm_to_component(struct snd_soc_dapm_context *d) { return d->c; }
static struct snd_soc_component *snd_kcontrol_chip(struct snd_kcontrol *k) { return k->c; }
static struct y2_mic *snd_soc_component_get_drvdata(struct snd_soc_component *c) { return c->m; }

/* The PMIC: a register file, the transport checks, a write log and one injectable failure. */
static unsigned pmic[0x8040 / 2], ops, fail, nlog, log_reg[64], log_val[64];
static unsigned *at(unsigned reg) { assert(!(reg & 1) && reg < 0x8040); return &pmic[reg / 2]; }
static bool audio_clock(void) { return (*at(0x102) & 1) && !(*at(0x108) & 0x100); }
static int transport(unsigned reg)
{
	assert(wrap_readable(NULL, reg));
	if (wrap_abb_afe(reg))
		assert(audio_clock()); /* never a gated block */
	return ++ops == fail ? -EIO : 0;
}
static int regmap_read(struct regmap *map, unsigned reg, unsigned *val)
{
	int ret = transport(reg);

	(void)map;
	if (!ret)
		*val = *at(reg);
	return ret;
}
static int regmap_write(struct regmap *map, unsigned reg, unsigned val)
{
	unsigned mask = y2_pmic_write_mask(reg);
	int ret;

	(void)map;
	/* wrap_reg_write: admitted field and value, every other bit unchanged. */
	assert(mask && y2_pmic_value_allowed(reg, val));
	assert(mask == 0xffff || !((*at(reg) ^ val) & ~mask));
	ret = transport(reg);
	if (ret)
		return ret;
	/* Model: the top-control status (ABB_AFE_CON11 bit 0) follows the trigger bit. */
	*at(reg) = reg == 0x4016 ? (val & ~1U) | ((val >> 8) & 1) : val;
	assert(nlog < 64);
	log_reg[nlog] = reg;
	log_val[nlog++] = val;
	return 0;
}
static int regmap_update_bits(struct regmap *map, unsigned reg, unsigned mask, unsigned val)
{
	unsigned old, now;
	int ret = regmap_read(map, reg, &old);

	if (ret)
		return ret;
	now = (old & ~mask) | (val & mask);
	return now == old ? 0 : regmap_write(map, reg, now);
}
'''
        fixture += ''.join(function(mic, n) for n in (
            'y2_mic_gain_apply', 'y2_mic_rate_apply', 'y2_mic_power_off', 'y2_mic_power_on',
            'y2_mic_event', 'y2_mic_params', 'y2_mic_gain_get', 'y2_mic_gain_put'))
        fixture += r'''
/* Idle, as read on a Y2 (lab dump); ABB_AFE unknown while gated, zero here. */
static void idle(unsigned ck0)
{
	memset(pmic, 0, sizeof(pmic));
	*at(0x102) = ck0; *at(0x108) = 0x03bf; *at(0x700) = 0x6010; *at(0x702) = 0x0100;
	*at(0x704) = 0x00c0; *at(0x70c) = 0x1c32; *at(0x710) = 0x0200; *at(0x712) = 0x0008;
	ops = fail = nlog = 0;
}
static void expect(const unsigned (*w)[2], unsigned n)
{
	assert(nlog == n);
	for (unsigned i = 0; i < n; i++)
		assert(log_reg[i] == w[i][0] && log_val[i] == w[i][1]);
}
/* Nothing left powered, the golden sleep fields clean, the clocks as found. */
static void off(unsigned ck0)
{
	assert(!(*at(0x700) & 0x1980) && !(*at(0x704) & 0x0003) && !(*at(0x710) & 0x0008));
	assert(!(*at(0x4000) & 0x0002));
	assert(*at(0x102) == ck0 && *at(0x108) == 0x03bf);
}
int main(void)
{
	struct y2_mic m = { .rate = 16000, .gain = MIC_GAIN_DEFAULT };
	struct snd_soc_component c = { &m };
	struct snd_soc_dapm_context dapm = { &c };
	struct snd_soc_dapm_widget w = { &dapm };
	struct snd_kcontrol k = { &c };
	struct snd_soc_dai dai = { &c };
	struct snd_ctl_elem_value v;
	struct snd_pcm_hw_params p;

	assert(y2_mic_newif(8000) == 0x342f && y2_mic_newif(32000) == 0x342f && y2_mic_newif(48000) == 0x3c2f);
	assert(MIC_GAIN_DEFAULT == 5 && MIC_GAIN_MAX == 5);

	/* Power-up from idle at 16 kHz, +24 dB: Topck_Enable, the uplink, SetMicPGAGain,
	 * references, main mic, MICBIAS, then ADC/PGA left and right. */
	static const unsigned on[][2] = {
		{0x108, 0x02bf}, {0x4028, 0x342f}, {0x4016, 0x0100}, {0x4000, 0x0002},
		{0x700, 0x6050}, {0x702, 0x0500}, {0x700, 0x7850}, {0x704, 0x00f0},
		{0x710, 0x0208}, {0x700, 0x79d0}, {0x704, 0x00f3},
	};
	idle(0x8043);
	assert(!y2_mic_event(&w, NULL, SND_SOC_DAPM_PRE_PMU) && m.powered && m.clocked);
	expect(on, sizeof(on) / sizeof(on[0]));
	assert(!y2_mic_event(&w, NULL, SND_SOC_DAPM_PRE_PMU) && nlog == sizeof(on) / sizeof(on[0]));

	/* Power-down: TurnOnADcPowerACC(false), uplink off while clocked, clocks back. */
	static const unsigned down[][2] = {
		{0x700, 0x7850}, {0x704, 0x00f0}, {0x700, 0x6050}, {0x704, 0x00c0},
		{0x700, 0x6053}, {0x702, 0x0520}, {0x710, 0x0200}, {0x4000, 0x0000},
		{0x108, 0x03bf},
	};
	nlog = 0;
	assert(!y2_mic_event(&w, NULL, SND_SOC_DAPM_POST_PMD) && !m.powered && !m.clocked);
	expect(down, sizeof(down) / sizeof(down[0]));
	off(0x8043);
	nlog = 0;
	assert(!y2_mic_event(&w, NULL, SND_SOC_DAPM_POST_PMD) && !nlog);

	/* A clock square found off is switched on for the capture and off after it. */
	idle(0x8042);
	assert(!y2_mic_event(&w, NULL, SND_SOC_DAPM_PRE_PMU) && log_reg[0] == 0x102 && log_val[0] == 0x8043);
	y2_mic_event(&w, NULL, SND_SOC_DAPM_POST_PMD);
	off(0x8042);

	/* Any one failed PMIC access during power-up unwinds: nothing stays on. */
	for (unsigned ck0 = 0x8042; ck0 <= 0x8043; ck0++) {
		unsigned total;

		idle(ck0);
		assert(!y2_mic_event(&w, NULL, SND_SOC_DAPM_PRE_PMU));
		total = ops;
		y2_mic_event(&w, NULL, SND_SOC_DAPM_POST_PMD);
		for (unsigned f = 1; f <= total; f++) {
			idle(ck0);
			fail = f;
			assert(y2_mic_event(&w, NULL, SND_SOC_DAPM_PRE_PMU) == -EIO);
			assert(!m.powered && !m.clocked);
			off(ck0);
		}
		idle(ck0);
		y2_mic_event(&w, NULL, SND_SOC_DAPM_POST_PMD);
	}

	/* 48 kHz: the 48k interface word and ABB_AFE_CON1, also on a powered stream. */
	idle(0x8043);
	m.rate = 16000;
	p.rate = 44100;
	assert(y2_mic_params(NULL, &p, &dai) == -EINVAL && m.rate == 16000 && !nlog);
	p.rate = 48000;
	assert(!y2_mic_params(NULL, &p, &dai) && m.rate == 48000 && !nlog); /* idle: no PMIC access */
	assert(!y2_mic_event(&w, NULL, SND_SOC_DAPM_PRE_PMU));
	assert(*at(0x4028) == 0x3c2f && (*at(0x4002) & 0x0010) && (*at(0x4016) & 0x0100));
	p.rate = 8000;
	assert(!y2_mic_params(NULL, &p, &dai) && *at(0x4028) == 0x342f && !(*at(0x4002) & 0x0010));
	assert(!(*at(0x4016) & 0x0100)); /* the trigger toggled again */
	y2_mic_event(&w, NULL, SND_SOC_DAPM_POST_PMD);
	off(0x8043);

	/* Gain: 0..5; idle changes wait for the next power-up, live ones hit both PGAs. */
	idle(0x8043);
	m.gain = 5;
	v.value.integer.value[0] = -1;
	assert(y2_mic_gain_put(&k, &v) == -EINVAL);
	v.value.integer.value[0] = 6;
	assert(y2_mic_gain_put(&k, &v) == -EINVAL && m.gain == 5);
	v.value.integer.value[0] = 3;
	assert(y2_mic_gain_put(&k, &v) == 1 && m.gain == 3 && !nlog);
	assert(y2_mic_gain_put(&k, &v) == 0);
	assert(!y2_mic_gain_get(&k, &v) && v.value.integer.value[0] == 3);
	assert(!y2_mic_event(&w, NULL, SND_SOC_DAPM_PRE_PMU));
	assert(((*at(0x700) >> 4) & 7) == 3 && ((*at(0x702) >> 8) & 7) == 3);
	nlog = 0;
	v.value.integer.value[0] = 0;
	assert(y2_mic_gain_put(&k, &v) == 1 && nlog == 2);
	assert(((*at(0x700) >> 4) & 7) == 0 && ((*at(0x702) >> 8) & 7) == 0);
	y2_mic_event(&w, NULL, SND_SOC_DAPM_POST_PMD);
	off(0x8043);
	return 0;
}
'''
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / 'test.c').write_text(fixture)
            subprocess.run(['clang', '-O2', '-Wall', '-Wextra', '-Werror', '-Wno-unknown-warning-option',
                            '-Wno-unused-but-set-global', '-Wno-unused-parameter', '-Wno-unused-function',
                            '-I' + str(ROOT / 'kernel/platform'), '-I' + str(ROOT / 'kernel/audio'),
                            str(p / 'test.c'), '-o', str(p / 'test')], check=True)
            subprocess.run([str(p / 'test')], check=True)


if __name__ == '__main__':
    unittest.main()
