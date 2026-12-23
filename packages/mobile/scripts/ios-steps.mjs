/** What building the iPhone app takes, for the simulator and for the App Store alike. */
import { spawnSync } from 'node:child_process'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'

const TARGETS = ['aarch64-apple-ios', 'aarch64-apple-ios-sim']
export const app = dirname(dirname(fileURLToPath(import.meta.url)))
const root = join(app, '..', '..')
const env = {
  // CocoaPods fails in any other encoding, which is what a shell over SSH has.
  LANG: 'en_US.UTF-8',
  LC_ALL: 'en_US.UTF-8',
  EXPO_NO_TELEMETRY: '1',
  ...process.env,
  BUNDLE_GEMFILE: join(app, 'Gemfile'),
  BUNDLE_PATH: join(app, 'vendor', 'bundle'),
  BUNDLE_FROZEN: 'true'
}

/** The command's options, read by `check` too, or its usage and the end of it. */
export function optionsOf(options, usage, check) {
  try {
    const { values } = parseArgs({ options })
    if (values.jobs !== undefined && !/^[1-9]\d*$/.test(values.jobs)) throw new Error('--jobs takes a number')
    check(values)
    return values
  } catch (error) {
    console.error(`${error.message}\nusage: ${usage}`)
    process.exit(2)
  }
}

/** Ends the command where a tool is missing, and says which and how to get it. */
export function checkTools() {
  const missing = whatIsMissing()
  if (missing.length === 0) return
  console.error(['The iPhone app cannot be built here:', ...missing.map((each) => `- ${each}`)].join('\n'))
  process.exit(1)
}

/**
 * Makes the Xcode project and all it takes. `jobs` holds cargo to that many.
 * What the config plugins read is in `settings`.
 */
export function makeProject({ jobs, settings = {} }) {
  if (jobs) env.CARGO_BUILD_JOBS = jobs
  Object.assign(env, settings)
  step('Packages', 'pnpm', 'install', '--frozen-lockfile')
  step('Rust core', process.execPath, join(app, 'scripts', 'build-core.mjs'), 'ios')
  step('Xcode project', 'pnpm', 'exec', 'expo', 'prebuild', '--no-install', '--platform', 'ios')
  step('CocoaPods', 'bundle', 'install')
  step('Pods', 'bundle', 'exec', 'pod', 'install', '--project-directory=ios')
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
    found.push('CocoaPods needs Ruby 3 or later with Bundler: `brew install ruby@3.4`, and put it on PATH.')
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
export function answers(program, ...args) {
  const { status, stdout } = spawnSync(program, args, { cwd: root, env, encoding: 'utf8' })
  return status === 0 ? stdout : null
}

/** Runs a program in the app's folder, and ends the command when it fails. */
export function step(name, program, ...args) {
  console.warn(`\n== ${name}`)
  const { status, error } = spawnSync(program, args, { cwd: app, env, stdio: 'inherit' })
  if (status === 0) return
  console.error(`${name} failed${error ? `: ${error.message}` : ''}`)
  process.exit(status ?? 1)
}
