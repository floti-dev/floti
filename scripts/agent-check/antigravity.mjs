// `pnpm agent-check antigravity`: the real Antigravity CLI (`agy`) installed
// on this machine, against what Floti's Antigravity backend
// (crates/host/src/agent/antigravity) and the fake agy
// (test/fake-agents/antigravity.mjs) take it to be.
//
// No group makes a model call or starts a session, so agy starts no Shared
// Server. It reads two things in agy's state root, as the host does: whether
// the record of its finished onboarding is there, and which of the keys Floti
// sets per launch the user's `settings.json` also sets (their names, never
// their values). It never opens agy's token file or its sign-in in the OS's
// credential store, and prints of `agy login --status` only whether it is
// signed in, never the account.

import { existsSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { fakeVersion as fakeVersionIn, inRange, testedRange as testedRangeIn } from './run.mjs'

/** Every group, in the order they run. */
export const GROUPS = ['version', 'help', 'login', 'models', 'config']

/** The program's name. */
export const PROGRAM = 'agy'

/**
 * How long one question to agy may take: `agy models` fails after 10.3 s
 * offline, so a bound past that hears its own error.
 */
export const ASK_WITHIN_MS = 30_000

/** The effort words Floti reads off a model id and passes to `--effort`. */
const EFFORT_WORDS = ['none', 'low', 'medium', 'high', 'xhigh', 'max']

/** The modes Floti passes to `--mode`. */
const MODES = ['accept-edits', 'auto', 'plan']

/** The keys Floti's per-launch settings file sets, over the user's own. */
const LAUNCH_KEYS = ['trustedWorkspaces', 'showFeedbackSurvey', 'showTips', 'agentViewOnStart', 'agentMode', 'permissions', 'hooks']

const testedRange = () => testedRangeIn('crates/host/src/agent/antigravity/mod.rs')
const fakeVersion = () => fakeVersionIn('test/fake-agents/antigravity.mjs')

/** agy's state root, where the host looks for it: its override, else under the home folder. */
function stateRoot() {
  const moved = (process.env.FLOTI_ANTIGRAVITY_STATE_DIR ?? '').trim()
  return moved !== '' ? moved : join(homedir(), '.gemini', 'antigravity-cli')
}

/** Each group's check, given the program, its runner, the report and a scratch folder. */
export function checks({ agent, run, report }) {
  return {
    version() {
      const said = run(['--version'])
      const match = /(\d+)\.(\d+)\.(\d+)/.exec(said.stdout)
      if (said.status !== 0 || !match) {
        return report('version', 'fails', `\`agy --version\` said ${JSON.stringify(said.stdout || said.stderr)}`)
      }
      const range = testedRange()
      const tested = inRange(match.slice(1).map(Number), range)
      const shown = `${range.min.join('.')}..<${range.below.join('.')}`
      report(
        'version',
        tested ? 'ok' : 'differs',
        `${said.stdout.trim()} (${agent.shim}); tested range ${shown}${tested ? '' : ', outside it'}; the fake says ${fakeVersion()}`
      )
    },

    help() {
      const help = `${run(['--help']).stdout}`
      const flags = ['--no-server', '--add-dir', '--settings', '--mode', '--model', '--effort', '--prompt-interactive', '--conversation']
      const missing = flags.filter((flag) => !help.includes(flag))
      for (const mode of MODES) if (!help.includes(mode)) missing.push(`--mode ${mode}`)
      for (const effort of EFFORT_WORDS) if (!help.includes(effort)) missing.push(`--effort ${effort}`)
      const login = run(['login', '--help'])
      if (!`${login.stdout}${login.stderr}`.includes('--status')) missing.push('login --status')
      if (missing.length > 0) return report('help', 'fails', `\`agy --help\` lacks ${missing.join(', ')}`)
      report('help', 'ok', 'every flag, mode and effort Floti passes is listed, and login takes --status')
    },

    login() {
      const said = run(['login', '--status'])
      const text = `${said.stdout}\n${said.stderr}`
      // Only whether it is signed in: the line names the account.
      if (said.status === 0 && /Signed in as .+ \(/.test(text)) {
        return report('login', 'ok', `exit 0, "Signed in as … ${/\(([^)]*)\)/.exec(text)?.[0] ?? ''}" (${said.tookMs} ms): Floti reads signed in`)
      }
      if (said.status === 1 && text.includes('could not verify saved credentials')) {
        return report('login', 'ok', `exit 1, could not verify saved credentials (${said.tookMs} ms): Floti reads Unknown (offline)`)
      }
      if (said.status === 1 && text.includes('not signed in')) {
        return report('login', 'ok', `exit 1, not signed in (${said.tookMs} ms): Floti reads signed out`)
      }
      report(
        'login',
        'fails',
        `\`agy login --status\` ${said.timedOut ? 'did not answer in time' : `exited ${said.status}`} with no line Floti reads; Floti reads Unknown`
      )
    },

    models() {
      const said = run(['models'])
      if (said.timedOut) return report('models', 'fails', `\`agy models\` did not answer within ${said.tookMs} ms`)
      if (said.status !== 0) {
        const last = `${said.stdout}${said.stderr}`.trim().split(/\r?\n/).slice(-1)[0] ?? ''
        return report('models', 'fails', `\`agy models\` exited ${said.status} in ${said.tookMs} ms: ${last}`)
      }
      // As the host reads it: the first word of a line, `<model>-<effort>`
      // or a bare model.
      const ids = said.stdout
        .split(/\r?\n/)
        .map((line) => line.replace(/^[\s*•-]+/, '').split(/\s+/)[0] ?? '')
        .filter((id) => /^[a-z0-9][a-z0-9._-]*$/.test(id))
      if (ids.length === 0) return report('models', 'fails', '`agy models` listed no id Floti reads')
      const models = new Map()
      for (const id of ids) {
        const cut = id.lastIndexOf('-')
        const effort = cut > 0 ? id.slice(cut + 1) : ''
        const model = EFFORT_WORDS.includes(effort) ? id.slice(0, cut) : id
        if (!models.has(model)) models.set(model, [])
        if (EFFORT_WORDS.includes(effort)) models.get(model).push(effort)
      }
      const listed = [...models].map(([model, efforts]) => `${model} [${efforts.join(' ') || 'none'}]`)
      report('models', 'ok', `${listed.join(', ')} (${said.tookMs} ms)`)
    },

    config() {
      const root = stateRoot()
      if (!existsSync(root)) return report('config', 'fails', `there is no state root at ${root}: agy has never run here`)
      const record = join(root, 'cache', 'onboarding.json')
      let onboarded = false
      if (existsSync(record)) {
        try {
          const read = JSON.parse(readFileSync(record, 'utf8'))
          onboarded = read.onboardingComplete !== false || read.consumerOnboardingComplete === true
        } catch {
          onboarded = true
        }
      }
      let overridden = 'none'
      const settings = join(root, 'settings.json')
      if (existsSync(settings)) {
        try {
          const read = JSON.parse(readFileSync(settings, 'utf8'))
          const set = LAUNCH_KEYS.filter((key) => Object.hasOwn(read, key))
          overridden = set.length === 0 ? 'none' : set.join(', ')
        } catch {
          return report('config', 'differs', `${settings} is not JSON Floti can read`)
        }
      }
      report(
        'config',
        onboarded ? 'ok' : 'fails',
        `state root ${root}; onboarding ${onboarded ? 'finished' : 'not finished (run agy once)'}; ` +
          `keys a launch sets over the user's: ${overridden}`
      )
    }
  }
}
