#!/usr/bin/env bash
# Writes .cargo/config.toml so that sherpa-onnx goes into a static Linux program.
#   link-static-linux.sh <target> <folder of sherpa-onnx's static libraries>
#
# The crate's build script asks for the C++ library as a shared one, which
# turns a `+crt-static` program into half a dynamic one: it links, and crashes
# at its start. Cargo takes this list in place of what the script says.
set -euo pipefail
target=$1 libraries=$(cd "$2" && pwd)
cxx=$(dirname "$(realpath "$(g++ -print-file-name=libstdc++.a)")")
mkdir -p .cargo
{
  echo "[target.$target.sherpa-onnx]"
  echo "rustc-link-search = [\"native=$libraries\", \"native=$cxx\"]"
  printf 'rustc-link-lib = ['
  for name in sherpa-onnx-c-api sherpa-onnx-core kaldi-hmm-gmm-core kaldi-native-io-core kaldi-decoder-core \
    sherpa-onnx-kaldifst-core sherpa-onnx-fstfar sherpa-onnx-fstlookahead sherpa-onnx-fstngram sherpa-onnx-fst \
    kaldi-native-fbank-core kissfft-float onnxruntime ssentencepiece_core utf8proc stdc++; do
    printf '"static=%s", ' "$name"
  done
  echo ']'
} >.cargo/config.toml
cat .cargo/config.toml
