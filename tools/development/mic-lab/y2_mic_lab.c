// SPDX-License-Identifier: GPL-2.0-only
/* Temporary Y2 built-in microphone laboratory. Development instrument, never part of a candidate.
 *
 * Purpose: find which MT6323 uplink input carries the Y2's built-in microphone, whether it needs MICBIAS and which
 * PGA gain gives stock-like levels, before the product driver is written. Classy PR #233 records this microphone on
 * stock Android (quiet room 5-30 of 32768, speech near the player above 1000).
 *
 * Register sequence: MediaTek's GPL-2.0 MT8127 + MT6323 kernel, github.com/bq/aquaris-M10 branch aquaris-M10_3.x
 * (ab0f5a51), sound/soc/mediatek/mt8127/: mt_soc_codec_63xx.c TurnOnADcPowerACC, SetMicPGAGain, Topck_Enable,
 * TopCtlChangeTrigger, GetULFrequency, GetULNewIFFrequency; mt_soc_afe_control.c SetI2SAdcIn, SetI2SAdcEnable;
 * mt_soc_afe_clk.c turn_on_adc_clock; mt_soc_pcm_capture.c (VUL setup order). Its interconnect table matches the
 * Y2Linux DL1 and FM routes bit for bit.
 *
 * Safety model (no generic write primitive):
 *   - AFE writes only to the bits in afe_wl[], PMIC writes only to the bits in pmic_wl[];
 *   - PMIC access goes through WACS2 directly, because the production pwrap regmap refuses these registers. Each
 *     transaction runs under stop_machine(): a regmap WACS2 transaction holds a spinlock with interrupts off, so no
 *     other CPU can be inside one while ours runs;
 *   - the first write to a register snapshots its masked bits; restore puts back only those bits, in reverse order,
 *     and checks them. A capture always restores, also after an error;
 *   - a capture is refused unless the AFE is idle (no PCM stream, no runtime-PM reference), and it holds a wakeup
 *     source so the player can't suspend in the middle.
 * CONFIG_MODULE_UNLOAD=n on the player: the module stays until reboot, so it is driven through debugfs commands.
 */
#include <linux/debugfs.h>
#include <linux/delay.h>
#include <linux/dma-mapping.h>
#include <linux/math.h>
#include <linux/io.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/of.h>
#include <linux/platform_device.h>
#include <linux/pm_runtime.h>
#include <linux/pm_wakeup.h>
#include <linux/slab.h>
#include <linux/stop_machine.h>
#include <linux/uaccess.h>
#include <linux/utsname.h>
#include <linux/vmalloc.h>
#include "pwrap.h" /* kernel/diagnostic/pwrap.h, see Makefile */

#define AFE_PHYS	0x11220000
#define AFE_WINDOW	0x1000
#define GPIO_PHYS	0x10005000
#define OUT_MAX		(32 * 1024)
#define RAW_MAX		(512 * 1024)

/* AFE (MT6582, same layout as the MT8127 donor) */
#define AUDIO_TOP_CON0		0x000
#define AFE_DAC_CON0		0x010
#define AFE_DAC_CON1		0x014
#define AFE_CONN3		0x02c
#define AFE_I2S_CON3		0x04c
#define AFE_VUL_BASE		0x080
#define AFE_VUL_END		0x088
#define AFE_VUL_CUR		0x08c
#define AFE_ADDA_UL_SRC_CON0	0x114
#define AFE_ADDA_UL_SRC_CON1	0x118
#define AFE_ADDA_TOP_CON0	0x120
#define AFE_ADDA_UL_DL_CON0	0x124
#define AFE_ADDA_SRC_DEBUG	0x12c
#define AFE_ADDA_SRC_DEBUG_MON0	0x130
#define AFE_ADDA_SRC_DEBUG_MON1	0x134
#define AFE_ADDA_NEWIF_CFG0	0x138
#define AFE_ADDA_NEWIF_CFG1	0x13c
#define AFE_IRQ_STATUS		0x3a4

/* MT6323 */
#define TOP_CKPDN0		0x102
#define TOP_CKPDN1		0x108
#define AUDTOP_CON0		0x700
#define AUDTOP_CON1		0x702
#define AUDTOP_CON2		0x704
#define AUDTOP_CON3		0x706
#define AUDTOP_CON8		0x710
#define ABB_AFE_CON0		0x4000
#define ABB_AFE_CON1		0x4002
#define ABB_AFE_CON11		0x4016
#define ABB_AFE_PMIC_NEWIF_CFG2	0x4028

struct wl_entry {
	u16 off;
	u32 mask;	/* the only bits this entry may ever modify */
	const char *name;
};

static const struct wl_entry afe_wl[] = {
	{ AUDIO_TOP_CON0,	BIT(24),		"AUDIO_TOP_CON0 (ADC clock PDN)" },
	{ AFE_DAC_CON0,		BIT(3),			"AFE_DAC_CON0 (VUL on)" },
	{ AFE_DAC_CON1,		0x080f0000,		"AFE_DAC_CON1 (VUL rate, mono)" },
	{ AFE_CONN3,		BIT(0) | BIT(3),	"AFE_CONN3 (I03->O09, I04->O10)" },
	{ AFE_VUL_BASE,		0xffffffff,		"AFE_VUL_BASE" },
	{ AFE_VUL_END,		0xffffffff,		"AFE_VUL_END" },
	{ AFE_ADDA_UL_SRC_CON0,	0x001e0001,		"AFE_ADDA_UL_SRC_CON0 (voice mode, on)" },
	{ AFE_ADDA_TOP_CON0,	BIT(0),			"AFE_ADDA_TOP_CON0 (external ADC)" },
	{ AFE_ADDA_UL_DL_CON0,	BIT(0),			"AFE_ADDA_UL_DL_CON0 (ADDA on)" },
	{ AFE_ADDA_NEWIF_CFG0,	0xffffffff,		"AFE_ADDA_NEWIF_CFG0" },
	{ AFE_ADDA_NEWIF_CFG1,	0x00000c00,		"AFE_ADDA_NEWIF_CFG1 (UL rate)" },
};

static const struct wl_entry pmic_wl[] = {
	{ TOP_CKPDN0,		0x0001,	"TOP_CKPDN0 rg_clksq_en_aud" },
	{ TOP_CKPDN1,		0x0100,	"TOP_CKPDN1 AUD 26M PDN" },
	{ AUDTOP_CON0,		0x7fff,	"AUDTOP_CON0 (L mux, gain, ADC/PGA, refs)" },
	{ AUDTOP_CON1,		0x07f0,	"AUDTOP_CON1 (R mux, gain)" },
	{ AUDTOP_CON2,		0x00ff,	"AUDTOP_CON2 (R refs, ADC/PGA)" },
	{ AUDTOP_CON3,		0x0300,	"AUDTOP_CON3 (ref-mic routing)" },
	{ AUDTOP_CON8,		0x0008,	"AUDTOP_CON8 (MICBIAS)" },
	{ ABB_AFE_CON0,		0x0002,	"ABB_AFE_CON0 (UL on)" },
	{ ABB_AFE_CON1,		0x0010,	"ABB_AFE_CON1 (UL 48k)" },
	{ ABB_AFE_CON11,	0x0100,	"ABB_AFE_CON11 (top-control trigger)" },
	{ ABB_AFE_PMIC_NEWIF_CFG2, 0xffff, "ABB_AFE_PMIC_NEWIF_CFG2" },
};

static struct device *afe;
static void __iomem *base, *wrap, *gpio;
static struct dentry *dir;
static struct debugfs_blob_wrapper raw_blob;
static struct wakeup_source *ws;
static DEFINE_MUTEX(lock);
static char *out;
static size_t out_len;
static s16 *raw;

/* First-touch snapshots, in touch order, for a reverse masked restore. */
struct snap {
	bool pmic;
	u16 off;
	u32 mask, orig;
};
static struct snap snaps[ARRAY_SIZE(afe_wl) + ARRAY_SIZE(pmic_wl)];
static unsigned int nsnaps;

static __printf(1, 2) void emit(const char *fmt, ...)
{
	va_list ap;

	if (out_len >= OUT_MAX - 1)
		return;
	va_start(ap, fmt);
	out_len += vscnprintf(out + out_len, OUT_MAX - out_len, fmt, ap);
	va_end(ap);
}

/* ---- PMIC over WACS2, one transaction per stop_machine() ---- */

static unsigned int wrap_rd(void *p, unsigned int off) { return readl(p + off); }
static void wrap_wr(void *p, unsigned int off, unsigned int val) { writel(val, p + off); }
static void wrap_delay(void *p) { udelay(10); }

struct wacs_op {
	unsigned int reg, mask, val;	/* update: bits of mask set to val; read: mask = 0 */
	unsigned int old, now;		/* value before, value read back after */
	int ret;
};

/* One WACS2 transaction; the caller is inside stop_machine(). Never acknowledges anything it did not start. */
static int wacs_read(const struct y2_pwrap_io *io, unsigned int reg, unsigned int *val)
{
	unsigned int state = readl(wrap + 0xa0);
	int ret = y2_pwrap_wait_sync(io, &state);

	if (ret)
		return ret;
	writel((reg >> 1) << 16, wrap + 0x9c);
	ret = y2_pwrap_wait(io, &state, 1);
	if (ret)
		return ret;
	*val = state & 0xffff;
	writel(1, wrap + 0xa4); /* acknowledge only our completed read */
	return y2_pwrap_wait(io, &state, 0);
}

static int wacs_write(const struct y2_pwrap_io *io, unsigned int reg, unsigned int val)
{
	unsigned int state = readl(wrap + 0xa0);
	int ret = y2_pwrap_wait_sync(io, &state);

	if (ret)
		return ret;
	writel(BIT(31) | ((reg >> 1) << 16) | (val & 0xffff), wrap + 0x9c);
	return y2_pwrap_wait(io, &state, 0);
}

/* Read, or read-modify-write-read, all inside one stop: no other CPU can touch the register in between. */
static int wacs_fn(void *data)
{
	struct wacs_op *op = data;
	struct y2_pwrap_io io = { wrap, wrap_rd, wrap_wr, wrap_delay };
	int ret = wacs_read(&io, op->reg, &op->old);

	op->now = op->old;
	if (!ret && op->mask) {
		ret = wacs_write(&io, op->reg, (op->old & ~op->mask) | (op->val & op->mask));
		if (!ret)
			ret = wacs_read(&io, op->reg, &op->now);
	}
	op->ret = ret;
	return 0;
}

static bool pmic_reg_ok(unsigned int reg)
{
	return !(reg & 1) && (reg == TOP_CKPDN0 || reg == TOP_CKPDN1 ||
			      (reg >= 0x700 && reg <= 0x712) || (reg >= 0x4000 && reg <= 0x402e));
}

static int pmic_op(struct wacs_op *op)
{
	int ret;

	if (!pmic_reg_ok(op->reg))
		return -EPERM;
	ret = stop_machine(wacs_fn, op, NULL);
	return ret ? ret : op->ret;
}

static int pmic_rd(unsigned int reg, u32 *val)
{
	struct wacs_op op = { .reg = reg };
	int ret = pmic_op(&op);

	if (!ret)
		*val = op.old;
	return ret;
}

/* The ABB_AFE block (0x4000) is clocked by the PMIC audio clock. The donor turns that clock on before every access
 * (Topck_Enable, analog_print). A read of a gated block could stall WACS2 and leave the channel unusable until a
 * reboot, so nothing here touches 0x4000 unless both clock bits say it is running. */
static int abb_clock_on(void)
{
	u32 ck0, ck1;

	if (pmic_rd(TOP_CKPDN0, &ck0) || pmic_rd(TOP_CKPDN1, &ck1))
		return 0;
	return (ck0 & 0x0001) && !(ck1 & 0x0100);
}

/* ---- AFE MMIO ---- */

static u32 afe_rd(unsigned int off) { return readl(base + off); }

/* ---- whitelisted masked writes with first-touch snapshots ---- */

static const struct wl_entry *find_wl(bool pmic, unsigned int off)
{
	const struct wl_entry *t = pmic ? pmic_wl : afe_wl;
	unsigned int i, n = pmic ? ARRAY_SIZE(pmic_wl) : ARRAY_SIZE(afe_wl);

	for (i = 0; i < n; i++)
		if (t[i].off == off)
			return &t[i];
	return NULL;
}

/* Bits of mask to val, read back. PMIC: one stop_machine() for the whole read-modify-write-read.
 * old/now: the register before and after. */
static int rmw(bool pmic, unsigned int off, u32 mask, u32 val, u32 *old, u32 *now)
{
	if (pmic) {
		struct wacs_op op = { .reg = off, .mask = mask, .val = val };
		int ret;

		if (off >= 0x4000 && !abb_clock_on()) {
			emit("refused: pmic %04x while the PMIC audio clock is off\n", off);
			return -EPERM;
		}
		ret = pmic_op(&op);
		*old = op.old;
		*now = op.now;
		return ret;
	}
	*old = afe_rd(off);
	writel((*old & ~mask) | (val & mask), base + off);
	*now = afe_rd(off);
	return 0;
}

/* Set the bits of mask (which must lie inside the whitelist entry) to val, verify by reading back. */
static int upd(bool pmic, unsigned int off, u32 mask, u32 val)
{
	const struct wl_entry *e = find_wl(pmic, off);
	u32 old = 0, now = 0;
	unsigned int i;
	int ret;

	if (!e || (mask & ~e->mask)) {
		emit("refused: %s %04x mask %08x outside whitelist\n", pmic ? "pmic" : "afe", off, mask);
		return -EPERM;
	}
	for (i = 0; i < nsnaps; i++)
		if (snaps[i].pmic == pmic && snaps[i].off == off)
			break;
	ret = rmw(pmic, off, mask, val, &old, &now);
	if (ret) {
		emit("error: %s %04x %d\n", pmic ? "pmic" : "afe", off, ret);
		return ret;
	}
	if (i == nsnaps)
		snaps[nsnaps++] = (struct snap){ pmic, off, e->mask, old & e->mask };
	if ((now & mask) != (val & mask)) {
		emit("readback %s %04x: wrote %08x mask %08x, read %08x\n", pmic ? "pmic" : "afe", off, val, mask, now);
		return -EIO;
	}
	return 0;
}

/* Reverse order, only the snapshotted bits; returns the number of registers that didn't come back.
 * The clock registers were touched first, so they are restored last, after the ABB_AFE block. */
static int restore_all(void)
{
	int bad = 0;

	while (nsnaps) {
		struct snap *s = &snaps[--nsnaps];
		u32 old = 0, now = 0;

		if (rmw(s->pmic, s->off, s->mask, s->orig, &old, &now) || (now & s->mask) != s->orig) {
			emit("RESTORE FAILED %s %04x: want %08x mask %08x, read %08x\n",
			     s->pmic ? "pmic" : "afe", s->off, s->orig, s->mask, now);
			bad++;
		}
	}
	return bad;
}

/* ---- the uplink, in the donor's order ---- */

static int rate_index(unsigned int rate)
{
	switch (rate) {
	case 8000: return 0;
	case 16000: return 4;
	case 32000: return 8;
	case 48000: return 10;
	}
	return -1;
}

/* SetI2SAdcIn: 8k 0, 16k 1, 32k 2, 48k 3. */
static unsigned int voice_mode(unsigned int rate)
{
	return rate == 8000 ? 0 : rate == 16000 ? 1 : rate == 32000 ? 2 : 3;
}

struct cap_args {
	unsigned int mux, bias, gain, rate, ms, stereo;
};

/* Topck_Enable, mt_afe_ana_clk_on, then TurnOnADcPowerACC(ADC1) with the chosen input. */
static int pmic_on(const struct cap_args *a)
{
	unsigned int newif = a->rate == 48000 ? 3 : 1;
	u32 con11;
	int ret = 0;

	ret = ret ?: upd(true, TOP_CKPDN0, 0x0001, 0x0001);
	ret = ret ?: upd(true, TOP_CKPDN1, 0x0100, 0);
	ret = ret ?: upd(true, ABB_AFE_PMIC_NEWIF_CFG2, 0xffff, 0x302f | (newif << 10));
	ret = ret ?: upd(true, ABB_AFE_CON1, 0x0010, a->rate == 48000 ? 0x0010 : 0);
	/* TopCtlChangeTrigger: bit 8 = !(bit 0) */
	ret = ret ?: pmic_rd(ABB_AFE_CON11, &con11);
	ret = ret ?: upd(true, ABB_AFE_CON11, 0x0100, (con11 & 1) ? 0 : 0x0100);
	ret = ret ?: upd(true, ABB_AFE_CON0, 0x0002, 0x0002);
	/* SetMicPGAGain */
	ret = ret ?: upd(true, AUDTOP_CON0, 0x0070, a->gain << 4);
	ret = ret ?: upd(true, AUDTOP_CON1, 0x0700, a->gain << 8);
	/* LCH and RCH 1.4 V / 2.4 V (donor mask 0x7f80: also clears bits 7-10 until the ADC/PGA enable below) */
	ret = ret ?: upd(true, AUDTOP_CON0, 0x7f80, 0x7800);
	ret = ret ?: upd(true, AUDTOP_CON2, 0x00ff, 0x00f0);
	ret = ret ?: upd(true, AUDTOP_CON3, 0x0100, 0);
	/* input: 0 main mic, 1 headset mic, 4 ref mic (AUDIO_MICSOURCE_MUX_IN_1) */
	if (a->mux == 0) {
		ret = ret ?: upd(true, AUDTOP_CON3, 0x0100, 0);
		ret = ret ?: upd(true, AUDTOP_CON0, 0x000f, 0);
	} else if (a->mux == 1) {
		ret = ret ?: upd(true, AUDTOP_CON0, 0x000f, 1);
		ret = ret ?: upd(true, AUDTOP_CON3, 0x0200, 0);
		ret = ret ?: upd(true, AUDTOP_CON1, 0x00f0, 0x0010);
	} else {
		ret = ret ?: upd(true, AUDTOP_CON0, 0x000f, 4);
		ret = ret ?: upd(true, AUDTOP_CON3, 0x0100, 0x0100);
	}
	if (a->bias)
		ret = ret ?: upd(true, AUDTOP_CON8, 0x0008, 0x0008);
	ret = ret ?: upd(true, AUDTOP_CON0, 0x0180, 0x0180);
	ret = ret ?: upd(true, AUDTOP_CON2, 0x0003, 0x0003);
	return ret;
}

/* turn_on_adc_clock, SetI2SAdcIn (internal ADC), interconnect, VUL memif, SetI2SAdcEnable, memif on. */
static int afe_on(const struct cap_args *a, dma_addr_t addr, size_t bytes)
{
	unsigned int m = voice_mode(a->rate);
	int ret = 0;

	ret = ret ?: upd(false, AUDIO_TOP_CON0, BIT(24), 0);
	ret = ret ?: upd(false, AFE_ADDA_TOP_CON0, BIT(0), 0);
	ret = ret ?: upd(false, AFE_ADDA_UL_SRC_CON0, 0x001e0000, (m << 19) | (m << 17));
	ret = ret ?: upd(false, AFE_ADDA_NEWIF_CFG0, 0xffffffff, 0x03f87201);
	ret = ret ?: upd(false, AFE_ADDA_NEWIF_CFG1, 0x00000c00, (m < 3 ? 1 : 3) << 10);
	ret = ret ?: upd(false, AFE_CONN3, BIT(0) | BIT(3), BIT(0) | BIT(3));
	ret = ret ?: upd(false, AFE_VUL_BASE, 0xffffffff, lower_32_bits(addr));
	ret = ret ?: upd(false, AFE_VUL_END, 0xffffffff, lower_32_bits(addr) + bytes - 1);
	ret = ret ?: upd(false, AFE_DAC_CON1, 0x080f0000,
			 (rate_index(a->rate) << 16) | (a->stereo ? 0 : BIT(27)));
	ret = ret ?: upd(false, AFE_ADDA_UL_SRC_CON0, BIT(0), BIT(0));
	ret = ret ?: upd(false, AFE_ADDA_UL_DL_CON0, BIT(0), BIT(0));
	ret = ret ?: upd(false, AFE_DAC_CON0, BIT(3), BIT(3));
	return ret;
}

static void stats(const s16 *s, unsigned int frames, unsigned int ch, unsigned int skip)
{
	unsigned int c, i;

	for (c = 0; c < ch; c++) {
		u64 sq = 0;
		s64 sum = 0;
		int peak = 0, n = 0;

		for (i = skip; i < frames; i++) {
			int v = s[i * ch + c];

			sum += v;
			sq += (s64)v * v;
			peak = max(peak, abs(v));
			n++;
		}
		if (!n) {
			emit("ch%u: no frames after the first %u\n", c, skip);
			continue;
		}
		emit("ch%u: frames=%d rms=%u peak=%d mean=%lld\n", c, n, int_sqrt64(div_u64(sq, n)), peak,
		     div_s64(sum, n));
	}
}

static void dump_afe(void)
{
	static const u16 regs[] = { AUDIO_TOP_CON0, AFE_DAC_CON0, AFE_DAC_CON1, AFE_CONN3, AFE_VUL_BASE,
		AFE_VUL_END, AFE_VUL_CUR, AFE_ADDA_UL_SRC_CON0, AFE_ADDA_UL_SRC_CON1, AFE_ADDA_TOP_CON0,
		AFE_ADDA_UL_DL_CON0, AFE_ADDA_SRC_DEBUG, AFE_ADDA_SRC_DEBUG_MON0, AFE_ADDA_SRC_DEBUG_MON1,
		AFE_ADDA_NEWIF_CFG0, AFE_ADDA_NEWIF_CFG1, AFE_IRQ_STATUS };
	unsigned int i;

	for (i = 0; i < ARRAY_SIZE(regs); i++)
		emit("afe %03x=%08x\n", regs[i], afe_rd(regs[i]));
}

static void dump_pmic(void)
{
	unsigned int reg;
	int abb = abb_clock_on();
	u32 v;

	for (reg = 0; reg <= 0x402e; reg += 2) {
		if (!pmic_reg_ok(reg))
			continue;
		if (reg >= 0x4000 && !abb) {
			emit("pmic 4000-402e: not read, the PMIC audio clock is off\n");
			break;
		}
		if (pmic_rd(reg, &v))
			emit("pmic %04x=read error\n", reg);
		else
			emit("pmic %04x=%04x\n", reg, v);
	}
}

static void dump(void)
{
	unsigned int pin;
	int ret;

	for (pin = 26; pin <= 28; pin++)
		emit("gpio%u mode=%u\n", pin, (readl(gpio + 0x600 + (pin / 5) * 16) >> ((pin % 5) * 3)) & 7);
	dump_pmic();
	ret = pm_runtime_resume_and_get(afe);
	if (ret < 0) {
		emit("afe: clocks %d\n", ret);
		return;
	}
	dump_afe();
	pm_runtime_put(afe);
}

static int parse(char *line, struct cap_args *a)
{
	char *tok;

	*a = (struct cap_args){ .mux = 0, .bias = 1, .gain = 3, .rate = 16000, .ms = 2000, .stereo = 1 };
	while ((tok = strsep(&line, " ")) != NULL) {
		unsigned int v;
		char *eq = strchr(tok, '=');

		if (!*tok)
			continue;
		if (!eq || kstrtouint(eq + 1, 0, &v))
			return -EINVAL;
		*eq = 0;
		if (!strcmp(tok, "mux") && (v == 0 || v == 1 || v == 4))
			a->mux = v;
		else if (!strcmp(tok, "bias") && v <= 1)
			a->bias = v;
		else if (!strcmp(tok, "gain") && v <= 5)
			a->gain = v;
		else if (!strcmp(tok, "rate") && rate_index(v) >= 0)
			a->rate = v;
		else if (!strcmp(tok, "ms") && v >= 100 && v <= 4000)
			a->ms = v;
		else if (!strcmp(tok, "stereo") && v <= 1)
			a->stereo = v;
		else
			return -EINVAL;
	}
	return 0;
}

static void capture(char *line)
{
	struct cap_args a;
	unsigned int ch, frame_bytes, frames, cur0, cur_mid, cur, i;
	size_t bytes, got;
	dma_addr_t addr;
	void *buf;
	int ret, bad;

	if (parse(line, &a)) {
		emit("usage: capture [mux=0|1|4] [bias=0|1] [gain=0..5] [rate=8000|16000|32000|48000] "
		     "[ms=100..4000] [stereo=0|1]\n");
		return;
	}
	ch = a.stereo ? 2 : 1;
	frame_bytes = 2 * ch;
	/* 25 % headroom so the ring never wraps before the stop */
	bytes = ALIGN((size_t)a.rate * a.ms / 1000 * frame_bytes * 5 / 4, 64);
	if (bytes > RAW_MAX) {
		emit("refused: %zu bytes over %d; use fewer ms or a lower rate\n", bytes, RAW_MAX);
		return;
	}
	if (nsnaps) {
		emit("refused: an earlier experiment left %u snapshots; reboot\n", nsnaps);
		return;
	}
	if (atomic_read(&afe->power.usage_count) != 0 || !pm_runtime_suspended(afe)) {
		emit("refused: AFE not idle (a PCM stream or PM reference is open); stop playback and FM\n");
		return;
	}
	ret = pm_runtime_resume_and_get(afe);
	if (ret < 0) {
		emit("refused: AFE clocks %d\n", ret);
		return;
	}
	if ((afe_rd(AFE_DAC_CON0) & 0x7f) != 0x01 || (afe_rd(AFE_I2S_CON3) & 1)) {
		emit("refused: AFE not in the idle state (DAC_CON0=%08x I2S_CON3=%08x)\n",
		     afe_rd(AFE_DAC_CON0), afe_rd(AFE_I2S_CON3));
		pm_runtime_put(afe);
		return;
	}
	buf = dma_alloc_coherent(afe, bytes, &addr, GFP_KERNEL);
	if (!buf) {
		emit("error: dma alloc %zu\n", bytes);
		pm_runtime_put(afe);
		return;
	}
	memset(buf, 0x5a, bytes); /* a pattern no ADC writes, to see how far the DMA got */
	__pm_stay_awake(ws);
	emit("capture mux=%u bias=%u gain=%u rate=%u ms=%u ch=%u kernel=%s\n", a.mux, a.bias, a.gain, a.rate,
	     a.ms, ch, utsname()->release);

	ret = pmic_on(&a);
	if (!ret)
		msleep(20); /* references and bias settle before the ADC data is taken */
	ret = ret ?: afe_on(&a, addr, bytes);
	cur0 = afe_rd(AFE_VUL_CUR);
	if (!ret) {
		msleep(a.ms / 2);
		cur_mid = afe_rd(AFE_VUL_CUR);
		msleep(a.ms - a.ms / 2);
	} else {
		cur_mid = cur0;
	}
	cur = afe_rd(AFE_VUL_CUR);
	emit("vul cur: start=%08x mid=%08x end=%08x base=%08x ret=%d\n", cur0, cur_mid, cur,
	     lower_32_bits(addr), ret);
	dump_afe();

	/* VUL off first, then everything back in reverse order. */
	if (!ret)
		upd(false, AFE_DAC_CON0, BIT(3), 0);
	bad = restore_all();
	pm_runtime_put(afe);
	__pm_relax(ws);
	emit("restore: %s\n", bad ? "FAILED (see above)" : "all registers back");

	got = cur >= lower_32_bits(addr) && cur - lower_32_bits(addr) < bytes ? cur - lower_32_bits(addr) : 0;
	frames = got / frame_bytes;
	for (i = got; i < bytes && ((u8 *)buf)[i] == 0x5a; i++)
		;
	emit("dma: %zu bytes from CUR, %zu untouched after it\n", got, (size_t)(i - got));
	if (frames) {
		memcpy(raw, buf, frames * frame_bytes);
		raw_blob.size = frames * frame_bytes;
		/* skip the first 200 ms: high-pass and PGA settling */
		stats(raw, frames, ch, min(frames, a.rate / 5));
	} else {
		raw_blob.size = 0;
		emit("no samples: the VUL pointer did not move\n");
	}
	dma_free_coherent(afe, bytes, buf, addr);
}

static void do_cmd(char *line)
{
	if (!strncmp(line, "capture", 7) && (!line[7] || line[7] == ' '))
		capture(line + 7 + !!line[7]);
	else if (!strcmp(line, "dump"))
		dump();
	else if (*line)
		emit("commands: dump | capture [mux=0|1|4] [bias=0|1] [gain=0..5] [rate=...] [ms=...] [stereo=0|1]\n");
}

static ssize_t cmd_write(struct file *f, const char __user *ubuf, size_t len, loff_t *pos)
{
	char *kbuf, *nl;

	if (len > 256)
		return -E2BIG;
	kbuf = memdup_user_nul(ubuf, len);
	if (IS_ERR(kbuf))
		return PTR_ERR(kbuf);
	nl = strchr(kbuf, '\n');
	if (nl)
		*nl = 0;
	mutex_lock(&lock);
	out_len = 0;
	out[0] = 0;
	do_cmd(kbuf);
	mutex_unlock(&lock);
	kfree(kbuf);
	return len;
}

static ssize_t out_read(struct file *f, char __user *ubuf, size_t len, loff_t *pos)
{
	ssize_t ret;

	mutex_lock(&lock);
	ret = simple_read_from_buffer(ubuf, len, pos, out, out_len);
	mutex_unlock(&lock);
	return ret;
}

static const struct file_operations cmd_fops = { .owner = THIS_MODULE, .write = cmd_write,
						  .llseek = noop_llseek };
static const struct file_operations out_fops = { .owner = THIS_MODULE, .read = out_read,
						  .llseek = default_llseek };

static int __init lab_init(void)
{
	struct device_node *np = of_find_compatible_node(NULL, NULL, "innioasis,y2-pwrap");
	struct resource *res;

	if (!np)
		return -ENODEV;
	of_node_put(np);
	afe = bus_find_device_by_name(&platform_bus_type, NULL, "11220000.audio-controller");
	if (!afe || !of_device_is_compatible(afe->of_node, "mediatek,mt6582-afe"))
		return -ENODEV;
	res = platform_get_resource(to_platform_device(afe), IORESOURCE_MEM, 0);
	if (!res || res->start != AFE_PHYS)
		return -ENODEV;
	out = kzalloc(OUT_MAX, GFP_KERNEL);
	raw = vmalloc(RAW_MAX);
	base = ioremap(AFE_PHYS, AFE_WINDOW);
	wrap = ioremap(Y2_PWRAP_BASE, 0x100);
	gpio = ioremap(GPIO_PHYS, 0x1000);
	ws = wakeup_source_register(NULL, "y2_mic_lab");
	if (!out || !raw || !base || !wrap || !gpio || !ws)
		return -ENOMEM; /* resident module without unload: the small leak on this path is accepted */
	dir = debugfs_create_dir("y2_mic_lab", NULL);
	debugfs_create_file("cmd", 0200, dir, NULL, &cmd_fops);
	debugfs_create_file("out", 0400, dir, NULL, &out_fops);
	raw_blob.data = raw;
	raw_blob.size = 0;
	debugfs_create_blob("mic.raw", 0400, dir, &raw_blob);
	return 0;
}
module_init(lab_init);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Temporary Y2 built-in microphone laboratory (MT6323 uplink + AFE VUL, no unload)");
