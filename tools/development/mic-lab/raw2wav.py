#!/usr/bin/env python3
"""Wrap a y2_mic_lab mic.raw capture (S16_LE, interleaved) in a WAV header.

usage: raw2wav.py <capture.raw> <out.wav> [rate=16000] [channels=2]
"""
import sys
import wave


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    rate = int(sys.argv[3]) if len(sys.argv) > 3 else 16000
    channels = int(sys.argv[4]) if len(sys.argv) > 4 else 2
    data = open(sys.argv[1], 'rb').read()
    with wave.open(sys.argv[2], 'wb') as w:
        w.setnchannels(channels)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(data[:len(data) - len(data) % (2 * channels)])


if __name__ == '__main__':
    main()
