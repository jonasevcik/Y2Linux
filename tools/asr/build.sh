#!/bin/sh
# Builds y2-asr for the Y2 (armv7 hf, NEON) with the Buildroot SDK. Runs inside the y2linux-build container;
# devenv/cross-asr.sh in the workspace starts it. Not part of the image build yet: sherpa-onnx fetches its
# dependencies (ONNX Runtime as a prebuilt static library, kaldi-native-fbank, eigen, ...) at configure time.
#
# Inputs (mounted by the wrapper, which also sets SDK; each folder can be moved with the variable in brackets):
#   $SDK     the cross toolchain: the Buildroot host dir (y2-build/buildroot/host; default /sdk), or the image's
#            Bootlin toolchain itself (armv7-eabihf--glibc--stable-2026.08-1). Both have
#            share/buildroot/toolchainfile.cmake and bin/arm-linux-strip; ninja comes from the SDK or from PATH.
#   /sherpa  sherpa-onnx checkout at SHERPA_ONNX_COMMIT, read-only ($SHERPA)
#   /asr     this folder (y2-asr.cc) ($ASR)
#   /work    scratch volume for the build tree ($WORK)
#   /out     where y2-asr goes (stripped), file name $OUTNAME (default y2-asr) ($OUT_DIR)
# The build tree in /work is kept between runs: after editing y2-asr.cc only that file is rebuilt. Delete the
# volume (y2asr-build) to start clean. Not reproducible: cmake comes from apt and the dependencies are fetched
# from the network, so a recorded sha256 identifies the binary that was tested, not a rebuild.
set -eu
SDK=${SDK:-/sdk}
SHERPA_ONNX_COMMIT=${SHERPA_ONNX_COMMIT:-bac966d783e45b7661235bae406a0a38232cb3c4}
SHERPA=${SHERPA:-/sherpa}
ASR=${ASR:-/asr}
W=${WORK:-/work}
OUT_DIR=${OUT_DIR:-/out}
for d in "$SDK/bin" "$SHERPA/sherpa-onnx" "$ASR" "$OUT_DIR"; do
  [ -d "$d" ] || { echo "build.sh: $d missing, run devenv/cross-asr.sh" >&2; exit 1; }
done
if ! command -v cmake >/dev/null 2>&1; then
  # The SDK's own cmake has no https support, so it cannot fetch the dependencies.
  apt-get update -qq >/dev/null && apt-get install -y -qq cmake >/dev/null
fi
# The Buildroot SDK brings ninja; a bare toolchain does not.
NINJA="$SDK/bin/ninja"
if [ ! -x "$NINJA" ]; then
  if ! command -v ninja >/dev/null 2>&1; then
    apt-get update -qq >/dev/null && apt-get install -y -qq ninja-build >/dev/null
  fi
  NINJA=$(command -v ninja)
fi
# A detached checkout: .git/HEAD holds the commit itself. Anything else is not the pinned source.
COMMIT=$(cat "$SHERPA/.git/HEAD" 2>/dev/null || true)
[ "$COMMIT" = "$SHERPA_ONNX_COMMIT" ] || {
  echo "build.sh: $SHERPA is at '$COMMIT', not the pinned $SHERPA_ONNX_COMMIT" >&2
  exit 1
}
if [ ! -f "$W/src/.commit" ] || [ "$(cat "$W/src/.commit")" != "$COMMIT" ]; then
  rm -rf "$W/src" "$W/bld"
  cp -a "$SHERPA" "$W/src"
  printf '\nadd_executable(y2-asr y2-asr.cc)\ntarget_link_libraries(y2-asr sherpa-onnx-core)\n' \
    >> "$W/src/sherpa-onnx/csrc/CMakeLists.txt"
  printf '%s' "$COMMIT" > "$W/src/.commit"
fi
cmp -s "$ASR/y2-asr.cc" "$W/src/sherpa-onnx/csrc/y2-asr.cc" || cp "$ASR/y2-asr.cc" "$W/src/sherpa-onnx/csrc/y2-asr.cc"
# Optimization comes from CMAKE_BUILD_TYPE=Release (-O3); the -mcpu/-mfpu flags below are repeated on purpose.
# CMAKE_SYSTEM_NAME must be Linux (the SDK toolchain file says "Buildroot"): sherpa-onnx picks its ONNX Runtime
# package by it.
cmake -S "$W/src" -B "$W/bld" -G Ninja \
  -DCMAKE_MAKE_PROGRAM="$NINJA" \
  -DCMAKE_TOOLCHAIN_FILE="$SDK/share/buildroot/toolchainfile.cmake" \
  -DCMAKE_SYSTEM_NAME=Linux -DCMAKE_SYSTEM_PROCESSOR=armv7l \
  -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
  -DCMAKE_CXX_FLAGS="-mcpu=cortex-a7 -mfpu=neon-vfpv4 -mfloat-abi=hard" \
  -DCMAKE_EXE_LINKER_FLAGS="-static-libstdc++ -static-libgcc -Wl,-z,noexecstack -Wl,-z,relro,-z,now" \
  -DSHERPA_ONNX_ENABLE_BINARY=OFF -DSHERPA_ONNX_ENABLE_JNI=OFF -DSHERPA_ONNX_ENABLE_C_API=OFF \
  -DSHERPA_ONNX_ENABLE_TTS=OFF -DSHERPA_ONNX_ENABLE_SPEAKER_DIARIZATION=OFF \
  -DSHERPA_ONNX_ENABLE_PORTAUDIO=OFF -DSHERPA_ONNX_ENABLE_WEBSOCKET=OFF -DSHERPA_ONNX_ENABLE_PYTHON=OFF \
  -DSHERPA_ONNX_ENABLE_TESTS=OFF -DSHERPA_ONNX_ENABLE_CHECK=OFF -DSHERPA_ONNX_ENABLE_GPU=OFF
cmake --build "$W/bld" --target y2-asr -j4
OUT=$OUT_DIR/${OUTNAME:-y2-asr}
"$SDK/bin/arm-linux-strip" -o "$OUT" "$(find "$W/bld" -type f -name y2-asr | head -n 1)"
sha256sum "$OUT"
