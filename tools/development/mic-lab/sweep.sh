#!/bin/sh
# Built-in microphone sweep on the player (development only). Needs y2_mic_lab.ko loaded, no playback and no FM.
# usage: sweep.sh <phase> [extra capture args]
#   phase quiet: stay silent near the player for each capture
#   phase speech: talk at about 20-30 cm for each capture (count "one, two, three ...")
# Each capture: 2 s, 16 kHz, stereo. Results: /tmp/mic-lab/<phase>/<mux>-<bias>-<gain>.{txt,raw}
set -eu
phase=${1:?phase: quiet or speech}
shift
d=/sys/kernel/debug/y2_mic_lab
out=/tmp/mic-lab/$phase
mkdir -p "$out"
cat "$d/out" >/dev/null
echo dump > "$d/cmd"
cat "$d/out" > "$out/dump-before.txt"
for mux in 0 1 4; do
    for bias in 1 0; do
        gain=3
        name=$mux-$bias-$gain
        echo "== $phase mux=$mux bias=$bias gain=$gain (2 s) =="
        sleep 1
        echo "capture mux=$mux bias=$bias gain=$gain rate=16000 ms=2000 stereo=1 $*" > "$d/cmd"
        cat "$d/out" > "$out/$name.txt"
        cat "$d/mic.raw" > "$out/$name.raw"
        grep -E '^(ch[01]|restore|dma|refused|error|no samples|RESTORE)' "$out/$name.txt" || true
    done
done
echo dump > "$d/cmd"
cat "$d/out" > "$out/dump-after.txt"
diff "$out/dump-before.txt" "$out/dump-after.txt" > "$out/dump-diff.txt" && echo "dump: same before and after" ||
    echo "dump: differences in $out/dump-diff.txt"
