#!/bin/sh
# hw-probe.sh: read-only hardware probe for a Y2 running Y2Linux (written 2026-12-14, not yet run on a player).
#
# It gathers the checks from these notes that work from userspace on a Y2Linux kernel, which has no /dev/mem:
# - the PMIC through regmap debugfs (backlight sinks, HOMEKEY, rail and over-current status, LBAT, AUXADC ch7,
#   ACCDET, RTC calibration and spares) and the PMIC power-down record;
# - I2C read-probes on buses 0 and 1, to look for parts stock never registered (sensors, see HW-FINDINGS.md,
#   "Absence claims, re-graded");
# - the Bluetooth controller's settings (LE support, R-RADIO R3).
# It writes nothing to the hardware and nothing to disk. It mounts debugfs if needed and unmounts it again.
#
# Before running:
# - agree a window on the player with anyone else using it;
# - stop playback (bus 1 carries the DAC and the speaker amp);
# - run as root, and choose where the report goes: sh hw-probe.sh > /tmp/hw-probe.txt 2>&1
#
# Modes:
#   sh hw-probe.sh          one report
#   sh hw-probe.sh keys     samples PMIC 0x142 once a second for 20 s; hold each physical button in turn
#                           (bit 2 = FCHRKEY/HOMEKEY, bit 1 = PWRKEY; DS-PMIC "HOMEKEY = FCHR_ENB")
#
# Not covered here, because it needs a test module or a write (HW-FINDINGS.md, "Absence claims, re-graded"): the I2C2
# scan (its clock is gated), GPIO input levels, the eFuse ID, the TRNG, the SoC AUXADC and the headset mic.
#
# Never probed: address 0x60 on bus 0, the wheel controller's programming port. Driver-owned addresses (wheel 0x51,
# DAC 0x30, amp 0x58) show as UU and are not touched.
#
# HW_PROBE_ROOT, if set, is put in front of /sys and /proc paths, to try the decoding on a copied tree off the player.

set -u
ROOT=${HW_PROBE_ROOT:-}
DBG=$ROOT/sys/kernel/debug
mounted=0

say() { printf '%s\n' "$*"; }
hdr() { printf '\n== %s\n' "$*"; }
have() { command -v "$1" >/dev/null 2>&1; }

cleanup() {
	if [ "$mounted" = 1 ]; then umount "$DBG" 2>/dev/null; fi
}
trap cleanup EXIT INT TERM

ensure_debugfs() {
	# Runs in the main shell (not in $(...)), so that cleanup sees "mounted".
	if [ -z "$ROOT" ] && ! grep -q " /sys/kernel/debug debugfs " /proc/mounts; then
		mount -t debugfs none /sys/kernel/debug 2>/dev/null && mounted=1
	fi
}

regmap_dir() {
	for d in "$DBG"/regmap/*pwrap*; do
		[ -r "$d/registers" ] && { say "$d"; return 0; }
	done
	return 1
}

# Registers to show, with what to look for. Sources: DS-PMIC "On-player checks", AS-AUDIO-SOC check 3.
REG_LABELS='
0108 TOP clock power-down (AUD 26M is bit 8)
010e TOP clock control (DS-PMIC check 1)
0126 TOP_CKSEL: bits 13:10 = 1111 with 0x332 = 0002 means about 20.8 kHz backlight PWM
0330 ISINK0_CON0 (mode, duty)
0332 ISINK0_CON1 (FSEL)
0334 ISINK0_CON2 (current step, bits 14:12)
0338 ISINK1_CON0
033a ISINK1_CON1
033c ISINK1_CON2
0340 ISINK2_CON0
0342 ISINK2_CON1
0344 ISINK2_CON2
0348 ISINK3_CON0
034a ISINK3_CON1
034c ISINK3_CON2
0350 ISINK_ANA0: bit 11 = 1 means ISINK0 runs at double current (48 mA)
0352 ISINK status bits 3:0: one sink unlike the others hints at an unconnected sink (an LED?)
0354 ISINK phase delay
0356 ISINK enables
0010 CHR CSDAC_DATA
0014 CHR_CON10 PCHR_FLAG_SEL
0016 CHR_CON11 PCHR_FLAG_OUT
0138 LDO/buck EN status 0
013a LDO/buck EN status 1 (a rail that is off: a part on it cannot answer an I2C probe)
013c OC status 0
013e OC status 1
0140 charger status (DS-PMIC check 3)
0142 CHRSTATUS: bit 2 FCHRKEY_DEB (HOMEKEY), bit 1 PWRKEY_DEB
0166 INT_CON0: bit 2 = ACCDET interrupt enable (expect 0)
0728 AUXADC OUT_LBAT
072c AUXADC ch7 (GPS path) out 0
072e AUXADC ch7 (GPS path) out 1
0730 AUXADC ch7 (GPS path) out 2
0732 AUXADC ch7 (MD path) out
0734 AUXADC ch7 (MD path) ready bit 15
0746 LBAT setting
0748 LBAT setting
074a LBAT setting
074c LBAT: bit 13 = enable (expect 0, never armed)
074e LBAT: bit 13 = enable (expect 0, never armed)
0750 LBAT setting
0752 LBAT setting
0768 AUXADC control (DS-PMIC check 4)
0778 AUXADC control: bit 15 = VREF18_ENB_MD
077a ACCDET_CON: 0x1A10 = stock 1.9 V mode
077c ACCDET_EN (expect 0)
801c RTC AL_HOU: bits 15:8 = battery % kept by the platform (and by stock)
8026 RTC OSC32CON
802c RTC PDN1 (boot flags)
802e RTC PDN2
8030 RTC SPAR0
8032 RTC SPAR1
8038 RTC_DIFF (stock never writes it)
803a RTC_CALI (stock never writes it)
803e RTC_CON
'

show_regs() {
	# $1: regmap registers file. Lines look like "0350: 0800".
	printf '%s\n' "$REG_LABELS" | awk -v f="$1" '
		BEGIN { while ((getline l < f) > 0) { split(l, p, ": "); v[p[1]] = p[2] } }
		NF { r = $1; printf "0x%s = %s  %s\n", r, (r in v) ? v[r] : "(not readable)", substr($0, length(r) + 2) }'
}

keys_mode() {
	hdr "PMIC 0x142 while you hold each button (20 s)"
	ensure_debugfs
	R=$(regmap_dir) || { say "no pwrap regmap in debugfs"; return; }
	i=0
	while [ $i -lt 20 ]; do
		v=$(grep '^0142:' "$R/registers" | cut -d' ' -f2)
		say "t=${i}s 0x142=$v"
		sleep 1
		i=$((i + 1))
	done
}

bus_of() {
	# The adapter number of the controller at MMIO address $1 (11007000 = I2C0, 11008000 = I2C1).
	for a in "$ROOT"/sys/bus/i2c/devices/i2c-*; do
		[ -e "$a" ] || continue
		case "$(readlink -f "$a")" in
		*"$1.i2c"*) basename "$a" | cut -d- -f2; return 0 ;;
		esac
	done
	return 1
}

report() {
	hdr "System"
	uname -a
	grep -E '^(NAME|VERSION|VERSION_ID|BUILD_ID)=' "$ROOT/etc/os-release" 2>/dev/null
	date

	hdr "PMIC power-down record"
	cat "$ROOT/sys/firmware/y2_pmic/power_status" 2>/dev/null || say "not available"

	hdr "PMIC registers"
	ensure_debugfs
	if R=$(regmap_dir); then
		say "map: $R"
		show_regs "$R/registers"
		say "Repeat at full and at 5 % brightness (set from the UI) to compare 0x352."
	else
		say "no pwrap regmap in debugfs"
	fi

	hdr "Regulators (rails that are off can hide a part from the I2C probe)"
	cat "$DBG/regulator/regulator_summary" 2>/dev/null || say "no regulator summary in debugfs"

	hdr "I2C clients the kernel knows"
	for d in "$ROOT"/sys/bus/i2c/devices/*-00*; do
		[ -e "$d/name" ] && say "$(basename "$d") $(cat "$d/name")"
	done

	hdr "I2C read-probe"
	if ! have i2cdetect; then
		say "i2cdetect not installed"
	else
		if B0=$(bus_of 11007000); then
			say "bus $B0 (I2C0: wheel 0x51), 0x08-0x5f and 0x61-0x77, 0x60 skipped"
			i2cdetect -y -r "$B0" 0x08 0x5f
			i2cdetect -y -r "$B0" 0x61 0x77
		else
			say "I2C0 adapter not found"
		fi
		if B1=$(bus_of 11008000); then
			say "bus $B1 (I2C1: DAC 0x30, amp 0x58; stock also registered camera EEPROMs on it)"
			i2cdetect -y -r "$B1" 0x08 0x77
		else
			say "I2C1 adapter not found"
		fi
		say "An address that answers and is not UU is a part nobody drives. Silence proves little if its rail is off."
	fi

	hdr "Bluetooth (LE support)"
	if have btmgmt; then
		if have timeout; then timeout 10 btmgmt info 2>&1; else btmgmt info 2>&1; fi
	else
		say "btmgmt not installed"
	fi
}

case "${1:-}" in
keys) keys_mode ;;
"") report ;;
*) say "usage: sh hw-probe.sh [keys]"; exit 2 ;;
esac
