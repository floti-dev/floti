import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { PATIENCE, TEST_TIMEOUT } from '../../../../test/patience'
import { writeFakeAgent } from '../../../../test/fake-agents/programs.mjs'
import { descendants, inRange, parseGroups } from '../../../../scripts/agent-check/run.mjs'
import type { ProcessRow } from '../../../../scripts/test-leftovers.mjs'
import { REPO_ROOT } from '../../scripts/test-posix.mjs'

/**
 * `scripts/agent-check.mjs`, the hand check of a real agent CLI, run here
 * only against the fake agy: what it reads of agy's answers, and that a
 * question agy never answers leaves no process behind.
 */

const SCRIPT = join(REPO_ROOT, 'scripts', 'agent-check.mjs')

const row = (pid: number, parentPid: number, start: number): ProcessRow => ({
  pid,
  parentPid,
  name: `p${pid}`,
  commandLine: null,
  start
})

describe('what a run left', () => {
  it('is every process descended from the run, by parent, never one older than the run', () => {
    const table = [row(10, 1, 100), row(11, 10, 100), row(12, 11, 101), row(13, 10, 50), row(14, 2, 100)]
    // 11 and 12 descend from 10; 13 names 10 as its parent but is older: a pid given out again.
    expect(descendants(table, 10, 90).sort()).toEqual([11, 12])
    expect(descendants(table, 99, 0)).toEqual([])
  })

  it('takes in what the process group the run led still holds once its parent has gone, whatever start it reads', () => {
    // 10 led group 10 and was killed; 11 was re-parented to init (1) and 12
    // to a subreaper (7), and only their group still says whose they are. 13
    // is in the group with a start read early, as Linux's whole-second boot
    // time gives one; 14 is in another group; 15 is 12's child in a group of
    // its own; 16 is 14's child, older than the run.
    const table = [row(11, 1, 100), row(12, 7, 100), row(13, 1, 89), row(14, 1, 100), row(15, 12, 101), row(16, 14, 50)]
    const groups = parseGroups(' 11    10\n12 10\n   13    10\n14 14\n15 15\n16 14\nnot a row\n')
    expect(descendants(table, 10, 90, groups).sort()).toEqual([11, 12, 13, 15])
    expect(descendants(table, 10, 90)).toEqual([])
  })

  it('reads a version against a tested range, its top excluded', () => {
    const range = { min: [1, 6, 0], below: [1, 7, 0] }
    expect(inRange([1, 6, 0], range)).toBe(true)
    expect(inRange([1, 6, 9], range)).toBe(true)
    expect(inRange([1, 7, 0], range)).toBe(false)
    expect(inRange([1, 5, 25], range)).toBe(false)
  })
})

interface Line {
  group: string
  state: 'ok' | 'differs' | 'fails'
  detail: string
}

describe('agent-check antigravity, against the fake agy', () => {
  let root: string
  let state: string
  let agy: string

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'floti agent check '))
    state = join(root, 'agy state')
    mkdirSync(join(state, 'cache'), { recursive: true })
    writeFileSync(
      join(state, 'cache', 'onboarding.json'),
      JSON.stringify({ onboardingComplete: true, consumerOnboardingComplete: true })
    )
    mkdirSync(join(root, 'agy bin'))
    agy = writeFakeAgent(join(root, 'agy bin'), 'antigravity')
  })

  afterEach(() => {
    rmSync(root, { recursive: true, force: true })
  })

  /** The check's lines, run with `more` against the fake. */
  function check(more: string[]): { status: number | null; lines: Line[] } {
    const out = join(root, 'lines.json')
    const env: NodeJS.ProcessEnv = { ...process.env, FLOTI_ANTIGRAVITY_STATE_DIR: state }
    delete env['FAKE_AGENT_VERSION']
    const ran = spawnSync(process.execPath, [SCRIPT, 'antigravity', `--program=${agy}`, `--out=${out}`, ...more], {
      cwd: root,
      env,
      encoding: 'utf8',
      timeout: PATIENCE,
      windowsHide: true
    })
    expect(existsSync(out), ran.stderr).toBe(true)
    return { status: ran.status, lines: JSON.parse(readFileSync(out, 'utf8')) as Line[] }
  }

  it(
    'finds every group as Floti reads agy, and nothing left running',
    () => {
      const { status, lines } = check([])
      expect(lines.map((line) => [line.group, line.state])).toEqual([
        ['version', 'ok'],
        ['help', 'ok'],
        ['login', 'ok'],
        ['models', 'ok'],
        ['config', 'ok'],
        ['processes', 'ok']
      ])
      expect(status).toBe(0)
      const detail = (group: string) => lines.find((line) => line.group === group)?.detail ?? ''
      expect(detail('login')).toContain('Floti reads signed in')
      expect(detail('login')).not.toContain('example.com')
      expect(detail('models')).toContain('gemini-4-carbon [low medium high]')
      expect(detail('models')).toContain('gemini-pro-orchestrator [none]')
    },
    TEST_TIMEOUT
  )

  it(
    'says signed out, and a state root agy has not finished setting up fails config',
    () => {
      writeFileSync(join(state, 'fake-signed-out'), '')
      rmSync(join(state, 'cache', 'onboarding.json'))
      const { status, lines } = check(['--only=login,config'])
      expect(lines.find((line) => line.group === 'login')?.detail).toContain('Floti reads signed out')
      expect(lines.find((line) => line.group === 'config')).toMatchObject({ state: 'fails' })
      expect(status).toBe(1)
    },
    TEST_TIMEOUT
  )

  it(
    'gives up a catalog agy never answers at its bound, and ends what it left',
    () => {
      writeFileSync(join(state, 'fake-models-hang'), '')
      const { lines } = check(['--only=models', '--within=1500'])
      expect(lines.find((line) => line.group === 'models')).toMatchObject({ state: 'fails' })
      expect(lines.find((line) => line.group === 'processes')).toMatchObject({ state: 'differs' })
      const pids = readFileSync(join(state, 'fake-models-hang.pids'), 'utf8')
        .split(/\r?\n/)
        .filter(Boolean)
        .map(Number)
      expect(pids).toHaveLength(2)
      for (const pid of pids) expect(alive(pid), `pid ${pid}`).toBe(false)
    },
    TEST_TIMEOUT
  )
})

/** Whether `pid` names a running process. */
function alive(pid: number): boolean {
  try {
    process.kill(pid, 0)
    return true
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === 'EPERM'
  }
}
