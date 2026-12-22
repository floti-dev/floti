/**
 * Builds `crates/mobile-core` for a phone and generates its TypeScript
 * bindings: `node scripts/build-core.mjs android`.
 *
 * uniffi-bindgen-react-native's `jsi2` flavour does both. The library goes to
 * `modules/mobile-core/android/src/main/jniLibs/<abi>`, where Gradle packages
 * it, and the bindings to `modules/mobile-core/src/generated`. It needs
 * rustup's `aarch64-linux-android` and `x86_64-linux-android` targets,
 * `cargo-ndk`, and an NDK that `ANDROID_NDK_HOME` or `ANDROID_HOME` leads to.
 */
import { spawnSync } from 'node:child_process'
import { existsSync, rmSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const LIBRARY = 'floti_mobile_core'
const app = dirname(dirname(fileURLToPath(import.meta.url)))
const module = join(app, 'modules', 'mobile-core')
const cli = join(app, 'node_modules', 'uniffi-bindgen-react-native', 'bin', 'cli.cjs')

if (process.argv[2] !== 'android') {
  console.error('usage: node scripts/build-core.mjs android')
  process.exit(2)
}

/** Runs ubrn in `cwd`. */
function ubrn(cwd, ...args) {
  const run = spawnSync(process.execPath, [cli, ...args], { cwd, stdio: 'inherit' })
  if (run.status !== 0) process.exit(run.status ?? 1)
}

// It reads the module's package.json and config from the folder it runs in.
ubrn(module, 'build', 'jsi2', 'android', '--config', 'ubrn.config.yaml', '--release')

// The bindings are read out of the library itself, whichever ABI it is for.
const library = join(module, 'android', 'src', 'main', 'jniLibs', 'arm64-v8a', `lib${LIBRARY}.so`)
if (!existsSync(library)) {
  console.error(`ubrn built no ${library}`)
  process.exit(1)
}
const bindings = join(module, 'src', 'generated')
rmSync(bindings, { recursive: true, force: true })
// This one asks cargo about the workspace it runs in.
ubrn(
  join(app, '..', '..'),
  ...['generate', 'jsi2', 'bindings', '--library', '--ts-dir', bindings, '--lib-name', LIBRARY, '--no-format', library]
)
