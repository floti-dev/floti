# Speech runtime spike

Not part of Floti and not meant to be merged. It answers one question: can
Floti ship a local speech model, and a small language model for the cleanup, on
all five systems it ships for. `.github/workflows/speech-spike.yml` builds and
runs it on each.

```
speech-spike speech <model folder> [--threads N] [--expect <json>] <wav>...
speech-spike cleanup <gguf> [--threads N] <text>
```

One feature at a time, with `--no-default-features --features <name>`:

| Feature | What it links |
|---|---|
| `sherpa` | Parakeet through sherpa-onnx's own static libraries. `SHERPA_ONNX_LIB_DIR` names their folder; without it the crate downloads them unchecked. |
| `onnx` | Parakeet through ONNX Runtime's shared library, given with `--runtime`. Features and decoding are in `src/onnx.rs`. |
| `llama` | Gemma through llama.cpp, compiled by its crate. Needs CMake and libclang. |
| `v8` | V8 beside the rest, as in floti. Does not link on Windows or Linux: V8 brings LLVM's C++ library, sherpa-onnx needs the system's own, and both define the same names. |

What a build needs besides cargo:

- **Windows**: the `static-MT` libraries and `-C target-feature=+crt-static`,
  so the program asks for no C++ runtime of the computer's.
- **Linux**: `link-static-linux.sh`, and the `-u` arguments the workflow gives
  the linker. Without them it builds and crashes at its start.
- **llama.cpp on Windows**: `CMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded`, and on
  arm64 clang-cl, as ggml's Arm code is not for Microsoft's compiler.

`expected.json` holds the trial's texts for the model's own test sounds. The
second Spanish one is macOS's, where the model leaves out a word nobody said.

Sound longer than about 30 s is to be cut at a pause: memory grows with the
length of one piece.
