// Checks a real agent CLI installed on this machine against what Floti's
// backend for it and its fake take it to be. A diagnostic tool, not a test:
// it is run by hand, by `pnpm agent-check <agent>`, and never by a test, a
// suite or CI, because what it answers depends on the CLI installed here and
// changes with every release of it.
//
//   pnpm agent-check codex|antigravity [--only=<group>[,<group>]] [--program=<path>] [--out=<file>] [--within=<ms>]
//
// `--within` bounds each question in place of the agent's own bound.
//
// `pnpm codex-check` is `pnpm agent-check codex`, and takes `--codex=<path>`
// for `--program`.
//
// The agent is started as the host starts it, with no shell, each question
// bounded. Whatever a question leaves running is ended once it has answered
// or run out of time, so the check leaves no CLI process behind; the
// `processes` line says what it had to end. Every folder it makes is under
// one folder of its own in the OS's temp folder, removed at the end. Each
// agent's own module (`scripts/agent-check/<agent>.mjs`) says what its
// groups read.
//
// Each line it prints is `ok`, `differs` (the agent works, and differs from
// what Floti or the fake assume: a fixture or the tested range to update) or
// `fails` (Floti's use of the agent would break); it exits 1 when any group
// fails.

import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { reporter, resolveProgram, runner } from './agent-check/run.mjs'

const AGENTS = {
  codex: () => import('./agent-check/codex.mjs'),
  antigravity: () => import('./agent-check/antigravity.mjs')
}

const [name, ...rest] = process.argv.slice(2)
if (name === undefined || !Object.hasOwn(AGENTS, name)) {
  console.error(`agent-check: name an agent: ${Object.keys(AGENTS).join(' or ')}`)
  process.exit(2)
}
const args = new Map(
  rest.map((arg) => {
    const [key, ...value] = arg.replace(/^--/, '').split('=')
    return [key, value.join('=')]
  })
)

const agentModule = await AGENTS[name]()
const only = args.get('only') ? args.get('only').split(',') : agentModule.GROUPS
for (const group of only) {
  if (!agentModule.GROUPS.includes(group)) {
    console.error(`agent-check: ${name} has no group ${group}; its groups are ${agentModule.GROUPS.join(', ')}`)
    process.exit(2)
  }
}

const agent = resolveProgram(agentModule.PROGRAM, args.get('program') || args.get(agentModule.PROGRAM))
if (!agent) {
  console.error(`agent-check: there is no ${agentModule.PROGRAM} on PATH; pass --program=<path>`)
  process.exit(2)
}

const within = Number(args.get('within'))
const { run, ended } = runner(agent, { askWithinMs: within > 0 ? within : agentModule.ASK_WITHIN_MS })
const { results, report } = reporter()
const scratch = mkdtempSync(join(tmpdir(), `floti-${name}-check-`))
const checks = agentModule.checks({ agent, run, report, scratch })

try {
  for (const group of agentModule.GROUPS.filter((group) => only.includes(group))) {
    try {
      checks[group]()
    } catch (error) {
      report(group, 'fails', `the check threw: ${error.message}`)
    }
  }
} finally {
  rmSync(scratch, { recursive: true, force: true })
}
report(
  'processes',
  ended.length === 0 ? 'ok' : 'differs',
  ended.length === 0 ? `no ${agentModule.PROGRAM} process outlived its question` : `ended what outlived its question: ${ended.join(', ')}`
)

if (args.get('out')) writeFileSync(args.get('out'), `${JSON.stringify(results, null, 2)}\n`)
process.exit(results.some((result) => result.state === 'fails') ? 1 : 0)
