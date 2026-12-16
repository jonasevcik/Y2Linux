# y2-asr

Offline speech recognizer for Voice Search: [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache-2.0) with
ONNX Runtime (MIT) and the Moonshine tiny English model (MIT). The program keeps the model loaded and answers one
request per input line.

```
y2-asr <model folder> [threads]
stdout  READY                       once, after the model is loaded
stdin   <path of a 16 kHz mono 16 bit WAV, at most 30 s>   or QUIT
stdout  OK <text>                   text may be empty
        ERR <reason>                a failed request; the program keeps running
```

If the model cannot be loaded there is no `READY`: one `ERR <reason>` line, exit status 1.

The model folder holds `encoder_model.ort`, `decoder_model_merged.ort` and `tokens.txt` (44 MB). They come
unchanged from the sherpa-onnx release asset `asr-models/sherpa-onnx-moonshine-tiny-en-quantized-2026-02-27.tar.bz2`
(29,858,559 bytes, sha256 `9ec31b342d8fa3240c3b81b8f82e1cf7e3ac467c93ca5a999b741d5887164f8d`); the `.ort` files are
already in that archive, no conversion. The archive's `LICENSE` says the English Moonshine models are MIT.

## Distribution

The image does not carry the program (26 MB): Reborn downloads it, like the speech model, when Voice Search is
turned on for the first time (Settings, Customize, Buttons). It fetches one file over HTTPS, checks it against the
size and sha256 pinned in `crates/reborn-platform/src/voice/download.rs` and moves it to
`/data/system/voice/y2-asr` in one rename. A `/usr/bin/y2-asr` in the image takes precedence. A new build means a new
release asset and new pins.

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

## Measured on a Y2 (Linux 6.18, four Cortex-A7 cores, 2 and 4 threads)

| | |
|---|---|
| Binary | 21 MB stripped, static ONNX Runtime and libstdc++, no executable stack |
| Model load | 4.4 s |
| Memory | about 84 MB resident after load (131 MB peak while loading) |
| 3.4 s phrase | 1.8 s with 2 threads, 1.45 s with 4 threads |
| 2.8 s phrase | 1.35 s with 2 threads, 1.1 s with 4 threads |
