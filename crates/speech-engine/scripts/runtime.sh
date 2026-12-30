#!/usr/bin/env bash
# Fetches the speech runtime the program is linked with, checks it, and writes
# down how to build with it. Needed for `model`, the crate's one feature:
#
#   bash crates/speech-engine/scripts/runtime.sh <windows-x64|windows-arm64|macos-arm64|linux-x64|linux-arm64> <folder>
#   cargo build --release -p floti-speech-engine --features model --config <folder>/cargo.toml --target <its target>
#
# The libraries are sherpa-onnx's own static ones, with ONNX Runtime among
# them. Left to itself, the build script of its crate downloads them without
# checking them.
#
# The program asks nothing of the computer but its system: the C++ runtime is
# linked in on Windows, and on Linux everything is.
set -euo pipefail

version=2.0.4 # the crate's, in Cargo.toml
case ${1:-} in
  windows-x64) target=x86_64-pc-windows-msvc library=win-x64-static-MT-Release-no-tts-lib
    sha256=3cc576a557948d327cbc5fac0892917a5923fb59c9d1ed6b075398a092bbfaf1 ;;
  windows-arm64) target=aarch64-pc-windows-msvc library=win-arm64-static-MT-Release-no-tts-lib
    sha256=9ce0355e37e3ea7082cf22a34e46435ca3e82c030c0af24ae4e767791e11248c ;;
  macos-arm64) target=aarch64-apple-darwin library=osx-arm64-static-no-tts-lib
    sha256=c59422852f4af8d8efbc797785b9e0c0b09c973b2fc01020b375f33b08e71d2c ;;
  linux-x64) target=x86_64-unknown-linux-gnu library=linux-x64-static-no-tts-lib
    sha256=31bb4ea43502323c734f9203aa9ba3f15a6c605b8a9e303eabf9de36f310a562 ;;
  linux-arm64) target=aarch64-unknown-linux-gnu library=linux-aarch64-static-lib
    sha256=c0bf26fb6bee71201992fed8b331d5788041f95c5a38697f10d4926787502916 ;;
  *) echo "usage: runtime.sh <system> <folder>" >&2; exit 2 ;;
esac
mkdir -p "$2"
folder=$(cd "$2" && { pwd -W 2>/dev/null || pwd; })
name=sherpa-onnx-v$version-$library
archive=$folder/$name.tar.bz2

[ -f "$archive" ] || curl -sSfL --retry 5 -o "$archive" "https://github.com/k2-fsa/sherpa-onnx/releases/download/v$version/$name.tar.bz2"
if command -v sha256sum >/dev/null; then sum=$(sha256sum <"$archive"); else sum=$(shasum -a 256 <"$archive"); fi
[ "${sum%% *}" = "$sha256" ] || { echo "$archive is not the file it should be: its SHA-256 is ${sum%% *}" >&2; exit 1; }
(cd "$folder" && tar -xjf "$name.tar.bz2")
libraries=$folder/$name/lib

{
  echo "[env]"
  echo "SHERPA_ONNX_LIB_DIR = \"$libraries\""
  echo
  echo "[profile.release]"
  echo "strip = true"
  echo
  case $1 in
    windows-*)
      echo "[target.$target]"
      echo 'rustflags = ["-C", "target-feature=+crt-static"]'
      ;;
    linux-*)
      # The libraries were built where threads were a library of their own and
      # name its functions weakly, so the linker is told to take them.
      echo "[target.$target]"
      printf 'rustflags = ["-C", "target-feature=+crt-static"'
      for function in __pthread_key_create pthread_once pthread_self pthread_mutex_lock pthread_mutex_unlock \
        pthread_rwlock_rdlock pthread_rwlock_wrlock pthread_rwlock_unlock pthread_cond_timedwait sched_yield; do
        printf ', "-C", "link-arg=-Wl,-u,%s"' $function
      done
      echo ']'
      echo
      # In place of what the crate's build script says. That asks for the C++
      # library as a shared one, and the program would crash at its start.
      echo "[target.$target.sherpa-onnx]"
      echo "rustc-link-search = [\"native=$libraries\", \"native=$(dirname "$(realpath "$(g++ -print-file-name=libstdc++.a)")")\"]"
      printf 'rustc-link-lib = ['
      for each in sherpa-onnx-c-api sherpa-onnx-core kaldi-hmm-gmm-core kaldi-native-io-core kaldi-decoder-core \
        sherpa-onnx-kaldifst-core sherpa-onnx-fstfar sherpa-onnx-fstlookahead sherpa-onnx-fstngram sherpa-onnx-fst \
        kaldi-native-fbank-core kissfft-float onnxruntime ssentencepiece_core utf8proc stdc++; do
        printf '"static=%s", ' $each
      done
      echo ']'
      ;;
  esac
} >"$folder/cargo.toml"
echo "$target"
