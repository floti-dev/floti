/**
 * Builds the app for the iPhone simulator, from a fresh clone on: its
 * packages, the Rust core, the Xcode project and its pods. No Apple account is
 * asked for, and nothing is signed but ad hoc.
 *
 *   node scripts/ios-simulator.mjs [--run [--device <name or id>]] [--jobs <n>]
 *
 * `--run` starts the app too: in the simulator named, in the one that is
 * booted, or in the first iPhone there is. `--jobs` holds cargo and Xcode to
 * that many jobs each, for a Mac short of memory.
 *
 * It needs a Mac with Apple Silicon, Xcode, rustup, pnpm and a Ruby with
 * Bundler, and says which of them is missing. The app is a release build with
 * its JavaScript in it, at `ios/build/Build/Products/Release-iphonesimulator`.
 */
import { spawnSync } from 'node:child_process'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'

const TARGETS = ['aarch64-apple-ios', 'aarch64-apple-ios-sim']
const BUNDLE_ID = 'dev.floti.mobile'
const app = dirname(dirname(fileURLToPath(import.meta.url)))
const root = join(app, '..', '..')
const built = join(app, 'ios', 'build', 'Build', 'Products', 'Release-iphonesimulator', 'Floti.app')

const { run, device, jobs } = options()
const env = {
  // CocoaPods fails in any other encoding, which is what a shell over SSH has.
  LANG: 'en_US.UTF-8',
  LC_ALL: 'en_US.UTF-8',
  EXPO_NO_TELEMETRY: '1',
  ...process.env,
  BUNDLE_GEMFILE: join(app, 'Gemfile'),
  BUNDLE_PATH: join(app, 'vendor', 'bundle'),
  BUNDLE_FROZEN: 'true',
  ...(jobs && { CARGO_BUILD_JOBS: jobs })
}

const missing = whatIsMissing()
if (missing.length > 0) {
  console.error(['The iPhone app cannot be built here:', ...missing.map((each) => `- ${each}`)].join('\n'))
  process.exit(1)
}

step('Packages', 'pnpm', 'install', '--frozen-lockfile')
step('Rust core', process.execPath, join(app, 'scripts', 'build-core.mjs'), 'ios')
step('Xcode project', 'pnpm', 'exec', 'expo', 'prebuild', '--no-install', '--platform', 'ios')
step('CocoaPods', 'bundle', 'install')
step('Pods', 'bundle', 'exec', 'pod', 'install', '--project-directory=ios')
step(
  'App',
  ...['xcodebuild', 'build', '-quiet', '-workspace', 'ios/Floti.xcworkspace', '-scheme', 'Floti'],
  ...['-configuration', 'Release', '-destination', 'generic/platform=iOS Simulator'],
  ...['-derivedDataPath', 'ios/build', ...(jobs ? ['-jobs', jobs] : [])],
  // The core is built for Apple Silicon alone. Signed ad hoc, the app has its keychain and launch screen.
  ...['ARCHS=arm64', 'CODE_SIGN_IDENTITY=-', 'CODE_SIGN_STYLE=Manual', 'DEVELOPMENT_TEAM=']
)
console.warn(`\nBuilt ${built}`)
if (run) start()

function options() {
  try {
    const { values } = parseArgs({
      options: { run: { type: 'boolean' }, device: { type: 'string' }, jobs: { type: 'string' } }
    })
    if (values.device !== undefined && !values.run) throw new Error('--device goes with --run')
    if (values.jobs !== undefined && !/^[1-9]\d*$/.test(values.jobs)) throw new Error('--jobs takes a number')
    return values
  } catch (error) {
    console.error(`${error.message}\nusage: node scripts/ios-simulator.mjs [--run [--device <name or id>]] [--jobs <n>]`)
    process.exit(2)
  }
}

function whatIsMissing() {
  if (process.platform !== 'darwin' || process.arch !== 'arm64') return ['It takes a Mac with Apple Silicon.']
  const found = []
  if (!works('xcodebuild', '-version')) {
    found.push('Xcode: install it from the App Store, then `sudo xcode-select -s /Applications/Xcode.app`.')
  } else if (!works('xcodebuild', '-checkFirstLaunchStatus')) {
    found.push('Xcode’s own components: `sudo xcodebuild -runFirstLaunch`.')
  } else if (!works('xcrun', '--sdk', 'iphonesimulator', '--show-sdk-path')) {
    found.push('The iOS platform of Xcode: `xcodebuild -downloadPlatform iOS`.')
  }
  if (!works('pnpm', '--version')) found.push('pnpm: `corepack enable pnpm`.')
  // The Ruby that macOS comes with is too old for CocoaPods, and has a Bundler all the same.
  if (!works('ruby', '-e', 'exit(RUBY_VERSION.to_i >= 3)') || !works('bundle', '--version')) {
    found.push('CocoaPods needs Ruby 3 or later with Bundler: `brew install ruby`, and put it on PATH.')
  }
  if (!works('cargo', '--version')) {
    found.push('Rust: install rustup from https://rustup.rs, and put cargo on PATH.')
  } else {
    const installed = answers('rustup', 'target', 'list', '--installed')?.split(/\s+/) ?? []
    const targets = TARGETS.filter((target) => !installed.includes(target))
    if (targets.length > 0) found.push(`The Rust targets: \`rustup target add ${targets.join(' ')}\`, in this repository.`)
  }
  return found
}

/** Whether a program is there and succeeds, saying anything or nothing. */
function works(program, ...args) {
  return answers(program, ...args) !== null
}

/** What a program says, or null when it is not there or fails. Rust's answer by the folder's toolchain. */
function answers(program, ...args) {
  const { status, stdout } = spawnSync(program, args, { cwd: root, env, encoding: 'utf8' })
  return status === 0 ? stdout : null
}

function step(name, program, ...args) {
  console.warn(`\n== ${name}`)
  const { status, error } = spawnSync(program, args, { cwd: app, env, stdio: 'inherit' })
  if (status === 0) return
  console.error(`${name} failed${error ? `: ${error.message}` : ''}`)
  process.exit(status ?? 1)
}

function start() {
  const id = simulator()
  // It boots one that is not, and waits until it can be used.
  step('Simulator', 'xcrun', 'simctl', 'bootstatus', id, '-b')
  step('Install', 'xcrun', 'simctl', 'install', id, built)
  step('Start', 'xcrun', 'simctl', 'launch', '--terminate-running-process', id, BUNDLE_ID)
}

function simulator() {
  const { devices } = JSON.parse(answers('xcrun', 'simctl', 'list', 'devices', 'available', '--json') ?? '{"devices":{}}')
  const all = Object.entries(devices).flatMap(([runtime, some]) => (runtime.includes('.iOS-') ? some : []))
  const found = device
    ? all.find(({ name, udid }) => name === device || udid === device)
    : (all.find(({ state }) => state === 'Booted') ?? all.find(({ name }) => name.startsWith('iPhone')))
  if (found) return found.udid
  console.error(device ? `There is no simulator ${device}` : 'There is no iPhone simulator: add one in Xcode')
  process.exit(1)
}
