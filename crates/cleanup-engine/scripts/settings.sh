#!/usr/bin/env bash
# Writes down how to build the program, for `model`, the crate's one feature:
#
#   bash crates/cleanup-engine/scripts/settings.sh <windows-x64|windows-arm64|macos-arm64|linux-x64|linux-arm64> <folder>
#   cargo build --release -p floti-cleanup-engine --features model --config <folder>/cargo.toml --target <its target>
#
# It compiles llama.cpp, which its crate brings, and needs CMake and libclang;
# on Windows also Visual Studio's C++ tools, and on arm64 its clang-cl.
#
# The program asks nothing of the computer but its system: the C++ runtime is
# linked in, on Windows and on Linux. glibc is not: it is LGPL, and Linux has it.
# So build on an old Linux: a program may ask for the glibc it was built with.
#
# A model is useful only with the wide instructions of its processor: AVX2 on
# x64 and the dot product on arm64, without which the program does not run. The
# host looks for them first (crates/host/src/speech/cleanup/processor.rs).
set -euo pipefail

case ${1:-} in
  windows-x64) target=x86_64-pc-windows-msvc ;;
  windows-arm64) target=aarch64-pc-windows-msvc ;;
  macos-arm64) target=aarch64-apple-darwin ;;
  linux-x64) target=x86_64-unknown-linux-gnu ;;
  linux-arm64) target=aarch64-unknown-linux-gnu ;;
  *) echo "usage: settings.sh <system> <folder>" >&2; exit 2 ;;
esac
mkdir -p "$2"
folder=$(cd "$2" && { pwd -W 2>/dev/null || pwd; })
arm=armv8.2-a+dotprod

features=
[[ $1 != *-x64 ]] || features=+avx2,+fma,+f16c,+bmi2
[[ $1 != windows-* ]] || features=+crt-static${features:+,$features}
flags=
[[ -z $features ]] || flags="\"-C\", \"target-feature=$features\""
if [[ $1 == linux-* ]]; then
  # Where gcc_eh is (src/main.rs).
  flags="${flags:+$flags, }\"-L\", \"native=$(dirname "$(realpath "$(g++ -print-file-name=libgcc_eh.a)")")\""
fi

{
  echo "[env]"
  case $1 in
    windows-*)
      echo 'LLAMA_STATIC_CRT = "1"'
      echo 'CMAKE_MSVC_RUNTIME_LIBRARY = "MultiThreaded"'
      ;;
    macos-*)
      echo 'MACOSX_DEPLOYMENT_TARGET = "11.0"'
      # The program uses the processor alone.
      echo 'GGML_METAL = "OFF"'
      ;;
  esac
  case $1 in
    windows-arm64)
      # ggml's code for Arm is not for Microsoft's compiler.
      echo 'CMAKE_GENERATOR = "Ninja"'
      for each in CC CXX CMAKE_C_COMPILER CMAKE_CXX_COMPILER; do echo "$each = \"clang-cl\""; done
      echo 'CL = "-EHsc"'
      echo "GGML_CPU_ARM_ARCH = \"$arm\""
      ;;
    linux-arm64)
      # The crate asks for the plainest Arm there and lets nothing change that,
      # so each file's compiler gets the better one as its last word.
      printf '#!/bin/sh\nexec "$@" -march=%s\n' "$arm" >"$folder/compile.sh"
      chmod +x "$folder/compile.sh"
      for each in C CXX; do echo "CMAKE_${each}_COMPILER_LAUNCHER = \"$folder/compile.sh\""; done
      ;;
  esac
  echo
  echo "[profile.release]"
  echo "strip = true"
  if [[ -n $flags ]]; then
    echo
    echo "[target.$target]"
    echo "rustflags = [$flags]"
  fi
} >"$folder/cargo.toml"
echo "$target"
