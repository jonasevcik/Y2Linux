# Y2 radio hardware questions, answered from the stock firmware (offline)

Sources: stock kernel 3.2.8-fm (`work/k-3.2.8-fm/vmlinux`, symbols; RDS/GPS/FM code has the same symbol set in 3.1.7,
3.2.0-fm, 3.2.1 and 3.2.4-fm), stock 3.2.8 `system.img`, 3.2.0 ramdisk, Updater CE `firmware/rom_y2/installed-files.txt`,
and read-only Y2Linux `main`. Confidence tags: **stock-code** (disassembly), **config** (files in the image),
**community**, **inferred**.

Scripts written: `tools/elfsym.py` (ELF dynsym and data dump), `tools/dexcallers.py` (who calls a dex method),
`tools/dexmeth.py` (one dex method, annotated), `tools/cpiogrep.py` (grep an MTK ramdisk). Disassembly kept in
`work/radio/dis_*.txt`.

## R1 GPS: GPS cannot work on stock; whether the RF front end is fitted is unknown

**Userspace: GPS is compiled out (config, certain).**
- `/system/lib/hw/gps.default.so` is an empty stub: 5,032 B, `.text` is 0x5c bytes, and its only dynamic symbols are
  `__cxa_*`, `_edata` and `_end`. It has no `HMI`, so `hw_get_module("gps")` fails and Android has no GPS provider.
- `mnld` and `libmnlp_mt6582` are missing (`/xbin` holds only dexdump, preloadfiles.sh, showmap, tcpdump and vold).
  The ramdisk `init.rc:1483` still declares `service mnld /system/xbin/mnld` (`disabled`), so this is MTK's
  MTK_GPS_SUPPORT=no build. `mtk_agpsd` is present but has nothing to serve. There is no `/etc/gps*.conf` and no
  `agps_profiles_conf`.
- `android.hardware.location.gps.xml` declares the feature anyway, from the generic handheld set.
- `EngineerMode.odex` has a GPS CW test that talks to the MNL socket. `EngineerCode` points to
  `com.mediatek.ygps`, which is not installed.
- `build.prop` has no GPS keys.

**Kernel: the transport exists, but no LNA is controlled (stock-code).**
- `/dev/stpgps` is char 191 (`stp_chrdev_gps.GPS_major` = 191 @0xc09fb29c, name `mtk_stp_GPS_chrdev`).
  `GPS_open`@c040cb1c calls `mtk_wcn_wmt_func_on(2)` (WMT type 2 = GPS). `GPS_read` and `GPS_write` use STP task 2.
- `wmt_func_gps_pre_ctrl`@c03fa1f4 reads `wmt_gps_lna_enable` from conf+0x25 and `wmt_gps_lna_pin` from conf+0x24.
  `WMT_SOC.cfg` sets `wmt_gps_lna_enable=0`, which selects "host pin used for gps lna". That leads to
  `wmt_ctrl_gps_lna_set`@c03f8cb4, then `wmt_plat_gpio_ctrl(3,…)`, then `wmt_plat_gps_lna_ctrl`@c0565844. That last
  function has no GPIO branch: it prints "host gps lna pin not defined!!!" and returns 0. So GPIO_GPS_LNA_PIN was
  undefined at build time, and no external LNA is switched.
- `wmt_plat_gps_sync_ctrl`@c0565300 is `return 0`.
- `co_clock_flag=1` (keys TCXO/GPS_coclk/coDCXO @0x8ab380) means GPS would need VCN28, as FM does.
- The gpsdrv class driver (`/sys/class/gpsdrv`, mt3326) is not built: no `gpsdrv` string and no driver symbols. The
  board's `mt3326-gps` platform device name is in the image, but nothing binds to it. The `chown` lines for
  `/sys/class/gpsdrv/gps/*` in `init.project.rc` therefore do nothing.

**Updater CE (community).** The "enables GPS" claim on the developers page is not backed by its own `rom_y2`. Its
`installed-files.txt` has the same 5,032 B stub `gps.default.so`, no `mnld`, and an 80 B `WMT_SOC.cfg`. Code search
of updater-ce-neo finds no GPS work.

**Verdict: the software is certainly absent; the RF front end is unknown.** MT6627 has a GPS RF block. No GPS user
software, no LNA GPIO and an empty HAL fit a board without a GPS antenna or SAW path. But the firmware cannot show
whether those parts are on the board. (Re-graded 2026-12-14: this said "likely not fitted". It rested only on stock
software, the same kind of evidence that wrongly ruled out the microphone. See HW-FINDINGS.md, "Absence claims,
re-graded". No public Y2 board photo turned up.)

**Y2Linux.** Powering the block on is small, about 60–120 lines:
- add `Y2_CONN_GPS 2` to `y2_wmt_function` (wmt.c:165 rejects it today);
- turn VCN28 on first;
- send `{1,6,2,0,2,1}`;
- expose STP channel 2 as a character device.

A position fix is blocked, though. MTK's MNL engine runs on the host as a closed Android library (inferred). The
chip sends MNL binary over the device, not NMEA.

## R2 RDS: the stock kernel has a complete RDS path, but the Innioasis UI never shows it

**How RDS data reaches the host (stock-code).**
- Turn on (`mt6627_RDS_enable`@c03ea914): write reg 0x80 = 0x0006 (RDS_CFG0, buffer threshold), then reg 0x63 |=
  0x0010 (MAIN_CTRL RDS bit).
- Turn off: reg 0x63 &= ~0x0010.
- `mt6627_RDS_BlerCheck` is a no-op on MT6627. The BLER check interval is 5000 ms.
- Data arrives unsolicited on STP channel 1 as event packets `04 0d len_lo len_hi payload`. In
  `fm_event_parser`@c03e64e4, the jump-table entry for op 0x0d is at c03e6804. It memcpys the payload into the RX
  context at +0x88 and calls the RDS callback. It then raises event bit 1<<13 and requires the payload to fit the
  0x80-byte STP read, so one packet holds at most 10 groups.
- Payload format, per `rds_parser`@c03e1ca8 (groups = (len−4)/12, via umull 0xAAAAAAAB, lsr 3):
  - `u16 sin, u16 cos`, then N groups of `{u16 blkA, blkB, blkC, blkD, cbc, crc}`;
  - `crc` holds the good-block bits: A=0x08, B=0x04, C=0x02, D=0x01.
- No register polling is needed. The interrupt masks 0x6a and 0x6b = 0x21 (STC|RDS) are already written after every
  tune, by both stock and Y2Linux `fm_rampdown`.
- Delivery to userland: `read(/dev/fm)` (`fm_ops_read`→`fm_rds_read`) copies a 0x2b0-byte decoded `rds_t`. Its event
  word is at +0x22a (PS=0x08, RT=0x40, AF=0x80).
- RDS ioctls: `FM_IOCTL_RDS_ONOFF`, `RDS_SUPPORT` (hard-wired to 1 at c03d7bb8), `RDS_BC_RST`, `RDS_GROUPCNT`,
  `RDS_GET_LOG`, `GETBLERRATIO`, `GETGOODBCNT` and `GETBADBNT`.
- Userspace: `libfmmt6627.so` (`COM_read_rds_data`, `COM_get_ps`, `COM_get_rt`, `COM_active_af`) and `libfmjni.so`.

**The stock apps (stock-code, dex call graph).**
- The Y2's own FM screen is `com.innioasis.y1.fm.FmRadioService` in `MyLauncher.apk`. It calls only these
  FMRadioNative methods: opendev, closedev, powerup, powerdown, tune, setmute, setStereoMono, switchAntenna and
  autoscan. It never calls readrds, getPS, getLRText, rdsset or isRDSsupport. **The stock Y2 UI shows no RDS.**
- MTK's `FMRadio.apk` (com.mediatek.FMRadio, which has a LAUNCHER activity) is installed. Its RDS thread calls
  readrds, getPS, getLRText and activeAF, so it would show station name and radio text if it were started, for
  example with `am start`.

**What a Y2Linux RDS change would take.** The driver is a sysfs group, not V4L2 (fm.c:7).
- In `y2_fm_receive`, keep `op==0x0d` payloads in a small kfifo of 12-byte groups.
- Turn RDS on after power-up: `fm_write(0x80,6)` and `fm_set_bits(0x63,0x10,0xffef)`. Turn it off at power-down, and
  clear the fifo on tune.
- Expose the groups as a binary sysfs attribute, or as a decoded `rds` attribute (PI, PS, RT).
- Size: about 100–150 kernel lines plus host tests, about 250 lines of decoder (groups 0A/0B PS, 2A/2B RT, PI, PTY)
  in the platform, and a small Reborn change to show the name.
- It cannot be tested on the owner's first-revision player.

## R3 BLE: very likely supported (stock config and stack code), not yet shown on the air

- The stock BlueAngel config `libbtcusttable.so` `g_config_table` has **`LESupport=1`**, LE scan, connection and
  supervision parameters, `SSPSupport=1` and `30HSSupported=0`.
- `mtkbt` includes a HID-over-GATT host, with LE scan and advertising handling and `hogpptstest`.
- `android.hardware.bluetooth_le.xml` is installed. `btconfig.xml` disables only SIMAP, the LE proximity profiles
  PRXM/PRXR, FTP, BPP, BIP and DUN.
- Y2Linux connectivity08 measured HCI version 6 (Bluetooth 4.0), manufacturer 70, page 1 OK and page 2 status 0x30.
  The evidence says LE is "reported", but no LE feature bytes or LE command results were captured.
- Side finding: 3.2.8's `libbluetoothdrv.so` (17,684 B, against 9,432 B in the Updater CE base) adds an A2DP
  "bitpool iop" interop table.

**Verdict:** the controller and stock stack expect LE (stock-code + config). LE on the air is unproven (inferred).

**What BLE remotes would need:**
- `BR2_PACKAGE_BLUEZ5_UTILS_PLUGINS_HOG=y`, which is not set in `y2_production_defconfig`. `CONFIG_UHID=y` and
  `CONFIG_BT_LE=y` are already on.
- LE pairing and trust in the platform, with auto-reconnect.
- Reborn mapping of the consumer-control keys, if they are not already mapped.
- Size: small to medium.

## R4 brief

- **/dev/ampc0** is char 151:0 (`glRegisterAmpc`@c044cabc, `MKDEV(0x97,0)`, "ampc0", `mt6620_ampc_fops`). It is the
  Wi-Fi driver's Bluetooth-over-Wi-Fi (BT 3.0+HS AMP) channel, `gl_bow.c`. It is unused because
  `30HSSupported=0`.
- **Wi-Fi Direct** is real in software: the kernel P2P FSM (`p2pInit`, `glRegisterP2P`, `mtk_p2p_cfg80211_*`,
  `p2p%d`), `wpa_supplicant` with 51 `P2P_*` commands, `ro.mediatek.wlan.p2p=1`, the `p2p0` interface, the overlay
  config and the feature XML. No Innioasis app uses it, and it has not been tested on a player.
- **FM board-revision clue.** The FM code is identical in every kernel, and the gating is the static property
  `ro.innioasis.y2.fm=1`: no hardware is detected. New finding: with no wired headset in, the launcher's
  `FmRadioService.d` (initDevice) calls `switchAntenna(1)`, the **short antenna** ("Error while trying to switch to
  short antenna"). The headset state comes from `B/j.a`, set in `StateBarService.updateHeadset`. On the chip this is
  reg 0x61 bit 4: 1 = short, 0 = long (`mt6627_SetAntennaType`@c03e90a4). Y2Linux never sets that bit, so it always
  uses the long, headset antenna. **Tested 2026-12-11 on a later-revision player (stock FM works): no change seen.**
  A lab kernel (debugfs raw register access) wrote reg 0x61 with `m 61 ffef 0010` (short) and `m 61 ffef 0000` (long), and
  `signal` was the median of 9 reads on six strong stations, one run, long first. With headphones in the two settings
  were 0 to 1 dB apart (-64 to -80 dBm; 28 scan hits long, 26 short). Without headphones both read -96 to -102 dBm (3
  scan hits on both). Caveats: the reg 0x61 value was not read back, so the write is not confirmed (the call's result
  was not logged either); the run was not repeated in the other order; stock FM without headphones was not used as a
  control. The result is consistent with the headphone cable being the only antenna on that board, which makes the
  earlier guess of a short-antenna path on later boards unlikely, not disproved. The first-revision player has no FM
  hardware at all (maintainer, Y2Linux #172), so the bit cannot help there either; no first-revision unit was tested.
  Raw data: `docs/radio-lab-data/antenna.txt` in the private workspace (not in this repo).

## Not determined

- Whether a GPS antenna or SAW is fitted.
- The LE feature bits.
- Whether CONSYS sends RDS packets without any further enable step. Stock does nothing more.
- The exact board difference between revisions.

## On-player checks for later

1. **GPS, stock Android, as root.**
   - `ls -l /dev/stpgps` should show c 191,0.
   - `getprop init.svc.mnld` should be stopped or empty.
   - `timeout 3 cat /dev/stpgps >/dev/null; dmesg | grep -E 'GPS_open|gps lna|LNA'` should show "WMT turn on GPS OK" and
     "host gps lna pin not defined".
   - An RF test needs an MT6582 KK `mnld`, `libmnlp_mt6582` and MTK `gps.default.so` from another device. Use a test
     app outdoors for 15 minutes. Satellites in view with C/N0 > 25 dB-Hz mean the RF path is fitted. Every C/N0 at 0
     means it is not.
2. **RDS, stock Android, later-revision player.**
   - `am start -n com.mediatek.FMRadio/.FMRadioActivity`, tune a strong RDS station, and watch for the station name.
   - `dmesg | grep RDSC` should show `BLOCK:` lines.
3. **RDS, Y2Linux, later-revision player.** Use a test module that writes reg 0x80=6 and sets 0x63|=0x10, then logs
   op 0x0d payload lengths and the crc bits.
4. **Antenna, Y2Linux.** Done 2026-12-11 on a later-revision player with the lab command `m 61 ffef 0010`: no change
   seen, see R4 above. Only worth repeating to close the caveats there (read reg 0x61 back, run the other order, stock FM
   as control). The first-revision player has no FM hardware.
5. **BLE, Y2Linux.**
   - `btmgmt info` should list `le` under supported settings.
   - `hcitool cmd 0x08 0x0003` reads the LE features.
   - `bluetoothctl` → `menu scan` → `transport le` → `back` → `scan on` should list BLE advertisers.
