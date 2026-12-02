# W — Click wheel controller (stock-firmware RE, 2026-12-02)

Offline only: nothing ran on a player. Sources are the five public stock Y2 releases in
`y1-community/y1-stock-rom` (3.1.7, 3.2.0-fm, 3.2.1, 3.2.4-fm, 3.2.8-fm; boot.img only), plus
`y1-community/updater-ce-neo/firmware/rom_y2` (3.2.0-fm), and Classy (`ClassyPlayer/Classy`, tools/y2_wheel).

How the evidence was made:
- The kernels were rebuilt with symbols from their own kallsyms (54,692 symbols; the addresses match those
  Y2Linux recorded, e.g. `tpd_resume` 0xc04a3088).
- The ARM code was disassembled with capstone; the 8051 images with a small table-driven disassembler.
- The scripts are in [tools/](tools/) (`kallsyms.py`, `dis.py`, `wheelfw.py`, `d8051.py`); their outputs can be
  regenerated from the public images.

Addresses below are stock 3.2.8-fm. The driver is identical in 3.2.x, and only shifted in 3.1.7.

## W1. Identity
- The chip is the SPT511x family; Classy and ciwlx say SPT5115S. It has an 8051 core, about 4 KB of flash and
  an EEPROM.
- "APT32F" is only the stock I2C driver name. The kernel's flash API is `spt511x_*` (0xc04a4e38–0xc04a582c).
- Verified: the embedded images are 8051 code (reset LJMP 0x02EE, Keil C51 startup, XDATA SFRs at 0xC0xx–0xC8xx).

## W2. A second I2C address: 0x60 is the programming port, and stock reflashes at every boot
- The stock `i2c_board_info` has `APT32F`@0x51, `UPDATE`@0x60, `dummy_eeprom`@0x50 and `CAM_CAL_DRV`@0x36.
- `update_probe` (0xc06e0948) runs at every boot. It pulses reset, then calls `spt511x_firmware_update`
  (0xc04a582c), which works like this:
  1. `asu_connect`, then `unlock`, both over 0x60 (`apt_read/write_interface` use 16-bit addresses).
  2. Read 17 bytes of EEPROM at 0x1100. If they differ from the kernel's tag: chip erase, write 0xF58 bytes from
     `spt511x_firmware`, verify, then erase 0x1100 and write the tag.
  3. Read 0x80 bytes of EEPROM at 0x1080. If the first 0x30 differ from `spt511x_config`: erase 0x1080 and write the
     0x30-byte config.
  4. `spt511x_reboot_soft`.
- **So every boot of a stock release writes that release's wheel firmware into the chip, including a downgrade.**
  Y2Linux never flashes, so a player keeps whatever stock last wrote, or Classy's patched build.

## W3. Wheel firmware by stock release (verified: the CRC-32 of the image equals its tag)
| Stock release (kernel build date) | Firmware tag | Image size |
|---|---|---|
| 3.1.7 (Jun 1 2026) | `20251218_b9cdb6ae` | 0xEF3 |
| 3.2.0-fm (Aug 13), 3.2.1 (Aug 14), 3.2.4-fm and 3.2.8-fm (Aug 19) | `20260810_74c50539` | 0xF58 |

- The config tag `20231121_9b4ced64` is the same in all releases. It is the CRC of the 0x30-byte `spt511x_config`:
  records `[addr_lo, addr_hi, value, 0x5A]`, ending in 0xAA. The config sets XDATA C101=00, C103=12, C10B=00,
  C10C=B7, C205=40, C200=41, C201=41, C21E=25, C21F=03 and C003=02.
- reg6 reads 0x01 on **both** firmwares (the init routine writes it), so Y2Linux's "firmware 1" can't tell them apart.
- **Read-only way to tell them apart:** read reg 10. 20251218 answers 0xFF (out of range); 20260810 answers 0–3;
  Classy's patched build has a marker in reg 9 (0xA6).
- **Classy's patcher can't apply to 20260810.** Its signature bytes (0x0DD3/0x0E5B) aren't in the image: the
  register file moved from RAM 0x75 to 0x79 and the handler now sits at about 0x0E38/0x0EC0. Classy's helpers at
  0x0F00/0x0F40 also overlap the new code, which ends at 0xF58; only 168 bytes are free up to 0x0FFF. A port to
  20260810 means new offsets everywhere.

## W4. Register map (8051 RAM base + reg; host reads and writes auto-increment from the pointer byte)
| Reg | 20251218 (RAM 0x75+) | 20260810 (RAM 0x79+) | Meaning (verified in firmware code) |
|---|---|---|---|
| 0 | AA | AA | ID, rewritten on every active scan |
| 1 | 55 | 55 | "valid"; the stock kernel checks reg1 == 0x55 |
| 2 | 3 | 3 | Event class. The firmware only ever writes 3 (rotation) |
| 3 | 0 | 0 | Never written by the Y2 firmware (the Y1 button bitmask) |
| 4 | 1 / 3 | 1 / 3 | Rotation direction. **Codes 2 and 4 (PAGEUP/PAGEDOWN) are never sent** |
| 5 | mode | mode | 0 normal, 1 sleep (the chip clears it to 0 as it sleeps), 2 test |
| 6 | 01 | 01 | Rewritten to 01 on every scan. Stock writes 0x55/0 for "charger present", but the firmware never uses it (a no-op) |
| 7/8 | pad mask | pad mask | In test mode: 16-bit pad mask (RAM 61h:62h), low/high |
| 9 | — (0xFF) | **command** | **New: write 1/2/3 to set the touch threshold to 3000/5000/7000 (variable 5Dh:5Eh, default 3000); the chip clears it after applying** |
| 10 | — (0xFF) | **level** | **New: the current threshold level 1–3 (0 = default 3000)** |

- 20251218 compares pad signals with a fixed 3000 (0x0A1D). 20260810 compares with the variable at 0x0A82.
- Startup clears only IRAM 0x01–0x7F. Regs 7–10 of 20260810 (RAM 0x80–0x83) are not zeroed at reset.
- **In test mode** the firmware skips step generation. It copies the mask to reg7/8 and pulses the interrupt on
  every mask change, with the stale r2/r4 from the last rotation. Any kernel driver then emits a stale step key per
  mask change; this is the "repeats the last step key" Classy saw.
- **Sleep (reg5 = 1):** scanning and the I2C interrupt go off and the chip enters low power. A timer wakes it to
  check a hardware touch flag (XDATA C81E bit 1). On a touch it wakes fully and **pulses the data-ready line**
  (0x0B5B → 0x0899). So wake-on-touch looks firmware-supported (inferred from code, not tested). As a product feature it is
  NOT-PLANNED (Y2Linux #71); this is only a fact about the chip.

## W5. Stock "Click Wheel Sensitivity" (3 levels) is host-side
- `tpd_sensitivity_write` (0xc04a35c0) accepts 1–3 into driver state (+0xb4) and **never writes the chip**.
- `touch_event_handler` (0xc04a39c0) thins out the step keys using tables at 0xc0754c94:
  - Level 1: every tick is a key.
  - Level 2: weight 3, window 120 ms.
  - Level 3: weight 2, window 180 ms.
  - An accumulator emits a key at > 4 and subtracts 5; a direction change or a gap longer than the window emits
    at once.
- **No stock kernel writes reg 9.** `tpd_write_byte`'s only callers are resume (reg5=0), suspend (reg5=1),
  `testAdcCh` (reg5=2/0) and the event thread (reg6 charger flag). So the firmware's real threshold setting has
  shipped unused since 20260810.
- Other stock attributes:
  - `tpd_testAdcCh`: write non-zero sets reg5=2 and a flag; read gives the cached mask, or "Not in test mode".
  - `tpd_keys_enable`: lets the event thread read frames while the driver's suspended flag is set, so the wheel can
    work with the screen off.

## W6. Interrupt, buttons, reset (stock wheel probe, 0xc06e09e4)
- Wheel data-ready: GPIO55 with pull-up, EINT55, **rising edge, no hardware debounce**. Polarity was checked via
  `mt_eint_registration` → `mt_eint_set_polarity`. Y2Linux uses the falling edge.
  - With a pull-up the chip pulls the line low (0x0899: P0.4 low, then a timer), so stock fires at the end of the
    pulse.
  - This may explain the "bounced data-ready edges" Reborn de-duplicates within 8 ms (`input.rs:22-25`). Not
    verified.
- **Front buttons are interrupts in stock (B4, found here).** The OK key is GPIO/EINT 54 (debounce 0x10); keys 1–4
  are GPIO/EINT 6, 7, 9 and 10 (debounce 0x20). All are falling-edge with pull-ups, handled by
  `kpd_{ok,1..4}key_eint_handler`. GPIO number = EINT number. This answers Y2Linux's open "GPIO→EINT mux" question.
  Interrupts would replace the 20 ms `gpio-keys-polled` loop. Wake stays on Power only: waking by other buttons is
  NOT-PLANNED (Y2Linux #71).
- Reset: GPIO56 pulse in the probe: high, 10 ms low, high.
- Stock reads every register in its own write-then-read transaction (MTK WRRD flag 0x1800).

## W7. Review points for Y2Reborn PR #241 (`wheel-test`)
1. Test mode works on both stock firmwares. Name the chip SPT511x in the docs and comments; "APT32F" is only the
   driver name.
2. In test mode the kernel will emit stale KEY_UP/KEY_DOWN on every mask change. The screen already ignores wheel
   keys; say so in the docs and the Y2Linux follow-up.
3. Late wake is handled: a frame with `valid == false` doesn't re-arm. Classy's 1 s hold after screen-on (#210,
   a GPU stall on stock) is cheap insurance against writing during the chip's reset/boot window. Optional.
4. The "For a production setup" section could add, for a driver-owned interface:
   - reg-10 firmware detection;
   - the reg-9 threshold;
   - wake-on-touch;
   - dropping the reg6 charger flag (stock sends it, the firmware ignores it).

## W8. What an absolute wheel (`EV_ABS`) would need
- **Stock firmware with test mode, no flashing.** The 15-pad mask gives about 30 positions a turn (single and
  double pads), touch/lift and two-finger detection, against 9 step keys a turn from the firmware.
  - The kernel driver would compute steps from the mask and suppress the stale keys.
  - Unknown: the battery cost of test mode, and whether test mode stops the idle sleep.
- **Patched firmware (Classy-style).** 600 steps a turn from raw pad signals.
  - It needs a flasher over 0x60 and a re-port to 20260810, or flashing 20251218+patch, which downgrades the
    threshold feature.
  - A failed flash can leave the wheel dead. Stock's next boot would reflash it, but only if the player can boot
    stock.

## On-player checks for later (read-only unless stated)
- Read regs 0–10 in one transaction:
  `i2ctransfer -y 0 w1@0x51 0 r11` (the bus number from `/sys/bus/i2c/devices/*-0051`).
  - Expect `aa 55 .. .. .. 00 01 ..`.
  - reg10 = ff → 20251218; 00–03 → 20260810.
- Threshold (a write, reversible): write reg9 = 2 and check that reg10 becomes 2 and a light touch stops
  registering. Write reg9 = 1 to go back to 3000. The value doesn't survive a chip reset; the init table loads 3000.
- Interrupt edge: compare events per detent with EINT55 on rising vs falling.
- Wake-on-touch: write reg5 = 1, touch the wheel, and watch GPIO55 (`/sys/kernel/debug/gpio` or an EINT count).
