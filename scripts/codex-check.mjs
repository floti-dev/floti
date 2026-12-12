// Checks the real Codex CLI installed on this machine against what Floti's
// Codex backend (crates/host/src/agent/codex) and the fake Codex
// (test/fake-agents/codex.mjs) take it to be. A diagnostic tool, not a test:
// it is run by hand, by `pnpm codex-check`, and never by a test, a suite or
// CI, because what it answers depends on the Codex installed here and changes
// with every Codex release.
//
//   pnpm codex-check [--only=<group>[,<group>]] [--codex=<path>] [--out=<file>]
//
// Codex is started as the host starts it: an npm shim (`codex.cmd`) on
// Windows runs as Node on the package's script, anything else as it is. No
// group makes a model call or starts a session. Every folder it makes is
// under one folder of its own in the OS's temp folder, removed at the end.
// It never reads Codex's config folder, and never prints what `codex login
// status` says past the way it is signed in, since an API key sign-in prints
// part of the key. Codex writes its own records under its folder as it runs,
// as it does for any command.
//
// Each line it prints is `ok`, `differs` (Codex works, and differs from what
// Floti or the fake assume: a fixture or the tested range to update) or
// `fails` (Floti's use of Codex would break); it exits 1 when any group fails.

import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..')

/** Every group, in the order they run. */
const GROUPS = ['version', 'help', 'login', 'models', 'config', 'command-line']

/** How long one question to Codex may take. */
const ASK_WITHIN_MS = 60_000

const args = new Map(
  process.argv.slice(2).map((arg) => {
    const [key, ...value] = arg.replace(/^--/, '').split('=')
    return [key, value.join('=')]
  })
)
const only = args.get('only') ? args.get('only').split(',') : GROUPS
for (const group of only) {
  if (!GROUPS.includes(group)) {
    console.error(`codex-check: no group ${group}; the groups are ${GROUPS.join(', ')}`)
    process.exit(2)
  }
}

/** The tested range the host declares, read from its source. */
function testedRange() {
  const source = readFileSync(join(ROOT, 'crates/host/src/agent/codex/mod.rs'), 'utf8')
  const min = /min: Version\((\d+), (\d+), (\d+)\)/.exec(source)
  const below = /below: Version\((\d+), (\d+), (\d+)\)/.exec(source)
  return { min: min.slice(1).map(Number), below: below.slice(1).map(Number) }
}

/** The version the fake reports when a test names none. */
function fakeVersion() {
  const source = readFileSync(join(ROOT, 'test/fake-agents/codex.mjs'), 'utf8')
  return /fakeVersion\('([\d.]+)'\)/.exec(source)?.[1] ?? null
}

/** `codex` as the host starts it: `[program, leading args]`. */
function resolveCodex() {
  const given = args.get('codex')
  const found =
    given ||
    spawnSync(process.platform === 'win32' ? 'where' : 'which', ['codex'], { encoding: 'utf8' })
      .stdout.split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean)
      .sort((a, b) => Number(b.toLowerCase().endsWith('.cmd')) - Number(a.toLowerCase().endsWith('.cmd')))[0]
  if (!found) return null
  if (process.platform === 'win32' && /\.(cmd|bat)$/i.test(found)) {
    const shim = readFileSync(found, 'utf8')
    const script = /"%dp0%\\([^"]+\.js)"/i.exec(shim)?.[1]
    if (!script) return { program: found, leading: [], shim: found }
    const node = join(dirname(found), 'node.exe')
    return {
      program: existsSync(node) ? node : process.execPath,
      leading: [join(dirname(found), script)],
      shim: found
    }
  }
  return { program: found, leading: [], shim: found }
}

const codex = resolveCodex()
if (!codex) {
  console.error('codex-check: there is no codex on PATH; pass --codex=<path>')
  process.exit(2)
}

/** Runs codex with `argv` in `cwd`; never through a shell. */
function run(argv, cwd = process.cwd()) {
  const result = spawnSync(codex.program, [...codex.leading, ...argv], {
    cwd,
    encoding: 'utf8',
    timeout: ASK_WITHIN_MS,
    windowsHide: true,
    maxBuffer: 64 * 1024 * 1024
  })
  return {
    status: result.status,
    stdout: result.stdout ?? '',
    stderr: result.stderr ?? '',
    error: result.error ? result.error.code ?? String(result.error) : null
  }
}

const results = []
function report(group, state, detail) {
  results.push({ group, state, detail })
  console.log(`${state.padEnd(7)} ${group}: ${detail}`)
}

const scratch = mkdtempSync(join(tmpdir(), 'floti-codex-check-'))

const checks = {
  version() {
    const said = run(['--version'])
    const match = /(\d+)\.(\d+)\.(\d+)/.exec(said.stdout)
    if (said.status !== 0 || !match) {
      return report('version', 'fails', `\`codex --version\` said ${JSON.stringify(said.stdout || said.stderr)}`)
    }
    const version = match.slice(1).map(Number)
    const { min, below } = testedRange()
    const cmp = (a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2]
    const inRange = cmp(version, min) >= 0 && cmp(version, below) < 0
    const words = said.stdout.trim()
    const range = `${min.join('.')}..<${below.join('.')}`
    report(
      'version',
      inRange && /^codex-cli \d/.test(words) ? 'ok' : 'differs',
      `${words} (${codex.shim}); tested range ${range}${inRange ? '' : ', outside it'}; the fake says ${fakeVersion()}`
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
      repo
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
    const untrusted = run(['-c', 'approval_policy="untrusted"', 'debug', 'prompt-input', 'hello'], repo)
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
      const said = run(['debug', 'prompt-input', '-c', value, 'hi'], scratch)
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

try {
  for (const group of GROUPS.filter((group) => only.includes(group))) {
    try {
      checks[group]()
    } catch (error) {
      report(group, 'fails', `the check threw: ${error.message}`)
    }
  }
} finally {
  rmSync(scratch, { recursive: true, force: true })
}

if (args.get('out')) writeFileSync(args.get('out'), `${JSON.stringify(results, null, 2)}\n`)
process.exit(results.some((result) => result.state === 'fails') ? 1 : 0)
