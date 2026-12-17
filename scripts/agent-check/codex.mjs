// `pnpm agent-check codex`: the real Codex CLI installed on this machine,
// against what Floti's Codex backend (crates/host/src/agent/codex) and the
// fake Codex (test/fake-agents/codex.mjs) take it to be.
//
// Codex is started as the host starts it: an npm shim (`codex.cmd`) on
// Windows runs as Node on the package's script, anything else as it is. No
// group makes a model call or starts a session. It never reads Codex's config
// folder, and never prints what `codex login status` says past the way it is
// signed in, since an API key sign-in prints part of the key. Codex writes its
// own records under its folder as it runs, as it does for any command.

import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fakeVersion as fakeVersionIn, inRange, testedRange as testedRangeIn } from './run.mjs'

/** Every group, in the order they run. */
export const GROUPS = ['version', 'help', 'login', 'models', 'config', 'command-line']

/** The program's name, and the option that names another. */
export const PROGRAM = 'codex'

/** How long one question to Codex may take. */
export const ASK_WITHIN_MS = 60_000

const testedRange = () => testedRangeIn('crates/host/src/agent/codex/mod.rs')
const fakeVersion = () => fakeVersionIn('test/fake-agents/codex.mjs')

/** Each group's check, given the program, its runner, the report and a scratch folder. */
export function checks({ agent: codex, run, report, scratch }) {
  return {
    version() {
      const said = run(['--version'])
      const match = /(\d+)\.(\d+)\.(\d+)/.exec(said.stdout)
      if (said.status !== 0 || !match) {
        return report('version', 'fails', `\`codex --version\` said ${JSON.stringify(said.stdout || said.stderr)}`)
      }
      const version = match.slice(1).map(Number)
      const range = testedRange()
      const tested = inRange(version, range)
      const words = said.stdout.trim()
      const shown = `${range.min.join('.')}..<${range.below.join('.')}`
      report(
        'version',
        tested && /^codex-cli \d/.test(words) ? 'ok' : 'differs',
        `${words} (${codex.shim}); tested range ${shown}${tested ? '' : ', outside it'}; the fake says ${fakeVersion()}`
      )
    },

    help() {
      const help = run(['--help']).stdout
      const flags = [
        '-c, --config',
        '-m, --model',
        '-s, --sandbox',
        '-a, --ask-for-approval',
        '-C, --cd',
        '--add-dir',
        '--approve-for-me',
        '--dangerously-bypass-approvals-and-sandbox',
        '--dangerously-bypass-hook-trust'
      ]
      const missing = flags.filter((flag) => !help.includes(flag))
      const resume = run(['resume', '--help']).stdout
      if (!/Usage: codex(\.exe)? resume/.test(resume)) missing.push('resume')
      for (const value of ['on-request', 'never']) if (!help.includes(value)) missing.push(`-a ${value}`)
      for (const value of ['read-only', 'workspace-write', 'danger-full-access']) {
        if (!help.includes(value)) missing.push(`-s ${value}`)
      }
      if (missing.length > 0) return report('help', 'fails', `\`codex --help\` lacks ${missing.join(', ')}`)
      const configLine = help.split(/\r?\n/).findIndex((line) => line.includes('-c, --config'))
      const configHelp = help.split(/\r?\n/)[configLine + 1]?.trim() ?? ''
      report(
        'help',
        /deprecated/i.test(configHelp) ? 'differs' : 'ok',
        `every flag Floti passes is listed; -c says "${configHelp}"`
      )
    },

    login() {
      const said = run(['login', 'status'])
      const text = `${said.stdout}\n${said.stderr}`
      const line = text.split(/\r?\n/).find((l) => /^(Logged in using |Not logged in)/.test(l.trim()))
      if (!line) {
        return report('login', 'fails', `\`codex login status\` exited ${said.status} with no line Floti reads`)
      }
      // Only the way it is signed in: an API key sign-in prints part of the key.
      const way = line.trim().startsWith('Not logged in')
        ? 'Not logged in'
        : `Logged in using ${line.trim().slice('Logged in using '.length).split(/\s+-\s+|\s+/)[0]}`
      report('login', 'ok', `exit ${said.status}, "${way}"`)
    },

    models() {
      const said = run(['debug', 'models'])
      let catalog
      try {
        catalog = JSON.parse(said.stdout.trim())
      } catch {
        return report('models', 'fails', `\`codex debug models\` printed no JSON (exit ${said.status})`)
      }
      const models = Array.isArray(catalog?.models) ? catalog.models : null
      if (!models || models.some((model) => typeof model.slug !== 'string')) {
        return report('models', 'fails', 'the catalog has no models[].slug')
      }
      const lacking = models.filter(
        (model) =>
          !['list', 'hide'].includes(model.visibility) ||
          typeof model.priority !== 'number' ||
          !Array.isArray(model.supported_reasoning_levels) ||
          model.supported_reasoning_levels.some((level) => typeof level.effort !== 'string')
      )
      const listed = models
        .filter((model) => model.visibility === 'list')
        .sort((a, b) => a.priority - b.priority)
        .map((model) => `${model.slug} [${model.supported_reasoning_levels.map((l) => l.effort).join(' ')}]`)
      const hidden = models.filter((model) => model.visibility !== 'list').map((model) => model.slug)
      report(
        'models',
        lacking.length === 0 ? 'ok' : 'differs',
        `listed ${listed.join(', ')}; hidden ${hidden.join(', ')}` +
          (lacking.length ? `; without the fields Floti reads: ${lacking.map((m) => m.slug).join(', ')}` : '')
      )
    },

    config() {
      // A workspace above a repository, as Floti's walk sees one.
      const ws = join(scratch, 'ws')
      const repo = join(ws, 'repo')
      mkdirSync(join(repo, '.git'), { recursive: true })
      writeFileSync(join(ws, 'workspace.yaml'), 'name: codex-check\n')
      writeFileSync(join(ws, 'AGENTS.md'), 'WS-MARKER-7731\n')
      writeFileSync(join(repo, 'AGENTS.md'), 'REPO-MARKER-4410\n')
      const said = run(
        [
          'debug',
          'prompt-input',
          '-c',
          'developer_instructions="DEV-MARKER-2290 with \\"quotes\\", a path C:\\\\Program Files\\\\x and ünïcödé"',
          '-c',
          'project_root_markers=["workspace.yaml"]',
          'hello'
        ],
        { cwd: repo }
      )
      const out = said.stdout
      const seen = {
        developer_instructions: out.includes('DEV-MARKER-2290') && out.includes('ünïcödé'),
        'workspace AGENTS.md': out.includes('WS-MARKER-7731'),
        'repository AGENTS.md': out.includes('REPO-MARKER-4410')
      }
      const missing = Object.entries(seen)
        .filter(([, there]) => !there)
        .map(([what]) => what)
      if (said.status !== 0 || missing.length > 0) {
        return report(
          'config',
          'fails',
          `\`codex debug prompt-input\` exited ${said.status}; missing ${missing.join(', ') || 'nothing'}` +
            (said.stderr ? `; ${said.stderr.trim().split(/\r?\n/).slice(-1)[0]}` : '')
        )
      }
      const untrusted = run(['-c', 'approval_policy="untrusted"', 'debug', 'prompt-input', 'hello'], { cwd: repo })
      report(
        'config',
        'ok',
        '-c developer_instructions (quotes, a Windows path, Unicode) and project_root_markers reach the prompt' +
          `; approval_policy="untrusted" ${untrusted.status === 0 ? 'is accepted by debug prompt-input' : 'is refused'}`
      )
    },

    // The longest developer_instructions Codex takes through the way the host
    // starts it, found by bisection, and the length of that command line as
    // the OS is given it.
    'command-line'() {
      const fits = (n) => {
        const value = `developer_instructions="LEN-START${'x'.repeat(n)}LEN-END"`
        const said = run(['debug', 'prompt-input', '-c', value, 'hi'], { cwd: scratch })
        return said.status === 0 && said.stdout.includes(`${'x'.repeat(64)}LEN-END`)
      }
      let low = 1000
      let high = 2_000_000
      if (!fits(low)) return report('command-line', 'fails', `an instruction of ${low} characters did not arrive`)
      if (fits(high)) return report('command-line', 'ok', `an instruction of ${high} characters arrived whole`)
      while (high - low > 16) {
        const mid = Math.floor((low + high) / 2)
        if (fits(mid)) low = mid
        else high = mid
      }
      const argv = [codex.program, ...codex.leading, 'debug', 'prompt-input', '-c', 'x'.repeat(low + 42), 'hi']
      const line = argv.map((arg) => (/[\s"]/.test(arg) ? `"${arg}"` : arg)).join(' ')
      report(
        'command-line',
        'ok',
        `the longest instruction that arrived is ${low} characters; Floti's command line was then ${line.length} characters (${process.platform})`
      )
    }
  }
}
