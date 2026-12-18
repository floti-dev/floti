// What every agent's check shares: finding the agent's program as the host
// starts it, running it bounded, ending whatever a run left behind, and the
// lines a check prints.

import { execFileSync, spawnSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { readProcessTable, startSlackMs } from '../test-leftovers.mjs'

export const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..')

/** The tested range the host declares for an agent, read from its module's source. */
export function testedRange(moduleFile) {
  const source = readFileSync(join(ROOT, moduleFile), 'utf8')
  const min = /min: Version\((\d+), (\d+), (\d+)\)/.exec(source)
  const below = /below: Version\((\d+), (\d+), (\d+)\)/.exec(source)
  return { min: min.slice(1).map(Number), below: below.slice(1).map(Number) }
}

/** The version a fake reports when a test names none. */
export function fakeVersion(fakeFile) {
  const source = readFileSync(join(ROOT, fakeFile), 'utf8')
  return /fakeVersion\('([\d.]+)'\)/.exec(source)?.[1] ?? null
}

/** Whether `version` (three numbers) lies in `range`. */
export function inRange(version, { min, below }) {
  const cmp = (a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2]
  return cmp(version, min) >= 0 && cmp(version, below) < 0
}

/**
 * `name` as the host starts it, `{ program, leading, shim }`: `given` when
 * the user named one, else the first on PATH, an npm shim (`.cmd`) first on
 * Windows, run as Node on its package's script, and any other batch file
 * through `cmd.exe`. Null when there is none.
 */
export function resolveProgram(name, given) {
  const found =
    given ||
    spawnSync(process.platform === 'win32' ? 'where' : 'which', [name], { encoding: 'utf8', windowsHide: true })
      .stdout.split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean)
      .sort((a, b) => Number(b.toLowerCase().endsWith('.cmd')) - Number(a.toLowerCase().endsWith('.cmd')))[0]
  if (!found) return null
  if (process.platform === 'win32' && /\.(cmd|bat)$/i.test(found)) {
    const shim = readFileSync(found, 'utf8')
    const script = /"%dp0%\\([^"]+\.js)"/i.exec(shim)?.[1]
    // Any other batch file runs through cmd.exe, as the host runs one: Node
    // starts none without a shell.
    if (!script) return { program: process.env.ComSpec || 'cmd.exe', leading: ['/d', '/c', found], shim: found }
    const node = join(dirname(found), 'node.exe')
    return {
      program: existsSync(node) ? node : process.execPath,
      leading: [join(dirname(found), script)],
      shim: found
    }
  }
  return { program: found, leading: [], shim: found }
}

/**
 * The processes `root` started, read from `table` (the process table as
 * `readProcessTable` reads it): every process whose parent is `root` or one
 * of them, started no earlier than `since`, so a pid the OS has given out
 * again is never taken for one; and, on macOS and Linux, every process in the
 * group `root` led (`groups`, as `readGroups` reads them), whenever the table
 * says it started. A parent that has exited is still named by its children
 * on Windows; on macOS and Linux they are re-parented, and only their group
 * still says whose they are. No start time is needed there: the OS gives out
 * no pid while a group bears it, so nothing in that group is older than
 * `root`.
 */
export function descendants(table, root, since, groups = new Map()) {
  const found = new Set([root])
  let grew = true
  while (grew) {
    grew = false
    for (const row of table) {
      if (found.has(row.pid)) continue
      if (groups.get(row.pid) === root || (found.has(row.parentPid) && row.start >= since)) {
        found.add(row.pid)
        grew = true
      }
    }
  }
  found.delete(root)
  return [...found]
}

/** Each process's group from `ps -A -o pid=,pgid=` output, by pid. */
export function parseGroups(text) {
  const groups = new Map()
  for (const line of text.split('\n')) {
    const match = /^\s*(\d+)\s+(\d+)\s*$/.exec(line)
    if (match) groups.set(Number(match[1]), Number(match[2]))
  }
  return groups
}

/** Each process's group on macOS and Linux, by pid; empty on Windows, which has none, or when `ps` cannot say. */
export function readGroups(platform = process.platform, run = execFileSync) {
  if (platform !== 'darwin' && platform !== 'linux') return new Map()
  try {
    return parseGroups(
      run('ps', ['-A', '-o', 'pid=,pgid='], {
        encoding: 'utf8',
        windowsHide: true,
        maxBuffer: 64 * 1024 * 1024,
        stdio: ['ignore', 'pipe', 'pipe'],
        env: { ...process.env, LC_ALL: 'C' }
      })
    )
  } catch {
    return new Map()
  }
}

/** Ends `pid` and, on macOS and Linux, the group it leads. */
function end(pid) {
  try {
    if (process.platform === 'win32') {
      execFileSync('taskkill', ['/F', '/T', '/PID', String(pid)], { stdio: 'ignore', windowsHide: true })
    } else {
      process.kill(-pid, 'SIGKILL')
    }
  } catch {
    // Already gone.
  }
  if (process.platform !== 'win32') {
    try {
      process.kill(pid, 'SIGKILL')
    } catch {
      // Already gone.
    }
  }
}

/**
 * A runner for one agent's program: `run(argv, { cwd, env, within })` runs it
 * with no shell, bounded, in a process group of its own where the OS has one,
 * and ends everything it started once it has exited or run out of time. What
 * it had to end is kept, for the `processes` line.
 */
export function runner(agent, { askWithinMs }) {
  const ended = []
  // The question's own start: a row started then or later is one of ours,
  // with the slack the process table reads starts with. It is kept as small
  // as the table allows: a pid given out again inside it would have
  // `taskkill /T` end a stranger's tree.
  const run = (argv, { cwd = process.cwd(), env = process.env, within = askWithinMs } = {}) => {
    const since = Date.now() - startSlackMs()
    const started = Date.now()
    const result = spawnSync(agent.program, [...agent.leading, ...argv], {
      cwd,
      env,
      encoding: 'utf8',
      timeout: within,
      killSignal: 'SIGKILL',
      windowsHide: true,
      detached: process.platform !== 'win32',
      maxBuffer: 64 * 1024 * 1024
    })
    const tookMs = Date.now() - started
    if (result.pid !== undefined && result.pid > 0) {
      const table = readProcessTable() ?? []
      for (const pid of descendants(table, result.pid, since, readGroups())) {
        const row = table.find((each) => each.pid === pid)
        ended.push(`${row?.name ?? pid} (${argv.join(' ')})`)
        end(pid)
      }
      if (process.platform !== 'win32') end(result.pid)
    }
    return {
      status: result.status,
      stdout: result.stdout ?? '',
      stderr: result.stderr ?? '',
      timedOut: result.error?.code === 'ETIMEDOUT',
      error: result.error ? result.error.code ?? String(result.error) : null,
      tookMs
    }
  }
  return { run, ended }
}

/** The lines a check prints and keeps, for `--out`. */
export function reporter() {
  const results = []
  const report = (group, state, detail) => {
    results.push({ group, state, detail })
    console.log(`${state.padEnd(7)} ${group}: ${detail}`)
  }
  return { results, report }
}
