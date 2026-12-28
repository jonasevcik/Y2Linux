# y2-asr

Offline speech recognizer for Voice Search: [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache-2.0) with
ONNX Runtime (MIT) and [ZIPA](https://github.com/lingjzhu/zipa) small (CC BY 4.0), a model that hears any language and
writes the sounds it heard in the phonetic alphabet (IPA). The program keeps the model loaded and answers one request
per input line. Reborn compares the sounds with the names in the library (`crates/reborn-core/src/voice_sounds.rs`).

```
y2-asr <model folder> [threads]
stdout  READY                       once, after the model is loaded
stdin   <path of a 16 kHz mono 16 bit WAV, at most 30 s>   or QUIT
stdout  OK <sounds>                 IPA with no spaces, may be empty
        ERR <reason>                a failed request; the program keeps running
```

If the model cannot be loaded there is no `READY`: one `ERR <reason>` line, exit status 1.

The model folder holds `model.int8.onnx` and `tokens.txt` (71 MB): ZIPA small, CR-CTC, int8. They come unchanged
from the sherpa-onnx release asset `asr-models/sherpa-onnx-zipa-small-crctc-multi-lang-int8-2026-02-12.tar.bz2`
(57,346,412 bytes, sha256 `2f8bae9c638dc828231ccc49a806bc7684c5b3d0c1e40893266789ecd88b8e0a`; files
`d22fa851…` and `f8e042a0…`). That archive has no licence file and was replaced once under the same name
(2026-12-05), so Reborn downloads the two files from its own release asset, with a `LICENSE` that credits ZIPA's
authors (Zhu, Samir, Chodroff and Mortensen) and holds the CC BY 4.0 text. The sherpa-onnx commit pinned below already
loads this kind of model (`model_config.zipformer_ctc`).

## Distribution

The image does not carry the program (26 MB): Reborn downloads it, like the speech model, when Voice Search is
turned on for the first time (Settings, Customize, Buttons). It fetches one file over HTTPS, checks it against the
size and sha256 pinned in `crates/reborn-platform/src/voice/download.rs` and moves it to
`/data/system/voice/y2-asr-2` in one rename. A `/usr/bin/y2-asr-2` in the image takes precedence. The release
`y2-asr-2` of this fork holds the program and the model archive (`zipa-small-int8.tar.bz2`); its tag is the source
commit. A new build means a new release asset and new pins. The name carries the build. Reborn deletes what the English
build `y2-asr-1` left (`/data/system/voice/y2-asr` and its `model` folder) when it starts.

## Build

`build.sh` runs inside a container that has the Buildroot SDK (the `y2linux-build` image, `$SDK` = the
`y2-build/buildroot/host` of a full image build), with these mounts: the sherpa-onnx checkout at `/sherpa`
(read-only, detached at the pinned commit; the script refuses any other), this folder at `/asr` (read-only), a
scratch volume at `/work` and the output folder at `/out`; `OUTNAME` names the file. The author's workspace wraps
that in `devenv/cross-asr.sh <out>`. The build is not reproducible (apt cmake, dependencies fetched at
configure time), so a recorded sha256 names the binary that was tested. sherpa-onnx is pinned at commit `bac966d783e45b7661235bae406a0a38232cb3c4`. Its configure step
downloads eleven dependencies, among them ONNX Runtime as a prebuilt static library (`onnxruntime-linux-arm-static_lib`
1.28.2, hash pinned by sherpa-onnx). That does not fit the source-only package policy, so there is no Buildroot
package yet.

Without the SDK, the image's own Bootlin toolchain (`armv7-eabihf--glibc--stable-2026.08-1`, the one
`tools/production/toolchain_sources.py` pins) works as `$SDK` as well, and every folder can be moved with a variable
(`SHERPA`, `ASR`, `WORK`, `OUT_DIR`): build `y2-asr-2` was made that way in an amd64 Debian container, with `cmake`
and `ninja-build` from apt. Under `qemu-arm-static -L <toolchain sysroot>` it loads the model and answers sherpa-onnx's
`test_wavs/en.wav` with the same sounds as sherpa-onnx 2.0.4 on a computer.

| Build | Model | Bytes | sha256 |
|---|---|---|---|
| `y2-asr-1` | Moonshine tiny English (branch `voice-search`) | 26,226,244 | `2a602531761b26417c9fb64266fe8724a1981b1f5d4f09f35decbdab47116678` |
| `y2-asr-2` | ZIPA small | 26,242,628 | `1a1e0a0f1df5b944d8775175f69984036faf97f014f3ef88058e8263edc62dc5` |

## Measured on a Y2 (Linux 6.18, four Cortex-A7 cores, 2 and 4 threads)

Build `y2-asr-2` with ZIPA, in Reborn with 4 threads (2026-12-17 and 18): the model loaded in 13.6 s (one start), and
31 spoken phrases (median 2.8 s long) were recognized in 1.9 s at the median, 3.0 s at the slowest. Its memory was not
measured; under Android, Classy measured 122 MB resident (140 MB peak) and 18–21 s to load
(<https://github.com/ClassyPlayer/Classy/pull/242>).

Build `y2-asr-1` with the English model:

| | |
|---|---|
| Binary | 21 MB stripped, static ONNX Runtime and libstdc++, no executable stack |
| Model load | 4.4 s |
| Memory | about 84 MB resident after load (131 MB peak while loading) |
| 3.4 s phrase | 1.8 s with 2 threads, 1.45 s with 4 threads |
| 2.8 s phrase | 1.35 s with 2 threads, 1.1 s with 4 threads |
