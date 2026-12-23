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
import { join } from 'node:path'
import { answers, app, checkTools, makeProject, optionsOf, step } from './ios-steps.mjs'

const BUNDLE_ID = 'dev.floti.mobile'
const built = join(app, 'ios', 'build', 'Build', 'Products', 'Release-iphonesimulator', 'Floti.app')

const { run, device, jobs } = optionsOf(
  { run: { type: 'boolean' }, device: { type: 'string' }, jobs: { type: 'string' } },
  'node scripts/ios-simulator.mjs [--run [--device <name or id>]] [--jobs <n>]',
  (values) => {
    if (values.device !== undefined && !values.run) throw new Error('--device goes with --run')
  }
)
checkTools()
makeProject({ jobs })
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
