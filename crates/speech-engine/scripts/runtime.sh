#!/usr/bin/env bash
# Fetches the runtime the program is linked with, checks it, and writes down how
# to build with it. Needed for `model`, the crate's one feature:
#
#   bash crates/speech-engine/scripts/runtime.sh <windows-x64|windows-arm64|macos-arm64|linux-x64|linux-arm64> <folder>
#   cargo build --release -p floti-speech-engine --features model --config <folder>/cargo.toml --target <its target>
#
# It is ONNX Runtime as static libraries, built by the maker of sherpa-onnx, as
# Microsoft publishes none. Without this the build links nothing and fails.
#
# The program asks nothing of the computer but its system: the C++ runtime is
# linked in, on Windows and on Linux. glibc is not: it is LGPL, and Linux has it.
# So build on an old Linux: a program may ask for the glibc it was built with.
# The Linux libraries want the C++ library of GCC 14 too. The manylinux_2_28
# image has both, and speech-engine.yml builds there.
set -euo pipefail

# The one src/engine/layout.rs writes weights for, and third-party/ has the licences of.
version=1.32.0
case ${1:-} in
  windows-x64) target=x86_64-pc-windows-msvc library=win-x64-static_lib-MT-Release-$version.tar.bz2
    sha256=f4405f6b18ac08b20f16da437053c6edefb42b655a66cfe803d318de36c75e90 ;;
  windows-arm64) target=aarch64-pc-windows-msvc library=win-arm64-static_lib-MT-Release-$version.tar.bz2
    sha256=ac1e0128db472e9e613e54f904e844be14a8fca4a7df63a009eedbf7a7d2999b ;;
  macos-arm64) target=aarch64-apple-darwin library=osx-arm64-static_lib-$version.zip
    sha256=29a8e32619a9b2b227d4e19429d0c2a50dafa3f1b624b125a63fcab3d162ba7a ;;
  linux-x64) target=x86_64-unknown-linux-gnu library=linux-x64-static_lib-$version-glibc2_28-cxx11-abi.zip
    sha256=9c74214ca9046abffc61229103c37beae13ff5dffb9addcdf04bd472a4578ee3 ;;
  linux-arm64) target=aarch64-unknown-linux-gnu library=linux-aarch64-static_lib-$version-glibc2_28-cxx11-abi.zip
    sha256=731a0150054339b20832ae6ab3a29637f5a7e4a9b9855876ec33774b86809530 ;;
  *) echo "usage: runtime.sh <system> <folder>" >&2; exit 2 ;;
esac
mkdir -p "$2"
folder=$(cd "$2" && { pwd -W 2>/dev/null || pwd; })
archive=onnxruntime-$library
name=${archive%.zip}
name=${name%.tar.bz2}

[ -f "$2/$archive" ] || curl -sSfL --retry 5 -o "$2/$archive" "https://github.com/csukuangfj/onnxruntime-libs/releases/download/v$version/$archive"
if command -v sha256sum >/dev/null; then sum=$(sha256sum <"$2/$archive"); else sum=$(shasum -a 256 <"$2/$archive"); fi
[ "${sum%% *}" = "$sha256" ] || { echo "$archive is not the file it should be: its SHA-256 is ${sum%% *}" >&2; exit 1; }
if [ ! -d "$2/$name/lib" ]; then
  case $archive in
    *.zip) (cd "$2" && unzip -q "$archive") ;;
    *) (cd "$2" && tar -xjf "$archive") ;;
  esac
fi
libraries=$folder/$name/lib

{
  echo "[env]"
  echo "ORT_LIB_PATH = \"$libraries\""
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
      # In place of what the crate's build script says, which asks for the C++
      # library as a shared one. gcc_eh is what else would be asked of libgcc_s.
      echo "[target.$target.onnxruntime]"
      echo "rustc-link-search = [\"native=$libraries\", \"native=$(dirname "$(realpath "$(g++ -print-file-name=libstdc++.a)")")\"]"
      echo 'rustc-link-lib = ["static=onnxruntime", "static=stdc++", "static=gcc_eh"]'
      ;;
  esac
} >"$folder/cargo.toml"
echo "$target"
