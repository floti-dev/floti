/**
 * Builds `crates/mobile-core` for a phone and generates its TypeScript
 * bindings: `node scripts/build-core.mjs <android|ios>`.
 *
 * uniffi-bindgen-react-native's `jsi2` flavour does both. The bindings go to
 * `modules/mobile-core/src/generated`, the same from either library, and the
 * library to where its platform packages it:
 *
 * - Android: `modules/mobile-core/android/src/main/jniLibs/<abi>`, for Gradle.
 *   It needs rustup's `aarch64-linux-android` and `x86_64-linux-android`
 *   targets, `cargo-ndk`, and an NDK that `ANDROID_NDK_HOME` or `ANDROID_HOME`
 *   leads to.
 * - iOS: `modules/mobile-core/ios/floti_mobile_core.xcframework`, for
 *   CocoaPods. It needs a Mac with Xcode, and rustup's `aarch64-apple-ios` and
 *   `aarch64-apple-ios-sim` targets.
 *
 * For iOS it also builds `crates/push-open` by itself, which the notification
 * extension links (`plugins/with-notifications.mjs`), and copies the C headers
 * of both to the push module.
 */
import { spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const LIBRARY = 'floti_mobile_core'
const app = dirname(dirname(fileURLToPath(import.meta.url)))
const root = join(app, '..', '..')
const module = join(app, 'modules', 'mobile-core')
const cli = join(app, 'node_modules', 'uniffi-bindgen-react-native', 'bin', 'cli.cjs')

const PLATFORMS = { android, ios }
const build = Object.hasOwn(PLATFORMS, process.argv[2] ?? '') ? PLATFORMS[process.argv[2]] : null
if (!build) {
  console.error('usage: node scripts/build-core.mjs <android|ios>')
  process.exit(2)
}

const library = build()
if (!existsSync(library)) {
  console.error(`ubrn built no ${library}`)
  process.exit(1)
}
// The bindings are read out of the library itself, whichever phone it is for.
const bindings = join(module, 'src', 'generated')
rmSync(bindings, { recursive: true, force: true })
// This one asks cargo about the workspace it runs in.
ubrn(
  root,
  ...['generate', 'jsi2', 'bindings', '--library', '--ts-dir', bindings, '--lib-name', LIBRARY, '--no-format', library]
)

/** Builds for Android, and answers one of the libraries. */
function android() {
  ubrn(module, 'build', 'jsi2', 'android', '--config', 'ubrn.config.yaml', '--release')
  return join(module, 'android', 'src', 'main', 'jniLibs', 'arm64-v8a', `lib${LIBRARY}.so`)
}

/** Builds for an iPhone and for the simulator, and answers one of the libraries. */
function ios() {
  // ubrn takes the lowest iOS only from its config, and app.json is where the app says it.
  const { deploymentTarget } = JSON.parse(readFileSync(join(app, 'app.json'), 'utf8')).expo.ios
  const config = readFileSync(join(module, 'ubrn.config.yaml'), 'utf8')
  mkdirSync(join(module, 'ios'), { recursive: true })
  writeFileSync(
    join(module, 'ios', 'ubrn.config.yaml'),
    config.replace('$IOS_DEPLOYMENT_TARGET', () => deploymentTarget)
  )
  ubrn(module, 'build', 'jsi2', 'ios', '--config', 'ios/ubrn.config.yaml', '--release')
  // Apple asks each library an app carries what it uses some functions for.
  for (const slice of ['ios-arm64', 'ios-arm64-simulator']) {
    const framework = join(module, 'ios', `${LIBRARY}.xcframework`, slice, `${LIBRARY}.framework`)
    copyFileSync(join(module, 'PrivacyInfo.xcprivacy'), join(framework, 'PrivacyInfo.xcprivacy'))
  }
  const target = resolve(root, process.env.CARGO_TARGET_DIR ?? 'target')
  opener(target, deploymentTarget)
  return join(target, 'aarch64-apple-ios-sim', 'release', `lib${LIBRARY}.dylib`)
}

/** Builds what an iPhone's notification extension opens messages with, by Xcode's names for the platforms. */
function opener(target, deploymentTarget) {
  const env = { ...process.env, IPHONEOS_DEPLOYMENT_TARGET: deploymentTarget }
  for (const [platform, triple] of [
    ['iphoneos', 'aarch64-apple-ios'],
    ['iphonesimulator', 'aarch64-apple-ios-sim']
  ]) {
    const kind = ['--features', 'c', '--crate-type', 'staticlib', '--release', '--locked', '--target', triple]
    const { status } = spawnSync('cargo', ['rustc', '-p', 'floti-push-open', ...kind], { cwd: root, env, stdio: 'inherit' })
    if (status !== 0) process.exit(status ?? 1)
    const folder = join(app, 'targets', 'notifications', 'lib', platform)
    mkdirSync(folder, { recursive: true })
    copyFileSync(join(target, triple, 'release', 'libfloti_push_open.a'), join(folder, 'libfloti_push_open.a'))
  }
  const headers = join(app, 'modules', 'push', 'ios', 'core')
  mkdirSync(headers, { recursive: true })
  for (const [crate, name] of [
    ['push-open', 'floti_push_open.h'],
    ['mobile-core', 'floti_push_core.h']
  ]) {
    copyFileSync(join(root, 'crates', crate, 'include', name), join(headers, name))
  }
}

/** Runs ubrn in `cwd`. It reads the module's package.json from the folder it runs in. */
function ubrn(cwd, ...args) {
  const run = spawnSync(process.execPath, [cli, ...args], { cwd, stdio: 'inherit' })
  if (run.status !== 0) process.exit(run.status ?? 1)
}
