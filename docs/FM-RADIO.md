# FM radio on the Y2

Status: **in Beta 9.3.26 (2026-11-12; owner test builds 249 and 250 before it).** FM has
played on one player, a first-revision Y2 that receives no stations; nobody has confirmed reception under Y2Linux
yet. This page says who can use it, how, and what is known.

## Which players

The Y2's radio chip contains an FM tuner in every unit, but not every unit can receive with it.

| Your Y2 | FM |
|---|---|
| A later revision (the stock software's FM radio found stations on it) | Supported: this is the player FM is for |
| The first revision (the stock FM radio never found a station) | The tuner switches on and tunes, but only noise arrives. No software can change that: hide FM (below) |

If you do not know which you have, try a search. It takes a few seconds and harms nothing.

## Setting it up

FM needs two small files of MediaTek's from the same `system.img` that Wi-Fi and Bluetooth need (the Innioasis Y2
firmware package v3.2.0). Y2Linux may not hand them out.

- **A new installation** takes them along when you copy `system.img` into the **Firmware** folder
  ([INSTALL](INSTALL.md)).
- **A player that was set up before FM arrived** has Wi-Fi and Bluetooth but not these two files, and the player
  deleted its copy of `system.img` back then. Make a folder named **Firmware** on Internal Storage (or the SD
  card) and copy `system.img` into it once more. Within a minute the player takes the two files and deletes the
  copy; Wi-Fi and Bluetooth are not interrupted. Until then FM Radio says "Needs the tuner firmware".

## Using it

- **Radio** on Home now opens as **FM Radio** and **Internet Radio**. (On a player without FM, or with FM hidden,
  Radio is the internet stations as before.)
- Plug in **wired headphones**: their cable is the antenna, also when the sound goes to Bluetooth.
- **Search for Stations** goes through 87.5 to 108 MHz (from 76 MHz with Wide Band, below) and lists what it finds
  by frequency. **Search Again** is on the FM Tuner page, the list's first row; search again in another place.
- A station plays like any radio station: the volume, the outputs and Favorites work as usual, and it keeps
  playing with the screen off.
- **Station names and radio text** come over RDS while you listen with the screen on. A name takes a few seconds the
  first time, is remembered, and then stands for the frequency in the list and in Favorites. Radio text shows on Now
  Playing. A station that sends RT+ (RadioText Plus, which tags the artist and the title inside its radio text) shows
  "Artist – Title" there instead of the whole text, which is often an ad; without RT+, or while it names no title,
  the radio text is shown. Weak stations may send neither.
- **Station Info** (hold Select on a station, or Now Playing's menu) shows the frequency and what the station told:
  its kind of programme (RDS PTY, and PTYN where it sends one), and its country when it sends its country code (or
  another station of its first code digit did, or its broadcaster was found under one). With Wi-Fi on, a station
  whose broadcaster publishes RadioDNS information (the same lookup that finds its logo) also gets a description, a
  website, genres and a country from it; RDS wins where both say something. Nothing is asked for without Wi-Fi, and a
  station that says nothing shows only its frequency.
- **FM Tuner** (the first row of the station list) opens a page with Tune Manually, Search Again, **Mono** (forces
  mono, which takes some hiss out of a weak station) and **Wide Band** (the search starts at 76 MHz, the lower limit
  in Japan instead of 87.5 MHz; search again after changing it). Now Playing's menu has Play in Mono as well.
- **Tuning by hand** (Tune Manually, or Tune in Now Playing's menu): the wheel moves along the frequencies and the
  tuner follows once it rests; Previous and Next go to the listed station before and after; Select saves the
  frequency in the list, where later searches keep it, or takes it out; Back closes it.
- FM stops when the player goes to sleep by the Power button, and does not come back by itself after the wake.

## Hiding FM

On a player that receives nothing, FM Radio is only in the way.

- The page of a search that found no station has **Hide FM Radio**.
- Holding Select on **FM Radio** in Radio offers **Hide FM Radio** too.
- While it is hidden, Radio's last row, **Show FM Radio**, brings it back.

## What was checked, and what was not

On a first-revision Y2 (test builds 249 and 250): the tuner switches on and reports the right chip, tunes across
the band, and reads a signal level (−102 to −107 dBm everywhere: noise); its sound arrives as a steady stream; the
search runs and saves its result; a station plays in Reborn; pausing switches the tuner off after three seconds
and resuming switches it on again; Wi-Fi and Bluetooth keep working beside it. The commands the driver sends are
the stock firmware's, compared byte for byte in an emulator.

The search on the first-revision player listed one or two frequencies that are probably not stations.

On a later-revision Y2 (2026-12-11): stations are received; of 32 search hits 23 sent RDS, with names within
one to three seconds; RDS kept its full rate while FM played over Bluetooth, without dropouts by ear; forced mono
was heard to hiss a little less; the band from 76 MHz tunes without errors (only noise was heard there). The headphone cable
is the only antenna: the chip's short-antenna setting changes nothing on this board, and without headphones nothing
is received. A USB cable adds a lot of signal. The DAC's unused clock output raises the noise at 101.6 MHz by 6 to
7 dB.

Not checked: reception below 87.5 MHz, sleep with FM playing, long listening and battery use with RDS.

## The kernel's controls

Root only, in `/sys/devices/platform/18070000.connectivity/fm`: `power`, `frequency` (kHz), `signal`, `seek`, `scan`,
`state`; `rds` (write 1 or 0; read one `sequence A B C D good-blocks` line per received group), `mono` (1 forces it),
`band` (the lower limit, 87500 or 76000) and `chip_temp` (the combo chip's sensor, °C, with the tuner on).

How it was built (November 2026): [plan and results](https://github.com/SchulzCode/Y2Linux/blob/docs-archive-2026-12/docs/planning/BETA-8-FM-PLAN.md).
