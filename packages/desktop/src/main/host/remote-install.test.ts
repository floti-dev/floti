import { describe, expect, it, vi } from 'vitest'
import {
  FLOTI_TARGETS,
  installCommand,
  standaloneProbeLine,
  SYSTEM_FALLBACK_LINE,
  SYSTEM_LINE,
  type HostTransport
} from '@floti/core/types'
import { RELEASE_TARGETS } from '../../../scripts/floti-release.mjs'
import type { ChildProcess } from 'node:child_process'
import { EventEmitter } from 'node:events'
import { PassThrough } from 'node:stream'
import { FakeConnection } from '../../../test/fake-connection'
import { HostConnectionEnded } from '../../shared/host/client'
import type * as P from '../../shared/host/protocol'
import {
  createRemoteInstaller,
  decodeOutput,
  followUpdate,
  lastLineOf,
  CHECK_PATIENCE_MS,
  spawnTransportRun,
  windowsArgument,
  wslLine,
  type RemoteInstallDeps,
  type RunHow,
  type TransportRun,
  type TransportSpawnOptions
} from './remote-install'

/**
 * The desktop's check, offer and install on a host's computer, with the
 * transport faked: each run is recorded as the argv this PC would start, and
 * answered as that computer would answer the line.
 */

const SSH: HostTransport = { kind: 'ssh', target: 'me@build-box' }
const BATCH = ['ssh', '-o', 'BatchMode=yes', 'me@build-box']

type Answer = Partial<TransportRun> | ((line: string) => Partial<TransportRun>)

interface World {
  installer: ReturnType<typeof createRemoteInstaller>
  /** Every run, in order: its argv. */
  runs: { argv: readonly string[]; line: string }[]
  lines: () => string[]
}

/** A computer that answers each line by the first rule whose prefix it starts with. */
function world(rules: [prefix: string, answer: Answer][], options: Partial<RemoteInstallDeps> = {}): World {
  const runs: World['runs'] = []
  const installer = createRemoteInstaller({
    hostVersionAfter: () => Promise.reject(new Error('Nothing waits for a host to connect again here.')),
    run: async (argv) => {
      const line = argv.at(-1) ?? ''
      runs.push({ argv, line })
      const rule = rules.find(([prefix]) => line.startsWith(prefix))
      if (rule === undefined) return { code: 127, stdout: '', stderr: `sh: 1: ${line.split(' ')[0] ?? ''}: not found\n` }
      const answer = typeof rule[1] === 'function' ? rule[1](line) : rule[1]
      return { code: 0, stdout: '', stderr: '', ...answer }
    },
    version: '2.6.0',
    protocol: { major: 1, minor: 2 },
    released: () => true,
    newId: () => 'offer-1',
    log: () => undefined,
    ...options
  })
  return { installer, runs, lines: () => runs.map((run) => run.line) }
}

const NO_FLOTI: [string, Answer] = ['floti ', { code: 127, stderr: 'sh: 1: floti: not found\n' }]
const LINUX: [string, Answer] = [SYSTEM_LINE, { stdout: 'Linux x86_64\n' }]
const INSTALLS = installCommand('linux')
const STANDARD = '/home/me/.local/bin/floti'
/** What the probe answers once floti `version` is where the scripts put it. */
const probed = (version: string): string => `${STANDARD}\nfloti ${version} protocol 1.2 linux x64\n`

/** A computer with no floti until the install command has run there, which leaves floti `version`. */
function bare(version = '2.6.0', install: Partial<TransportRun> = {}): [string, Answer][] {
  let installed = false
  return [
    NO_FLOTI,
    LINUX,
    [
      INSTALLS,
      () => {
        installed = true
        return install
      }
    ],
    [standaloneProbeLine('linux'), () => (installed ? { stdout: probed(version) } : { code: 127 })],
    [`${STANDARD} update --preview`, { stdout: 'floti is updated.\n' }]
  ]
}

describe('installing floti on a host’s computer, from the desktop', () => {
  it('names each release target as the release script does', () => {
    expect(FLOTI_TARGETS.map(({ name, os, cpu, platform, arch }) => ({ name, os, cpu, platform, arch }))).toEqual(
      RELEASE_TARGETS.map(({ name, os, cpu, platform, arch }) => ({ name, os, cpu, platform, arch }))
    )
  })

  it('S8: checks in batch mode with floti version, then names the OS and CPU, and offers an install, changing nothing', async () => {
    const w = world([NO_FLOTI, LINUX])
    const check = await w.installer.check({ transport: SSH })
    expect(w.runs.map((run) => run.argv)).toEqual([
      [...BATCH, 'floti version'],
      [...BATCH, SYSTEM_LINE],
      // Not on the login's PATH, and not where the install script puts it either.
      [...BATCH, standaloneProbeLine('linux')]
    ])
    expect(check).toEqual({
      kind: 'offer',
      id: 'offer-1',
      offer: {
        system: { os: 'linux', cpu: 'x64', label: 'Linux x86_64' },
        found: null,
        action: 'install',
        how: 'install',
        sessions: null,
        talks: false
      }
    })
  })

  it.each([
    ['cmd', { code: 1, stderr: "'floti' is not recognized as an internal or external command,\r\noperable program or batch file.\r\n" }, { stdout: 'Windows_NT ARM64\r\n' }],
    ['Windows PowerShell', { code: 1, stderr: "floti : The term 'floti' is not recognized as the name of a cmdlet, function, script file, or \r\noperable program.\r\n" }, { code: 1, stderr: "The token '||' is not a valid statement separator in this version.\r\n" }],
    ['PowerShell 7', { code: 1, stderr: "floti: The term 'floti' is not recognized as a name of a cmdlet, function, script file, or executable program.\r\n" }, { stdout: '%OS%\r\n%PROCESSOR_ARCHITECTURE%\r\n' }]
  ] as const)('a Windows login whose shell is %s with no floti is named and offered an install', async (_shell, missing, system) => {
    const w = world([
      ['floti ', missing],
      [SYSTEM_LINE, system],
      [SYSTEM_FALLBACK_LINE, { stdout: 'Windows_NT ARM64\r\n' }]
    ])
    expect(await w.installer.check({ transport: SSH })).toMatchObject({
      offer: { action: 'install', system: { os: 'windows', cpu: 'arm64' } }
    })
  })

  it('S9: a cancelled offer runs nothing more there, and cannot be installed after', async () => {
    const w = world([NO_FLOTI, [SYSTEM_LINE, { stdout: 'Linux x86_64\n' }]])
    const check = await w.installer.check({ transport: SSH })
    w.installer.cancel(check.kind === 'offer' ? check.id : '')
    await expect(w.installer.install('offer-1')).rejects.toThrow('no longer open')
    expect(w.lines()).toEqual(['floti version', SYSTEM_LINE, standaloneProbeLine('linux')])
  })

  it('S10: runs floti.dev’s install command there, showing its output, and keeps the floti by its full path', async () => {
    const said: string[] = []
    const w = world(bare())
    await w.installer.check({ transport: SSH })
    expect(await w.installer.install('offer-1', (line) => said.push(line))).toEqual({
      ok: true,
      floti: STANDARD,
      startsAtNextSignIn: false
    })
    expect(w.lines().slice(3)).toEqual([INSTALLS, 'floti version', standaloneProbeLine('linux')])
    expect(said).toEqual(['Installing…'])
  })

  it('a floti the login’s PATH then has is used by that name', async () => {
    let installed = false
    const w = world([
      ['floti version', () => (installed ? { stdout: 'floti 2.6.0 protocol 1.2 linux x64\n' } : { code: 127, stderr: 'sh: 1: floti: not found\n' })],
      LINUX,
      [INSTALLS, () => ((installed = true), {})]
    ])
    await w.installer.check({ transport: SSH })
    expect(await w.installer.install('offer-1')).toEqual({ ok: true, startsAtNextSignIn: false })
  })

  it('a preview desktop follows the install, which is a stable release’s, with floti update --preview', async () => {
    const w = world(bare('2.6.0'), { version: '2.7.0-preview.2' })
    await w.installer.check({ transport: SSH })
    expect(await w.installer.install('offer-1')).toMatchObject({ ok: true, floti: STANDARD })
    expect(w.lines().at(-1)).toBe(`${STANDARD} update --preview 2.7.0-preview.2`)
  })

  it('a preview that does not install is a failed update, with its last line', async () => {
    const rules = bare('2.6.0')
    rules.unshift([`${STANDARD} update --preview`, { code: 1, stderr: 'floti update: no such preview.\n' }])
    const w = world(rules, { version: '2.7.0-preview.2' })
    await w.installer.check({ transport: SSH })
    expect(await w.installer.install('offer-1')).toEqual({ ok: false, step: 'update', lastLine: 'floti update: no such preview.' })
  })

  it('S12: says Floti can’t run on an OS no floti is built for, and keeps no offer', async () => {
    const w = world([NO_FLOTI, [SYSTEM_LINE, { stdout: 'FreeBSD amd64\n' }]])
    const check = await w.installer.check({ transport: SSH })
    expect(check).toMatchObject({ kind: 'noBuild', reason: 'Floti can’t run a host on FreeBSD amd64.' })
    await expect(w.installer.install('offer-1')).rejects.toThrow('no longer open')
  })

  it('a desktop that was never released offers nothing on another computer, saying to install floti there by hand', async () => {
    const w = world([NO_FLOTI, LINUX], { released: () => false })
    expect(await w.installer.check({ transport: SSH })).toMatchObject({
      kind: 'noBuild',
      reason: 'This build of Floti was never released.',
      fix: 'Install Floti on that computer by hand.'
    })
    await expect(w.installer.install('offer-1')).rejects.toThrow('no longer open')
  })

  it('a floti where the install script puts it, off the login’s PATH, is ready and kept by its full path', async () => {
    const probe = standaloneProbeLine('macos')
    const w = world([
      NO_FLOTI,
      [SYSTEM_LINE, { stdout: 'Darwin arm64\n' }],
      [probe, { stdout: '/Users/me/.local/bin/floti\nfloti 2.6.0 protocol 1.2 macos arm64\n' }]
    ])
    expect(await w.installer.check({ transport: SSH })).toEqual({
      kind: 'ready',
      found: { version: '2.6.0', protocol: '1.2' },
      system: { os: 'macos', cpu: 'arm64', label: 'macOS arm64' },
      floti: '/Users/me/.local/bin/floti'
    })
    expect(w.lines()).toEqual(['floti version', SYSTEM_LINE, probe])

    // One too old there is offered an update at that path.
    const old = world([
      NO_FLOTI,
      [SYSTEM_LINE, { stdout: 'Linux aarch64\n' }],
      [standaloneProbeLine('linux'), { stdout: '/home/me/.local/bin/floti\nfloti 2.1.0 protocol 1.0 linux arm64\n' }],
      ['/home/me/.local/bin/floti update-stop --ask', { stdout: '0\n' }]
    ])
    expect(await old.installer.check({ transport: SSH })).toMatchObject({
      kind: 'offer',
      offer: { action: 'update', found: { version: '2.1.0' }, sessions: 0 }
    })

    // A host that keeps its floti's path is asked by that path alone.
    const kept = world([['/opt/floti version', { code: 127, stderr: 'sh: 1: /opt/floti: not found\n' }], [SYSTEM_LINE, { stdout: 'Darwin arm64\n' }]])
    await kept.installer.check({ transport: SSH, floti: '/opt/floti' })
    expect(kept.lines()).not.toContain(probe)
  })

  it('a floti this Floti can talk to is ready: nothing is offered', async () => {
    const w = world([['floti version', { stdout: 'floti 2.5.0 protocol 1.2 linux x64\n' }]])
    expect(await w.installer.check({ transport: SSH })).toEqual({
      kind: 'ready',
      found: { version: '2.5.0', protocol: '1.2' },
      system: { os: 'linux', cpu: 'x64', label: 'Linux x64' }
    })
    expect(w.lines()).toEqual(['floti version'])
  })

  it('S13: a floti too old to talk to is offered an update naming the version found, with how many sessions it ends', async () => {
    const w = world([
      ['floti version', { stdout: 'floti 2.1.0 protocol 1.0 linux x64\n' }],
      ['floti update-stop --ask', { stdout: '2\n' }]
    ])
    const check = await w.installer.check({ transport: SSH })
    expect(check).toMatchObject({
      kind: 'offer',
      offer: {
        action: 'update',
        found: { version: '2.1.0', protocol: '1.0' },
        system: { os: 'linux', cpu: 'x64' },
        how: 'install',
        sessions: 2,
        talks: false
      }
    })
    expect(w.lines()).toEqual(['floti version', 'floti update-stop --ask'])
  })

  it('S13: a floti from before floti version is too old, its version from --version, its sessions unknown', async () => {
    const w = world([
      ['floti version', { code: 2, stderr: 'usage: floti host [--desktop <program>]\n' }],
      [SYSTEM_LINE, { stdout: 'Linux x86_64\n' }],
      ['floti --version', { stdout: 'floti 0.1.0\n' }],
      ['floti update-stop --ask', { code: 2, stderr: 'usage: floti host\n' }]
    ])
    expect(await w.installer.check({ transport: SSH })).toMatchObject({
      kind: 'offer',
      offer: { action: 'update', found: { version: '0.1.0', protocol: null }, sessions: null }
    })
  })

  it('S19: a newer floti says to update this Floti and offers nothing', async () => {
    const w = world([['floti version', { stdout: 'floti 3.0.0 protocol 2.0 linux x64\n' }]])
    expect(await w.installer.check({ transport: SSH })).toEqual({
      kind: 'newer',
      found: { version: '3.0.0', protocol: '2.0' },
      ours: '1.2',
      desktop: '2.6.0'
    })
  })

  it('S14: an update stops the old host for the update before anything is replaced, by the path the host keeps', async () => {
    const w = world([
      [`${STANDARD} version`, { stdout: 'floti 2.1.0 protocol 1.0 linux x64\n' }],
      [`${STANDARD} update-stop --ask`, { stdout: '3\n' }],
      [`${STANDARD} update-stop --stop`, {}],
      [INSTALLS, {}],
      [standaloneProbeLine('linux'), { stdout: probed('2.6.0') }]
    ])
    const check = await w.installer.check({ transport: SSH, floti: STANDARD })
    expect(check).toMatchObject({ offer: { sessions: 3 } })
    // Nothing is stopped before the yes.
    expect(w.lines()).toEqual([`${STANDARD} version`, `${STANDARD} update-stop --ask`])
    expect(await w.installer.install('offer-1')).toMatchObject({ ok: true, floti: STANDARD })
    expect(w.lines().slice(2)).toEqual([`${STANDARD} update-stop --stop`, INSTALLS, standaloneProbeLine('linux')])
  })

  const TOO_OLD: [string, Answer][] = [
    ['floti version', { stdout: 'floti 2.1.0 protocol 1.0 linux x64\n' }],
    ['floti update-stop --ask', { stdout: '1\n' }]
  ]

  it.each([
    ['no host is running', 'floti update-stop: no host is running on this computer.\n'],
    ['its floti has no update-stop', 'usage: floti host\n       floti version\n']
  ])('a PowerShell login’s status 1 is read by floti’s words: %s, so the update goes on', async (_name, stderr) => {
    const w = world([
      ['floti version', { stdout: 'floti 2.1.0 protocol 1.0 linux x64\n' }],
      ['floti update-stop --ask', { code: 1, stderr }],
      ['floti update-stop --stop', { code: 1, stderr }],
      [INSTALLS, {}],
      [standaloneProbeLine('linux'), { stdout: probed('2.6.0') }]
    ])
    await w.installer.check({ transport: SSH })
    expect(await w.installer.install('offer-1')).toMatchObject({ ok: true })
  })

  it('S14: without a yes, an update stops nothing', async () => {
    const w = world(TOO_OLD)
    await w.installer.check({ transport: SSH })
    w.installer.cancel('offer-1')
    expect(w.lines()).not.toContain('floti update-stop --stop')
  })

  it('S14: a stop that fails replaces nothing, and says the last line written there', async () => {
    const w = world([
      ...TOO_OLD,
      ['floti update-stop --stop', { code: 1, stderr: 'floti update-stop: the host did not stop within 60 s\n' }]
    ])
    await w.installer.check({ transport: SSH })
    expect(await w.installer.install('offer-1')).toEqual({
      ok: false,
      step: 'stop',
      lastLine: 'floti update-stop: the host did not stop within 60 s'
    })
    expect(w.lines()).not.toContain(INSTALLS)
  })

  it('S15: an install that fails there ends with its last line, unedited, though the old floti is still there', async () => {
    const stderr = 'curl: (6) Could not resolve host: floti.dev\n'
    const w = world([
      ...TOO_OLD,
      ['floti update-stop --stop', {}],
      [INSTALLS, { code: 6, stderr }],
      [standaloneProbeLine('linux'), { stdout: probed('2.1.0') }]
    ])
    await w.installer.check({ transport: SSH })
    expect(await w.installer.install('offer-1')).toEqual({
      ok: false,
      step: 'install',
      lastLine: 'curl: (6) Could not resolve host: floti.dev'
    })
  })

  it('S15: a command that fails once floti is in place failed at setup', async () => {
    const w = world(bare('2.6.0', { code: 1, stderr: 'floti setup: schtasks: Access is denied.\n' }))
    await w.installer.check({ transport: SSH })
    expect(await w.installer.install('offer-1')).toEqual({
      ok: false,
      step: 'setup',
      lastLine: 'floti setup: schtasks: Access is denied.'
    })
  })

  it('S17: a setup that registered the host with nobody signed in there is an install that worked, starting at the next sign-in', async () => {
    const w = world(bare('2.6.0', { code: 10, stdout: 'The Floti host starts at the next sign-in.\n' }))
    await w.installer.check({ transport: SSH })
    expect(await w.installer.install('offer-1')).toEqual({ ok: true, floti: STANDARD, startsAtNextSignIn: true })
  })

  it('stops waiting for an install at Stop waiting, or once the patience runs out, ending the run on this PC', async () => {
    for (const how of ['cancel', 'patience'] as const) {
      const timers = steppedTimers()
      const rules = bare()
      const w = world(rules, {
        patienceMs: PATIENCE,
        setTimeout: timers.setTimeout,
        clearTimeout: timers.clearTimeout,
        run: (argv, signal) => {
          const line = argv.at(-1) ?? ''
          if (line.startsWith('floti ')) return Promise.resolve({ code: 127, stdout: '', stderr: 'sh: 1: floti: not found' })
          if (line === SYSTEM_LINE) return Promise.resolve({ code: 0, stdout: 'Linux x86_64\n', stderr: '' })
          if (line !== INSTALLS) return Promise.resolve({ code: 127, stdout: '', stderr: '' })
          // A download that stops moving.
          return new Promise((resolve) => {
            signal?.addEventListener('abort', () => resolve({ code: null, stdout: 'Installing floti 2.6.0 for linux x64.\n', stderr: '' }))
          })
        }
      })
      await w.installer.check({ transport: SSH })
      const outcome = w.installer.install('offer-1')
      if (how === 'cancel') w.installer.cancel('offer-1')
      else timers.pass(PATIENCE)
      await expect(outcome).resolves.toEqual({
        ok: null,
        ended: 'stoppedWaiting',
        lastLine: 'Installing floti 2.6.0 for linux x64.'
      })
      expect(timers.waiting(PATIENCE)).toBe(false)
    }
  })

  it('a check whose transport fails says ssh’s own last line', async () => {
    const w = world([['floti ', { code: 255, stderr: 'me@build-box: Permission denied (publickey,password).\n' }]])
    expect(await w.installer.check({ transport: SSH })).toEqual({
      kind: 'failed',
      lastLine: 'me@build-box: Permission denied (publickey,password).',
      said: 'me@build-box: Permission denied (publickey,password).'
    })
    expect(w.lines()).toEqual(['floti version'])
  })

  it('S15: a login that prints text before floti version’s line fails the check, with the first line it printed', async () => {
    const w = world([['floti version', { stdout: 'Welcome to build-box!\nfloti 2.5.0 protocol 1.2 linux x64\n' }]])
    expect(await w.installer.check({ transport: SSH })).toEqual({
      kind: 'failed',
      lastLine: 'Welcome to build-box!',
      cause: 'loginOutput'
    })
  })

  it('S10: a transport whose program is not on this PC fails the check as missing, and runs nothing more', async () => {
    const w = world([['floti version', { code: null, error: 'Floti could not run ssh on this PC (ENOENT).', notFound: true }]])
    expect(await w.installer.check({ transport: SSH })).toEqual({
      kind: 'failed',
      lastLine: 'Floti could not run ssh on this PC (ENOENT).',
      cause: 'transportMissing'
    })
    expect(w.lines()).toEqual(['floti version'])
  })

  it('a check there that never answers is given up after a minute, with a plain line', async () => {
    for (const stuck of ['floti version', 'floti update-stop --ask']) {
      const timers = steppedTimers()
      let reached: () => void = () => undefined
      const waited = new Promise<void>((resolve) => (reached = resolve))
      const w = world([], {
        setTimeout: timers.setTimeout,
        clearTimeout: timers.clearTimeout,
        run: (argv, signal) => {
          if (argv.at(-1) !== stuck) {
            return Promise.resolve({ code: 0, stdout: 'floti 2.1.0 protocol 1.0 linux x64\n', stderr: '' })
          }
          return new Promise((resolve) => {
            signal?.addEventListener('abort', () => resolve({ code: null, stdout: '', stderr: '' }))
            reached()
          })
        }
      })
      const check = w.installer.check({ transport: SSH })
      await waited
      timers.pass(CHECK_PATIENCE_MS)
      await expect(check).resolves.toEqual({ kind: 'failed', lastLine: 'It did not answer within a minute.' })
    }
  })

  it('S8: the check is given the add’s signal, so Cancel stops the run under way', async () => {
    const signals: (AbortSignal | undefined)[] = []
    const w = world([], {
      run: async (_argv, signal) => {
        signals.push(signal)
        return { code: null, stdout: '', stderr: '' }
      }
    })
    const controller = new AbortController()
    await w.installer.check({ transport: SSH }, controller.signal)
    controller.abort()
    expect(signals[0]?.aborted).toBe(true)
  })
})

describe('the last line written there', () => {
  it('passes over the CLIXML PowerShell writes to a redirected standard error', () => {
    const stderr =
      'floti install: floti.exe did not match its SHA-256, so it was not installed.\r\n#< CLIXML\r\n<Objs Version="1.1.0.1"><Obj S="progress" RefId="0"></Obj></Objs>'
    expect(lastLineOf({ code: 1, stdout: '', stderr })).toBe(
      'floti install: floti.exe did not match its SHA-256, so it was not installed.'
    )
  })
})

describe('the install command', () => {
  it('runs floti.dev’s script with sh, failing when the download does', () => {
    expect(installCommand('linux')).toBe(`sh -c 's=$(curl -fsSL https://floti.dev/install.sh) && printf "%s\\n" "$s" | sh'`)
  })

  it('sends Windows the same as floti.dev says, encoded, so any login’s shell passes it on', () => {
    const line = installCommand('windows')
    expect(line).toMatch(/^powershell -NoProfile -NonInteractive -OutputFormat Text -EncodedCommand [A-Za-z0-9+/=]+$/)
    expect(line.length).toBeLessThan(8000)
    const decoded = Buffer.from(line.split(' ').at(-1) ?? '', 'base64').toString('utf16le')
    expect(decoded).toContain('irm https://floti.dev/install.ps1 | iex')
  })
})

describe('installing floti in a WSL distro', () => {
  /** The line a distro's shell runs, from what `wslLine` made of it. */
  const unwrapped = (line: string): string => {
    const wrapped = /^sh -c "echo ([A-Za-z0-9+/=]+) \| base64 -d \| sh"$/.exec(line)
    return wrapped?.[1] === undefined ? line : Buffer.from(wrapped[1], 'base64').toString('utf8')
  }

  function distroWorld(transport: HostTransport) {
    const runs: { argv: readonly string[]; line: string; how: RunHow | undefined }[] = []
    let installed = false
    const installer = createRemoteInstaller({
      hostVersionAfter: () => Promise.reject(new Error('Nothing waits for a host to connect again here.')),
      run: async (argv, _signal, how) => {
        const line = unwrapped(argv.at(-1) ?? '')
        runs.push({ argv, line, how })
        if (line.startsWith('floti ')) return { code: 127, stdout: '', stderr: 'sh: 1: floti: not found\n' }
        if (line === SYSTEM_LINE) return { code: 0, stdout: 'Linux x86_64\n', stderr: '' }
        if (line.startsWith('sh -c ')) installed = true
        if (line === standaloneProbeLine('linux') && installed) return { code: 0, stdout: probed('2.6.0'), stderr: '' }
        return { code: line === standaloneProbeLine('linux') ? 127 : 0, stdout: '', stderr: '' }
      },
      programs: { wsl: ['C:\\Windows\\System32\\wsl.exe'] },
      version: '2.6.0',
      protocol: { major: 1, minor: 2 },
      released: () => true,
      newId: () => 'offer-1',
      log: () => undefined
    })
    return { installer, runs, transport }
  }

  it('S3: this PC’s distro is checked and installed through wsl.exe -d Debian --, each line run as written and reaching the shell unaltered', async () => {
    const w = distroWorld({ kind: 'wsl', distro: 'Debian' })
    const check = await w.installer.check({ transport: w.transport })
    expect(check).toMatchObject({ kind: 'offer', offer: { system: { os: 'linux', cpu: 'x64' } } })
    expect(await w.installer.install('offer-1')).toMatchObject({ ok: true, floti: STANDARD })
    expect(w.runs.map((run) => run.argv.slice(0, 4))).toEqual(
      Array.from({ length: 6 }, () => ['C:\\Windows\\System32\\wsl.exe', '-d', 'Debian', '--'])
    )
    expect(w.runs.every((run) => run.how?.asWritten === true)).toBe(true)
    expect(w.runs.map((run) => run.line)).toEqual([
      'floti version',
      SYSTEM_LINE,
      standaloneProbeLine('linux'),
      INSTALLS,
      'floti version',
      standaloneProbeLine('linux')
    ])
    // Lines holding characters cmd reads went encoded.
    expect(w.runs[1]?.argv.at(-1)).toBe(wslLine(SYSTEM_LINE))
    expect(w.runs[3]?.argv.at(-1)).toBe(wslLine(INSTALLS))
  })

  it('S5: a distro on win-box is installed through ssh -o BatchMode=yes win-box wsl.exe -d Ubuntu --, the line as one argument', async () => {
    const w = distroWorld({
      kind: 'wsl',
      distro: 'Ubuntu',
      through: 'win-box'
    })
    await w.installer.check({ transport: w.transport })
    expect(await w.installer.install('offer-1')).toMatchObject({ ok: true })
    expect(
      w.runs.every((run) => run.argv.slice(0, -1).join(' ') === 'ssh -o BatchMode=yes win-box wsl.exe -d Ubuntu --')
    ).toBe(true)
    // Only the install is told as it goes: nothing else asks to run another way.
    expect(w.runs.filter((run) => run.how !== undefined).map((run) => run.line)).toEqual([INSTALLS])
  })

  it('wraps only a line holding characters cmd reads', () => {
    expect(wslLine('floti connect')).toBe('floti connect')
    expect(wslLine('a | b')).toMatch(/^sh -c "echo [A-Za-z0-9+/=]+ \| base64 -d \| sh"$/)
    expect(unwrapped(wslLine('echo %OS% & x > y'))).toBe('echo %OS% & x > y')
  })

  it('S10: reads what wsl.exe wrote as UTF-16LE, with or without a byte-order mark, and UTF-8 as it is', () => {
    const text = 'There is no distribution with the supplied name.\r\n'
    expect(decodeOutput(Buffer.from(text, 'utf16le'))).toBe(text)
    expect(decodeOutput(Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from(text, 'utf16le')]))).toBe(text)
    expect(decodeOutput(Buffer.from('Linux x86_64 – ünïcode\n', 'utf8'))).toBe('Linux x86_64 – ünïcode\n')
    expect(decodeOutput(new Uint8Array())).toBe('')
  })

  it('quotes a word as a Windows program’s runtime reads it back', () => {
    expect(windowsArgument('-d')).toBe('-d')
    expect(windowsArgument('')).toBe('""')
    expect(windowsArgument('C:\\Program Files\\nodejs\\node.exe')).toBe('"C:\\Program Files\\nodejs\\node.exe"')
    expect(windowsArgument('say "hi"')).toBe('"say \\"hi\\""')
    expect(windowsArgument('C:\\a b\\')).toBe('"C:\\a b\\\\"')
  })

  it('runs this PC’s wsl.exe as written on Windows: WSL_UTF8=1, the words before the line quoted, the line appended as it is', async () => {
    const calls: {
      command: string
      args: string[]
      options: TransportSpawnOptions
    }[] = []
    const spawn = (command: string, args: string[], options: TransportSpawnOptions): ChildProcess => {
      calls.push({ command, args, options })
      const child = Object.assign(new EventEmitter(), {
        stdout: new EventEmitter(),
        stderr: new EventEmitter(),
        stdin: null,
        kill: () => true
      })
      queueMicrotask(() => {
        child.stdout.emit('data', Buffer.from('Debian\r\n', 'utf16le'))
        child.stdout.emit('end')
        child.stderr.emit('end')
        child.emit('exit', 0, null)
        child.emit('close', 0, null)
      })
      return child as unknown as ChildProcess
    }
    const run = spawnTransportRun(spawn, { PATH: 'x' }, 'win32')
    const said = await run(['C:\\Program Files\\wsl.exe', '-d', 'My Distro', '--', 'floti connect'], undefined, {
      asWritten: true
    })
    expect(said.stdout).toBe('Debian\r\n')
    expect(calls[0]?.options).toMatchObject({
      windowsVerbatimArguments: true,
      env: { PATH: 'x', WSL_UTF8: '1' }
    })
    expect(calls[0]?.args).toEqual(['-d', '"My Distro"', '--', 'floti connect'])
    expect(calls[0]?.options.argv0).toBe('"C:\\Program Files\\wsl.exe"')
  })

  it('a stopped run answers at once, though its program’s pipes are still held', async () => {
    const child = Object.assign(new EventEmitter(), {
      stdout: new PassThrough(),
      stderr: new PassThrough(),
      stdin: new PassThrough(),
      // Its end is never heard of, as when a process it started holds the pipes.
      kill: () => true
    })
    const run = spawnTransportRun(() => child as unknown as ChildProcess, {}, 'linux')
    const stop = new AbortController()
    const ran = run(['ssh', 'box', 'floti version'], stop.signal)
    child.stdout.write('one line\n')
    stop.abort()
    await expect(ran).resolves.toMatchObject({ code: null })
    expect(child.stdout.destroyed).toBe(true)
  })

  it('tells a run’s progress the last line it has written each time it changes, a line split across chunks once whole', async () => {
    const spawn = (): ChildProcess => {
      const child = Object.assign(new EventEmitter(), {
        stdout: new EventEmitter(),
        stderr: new EventEmitter(),
        stdin: null,
        kill: () => true
      })
      queueMicrotask(() => {
        child.stdout.emit('data', Buffer.from('Downloading floti-2.6.0-linux-x64.\n'))
        child.stdout.emit('data', Buffer.from('\n'))
        child.stdout.emit('data', Buffer.from('floti is updated'))
        child.stdout.emit('data', Buffer.from(' from 2.5.0 to 2.6.0.\n'))
        child.emit('close', 0, null)
      })
      return child as unknown as ChildProcess
    }
    const said: string[] = []
    const run = spawnTransportRun(spawn, {}, 'linux')
    await run(['ssh', 'me@build-box', 'floti update --floti-only'], undefined, { progress: (line) => said.push(line) })
    expect(said).toEqual([
      'Downloading floti-2.6.0-linux-x64.',
      'floti is updated from 2.5.0 to 2.6.0.'
    ])
  })
})

/** Timers a test steps by hand: nothing waits on the clock. */
function steppedTimers() {
  const pending = new Map<number, { run: () => void; ms: number }>()
  let next = 1
  return {
    setTimeout: (run: () => void, ms: number): unknown => {
      const id = next++
      pending.set(id, { run, ms })
      return id
    },
    clearTimeout: (timer: unknown): void => {
      pending.delete(timer as number)
    },
    /** Whether a timer of `ms` is waiting. */
    waiting: (ms: number): boolean => [...pending.values()].some((timer) => timer.ms === ms),
    /** Runs every waiting timer of `ms`, as if that long had passed. */
    pass(ms: number): void {
      for (const [id, timer] of [...pending]) {
        if (timer.ms !== ms) continue
        pending.delete(id)
        timer.run()
      }
    }
  }
}

const PATIENCE = 600_000
const GRACE = 15_000

/**
 * An added host's Update floti, with its connection, its login and the clock
 * faked: a floti older than this desktop's is offered an update even while this
 * desktop can talk to it, and one with `floti update` runs that, over the
 * host's connection when there is one and over its login otherwise.
 */
describe('updating an added host’s floti from the desktop', () => {
  const PROTOCOL_3_1 = { major: 3, minor: 1 }
  const HOST = { id: 'h-build', transport: SSH }
  const IDLE: P.UpdateState = {
    running: '2.5.0',
    channel: 'stable',
    unavailable: null,
    newest: '2.6.0',
    checkedAt: '2026-11-11T08:00:00Z',
    failed: null,
    checking: false,
    installing: null,
    installFailed: null
  }
  const step = (line: string): P.UpdateState => ({ ...IDLE, installing: { line, waitingForApp: false } })

  const OLDER = ['floti version', { stdout: 'floti 2.5.0 protocol 3.1 linux x64\n' }] as [string, Answer]
  const UPDATES = ['floti update --floti-only', { stdout: 'floti is updated from 2.5.0 to 2.6.0.\n' }] as [string, Answer]

  it('offers a floti older than this Floti’s, which it can talk to, floti update, connected or not', async () => {
    for (const connection of [null, new FakeConnection()]) {
      const w = world([OLDER], { protocol: PROTOCOL_3_1 })
      expect(await w.installer.checkUpdate(HOST, connection?.asConnection() ?? null)).toEqual({
        kind: 'offer',
        id: 'offer-1',
        offer: {
          system: { os: 'linux', cpu: 'x64', label: 'Linux x64' },
          found: { version: '2.5.0', protocol: '3.1' },
          action: 'update',
          how: 'flotiUpdate',
          sessions: null,
          talks: true
        }
      })
      // Nothing is stopped or counted, and the host is not asked anything yet.
      expect(w.lines()).toEqual(['floti version'])
      expect(connection?.sent.filter((request) => request.channel.startsWith('update:')) ?? []).toEqual([])
    }
  })

  it('adding the same host finds it ready: only an added host’s Update floti offers an update to a floti it can talk to', async () => {
    const w = world([OLDER], { protocol: PROTOCOL_3_1 })
    expect(await w.installer.check({ transport: SSH })).toMatchObject({ kind: 'ready' })
  })

  it('a floti as new as this Floti’s is ready, and nothing is offered', async () => {
    const w = world([['floti version', { stdout: 'floti 2.6.0 protocol 3.1 linux x64\n' }]], { protocol: PROTOCOL_3_1 })
    expect(await w.installer.checkUpdate(HOST, null)).toMatchObject({ kind: 'ready' })
  })

  it('a floti too old to talk to that has floti update runs it over its login, adding it or updating it', async () => {
    for (const adding of [true, false]) {
      const w = world([OLDER, UPDATES], { protocol: { major: 3, minor: 2 } })
      const check = adding ? await w.installer.check({ transport: SSH }) : await w.installer.checkUpdate(HOST, null)
      expect(check).toMatchObject({ offer: { action: 'update', how: 'flotiUpdate', sessions: null, talks: false } })
      expect(await w.installer.install('offer-1')).toMatchObject({ ok: true })
      // Nothing is stopped: its sessions run on.
      expect(w.lines()).toEqual(['floti version', 'floti update --floti-only'])
    }
  })

  it('a build that was never released updates nothing on another computer, as it installs nothing', async () => {
    const w = world([OLDER], { protocol: PROTOCOL_3_1, released: () => false })
    expect(await w.installer.checkUpdate(HOST, null)).toMatchObject({
      kind: 'noBuild',
      reason: 'This build of Floti was never released.',
      fix: 'Install Floti on that computer by hand.'
    })
    await expect(w.installer.install('offer-1')).rejects.toThrow('no longer open')
  })

  it('a preview desktop brings a floti from before --preview to its channel’s newest first, up to date or not', async () => {
    for (const first of [{ code: 0 }, { code: 1, stdout: 'floti 3.5.0 is up to date on stable (its newest is 3.5.0).\n' }]) {
      const w = world(
        [
          ['floti version', { stdout: 'floti 3.5.0 protocol 3.1 linux x64\n' }],
          ['floti update --floti-only', first],
          ['floti update --preview', {}]
        ],
        { protocol: PROTOCOL_3_1, version: '3.7.0-preview.2' }
      )
      await w.installer.checkUpdate(HOST, null)
      expect(await w.installer.install('offer-1')).toMatchObject({ ok: true })
      expect(w.lines()).toEqual(['floti version', 'floti update --floti-only', 'floti update --preview 3.7.0-preview.2'])
    }
  })

  it('a floti older than this Floti’s without floti update is updated by the install, saying the sessions it ends', async () => {
    const w = world(
      [
        ['floti version', { stdout: 'floti 2.5.0 protocol 3.0 linux x64\n' }],
        ['floti update-stop --ask', { stdout: '2\n' }]
      ],
      { protocol: { major: 3, minor: 0 } }
    )
    expect(await w.installer.checkUpdate(HOST, null)).toMatchObject({
      offer: { how: 'install', action: 'update', sessions: 2, talks: true }
    })
    expect(w.lines()).toEqual(['floti version', 'floti update-stop --ask'])
  })

  it('runs floti update --floti-only over the same login by the path the host keeps, showing its output as it goes', async () => {
    const said: string[] = []
    const runs: { line: string; how: RunHow | undefined }[] = []
    const w = world([], {
      protocol: PROTOCOL_3_1,
      run: async (argv, _signal, how) => {
        const line = argv.at(-1) ?? ''
        runs.push({ line, how })
        if (line.endsWith(' version')) return { code: 0, stdout: 'floti 2.5.0 protocol 3.1 linux x64\n', stderr: '' }
        how?.progress?.('Downloading floti-2.6.0-linux-x64.')
        how?.progress?.('floti is updated from 2.5.0 to 2.6.0.')
        return { code: 0, stdout: 'Downloading floti-2.6.0-linux-x64.\nfloti is updated from 2.5.0 to 2.6.0.\n', stderr: '' }
      }
    })
    await w.installer.checkUpdate({ ...HOST, floti: STANDARD }, null)
    const outcome = await w.installer.install('offer-1', (line) => said.push(line))
    expect(outcome).toEqual({ ok: true, floti: STANDARD, startsAtNextSignIn: false })
    expect(runs.map((run) => run.line)).toEqual([`${STANDARD} version`, `${STANDARD} update --floti-only`])
    expect(said).toEqual(['Downloading floti-2.6.0-linux-x64.', 'floti is updated from 2.5.0 to 2.6.0.'])
  })

  it('a preview desktop updates to its own version with floti update --preview, over the login even when connected', async () => {
    const host = new FakeConnection()
    const NEW_ENOUGH: [string, Answer] = ['floti version', { stdout: 'floti 3.6.0 protocol 3.1 linux x64\n' }]
    const w = world([NEW_ENOUGH, ['floti update --preview 3.7.0-preview.2', {}]], {
      protocol: PROTOCOL_3_1,
      version: '3.7.0-preview.2'
    })
    await w.installer.checkUpdate(HOST, host.asConnection())
    expect(await w.installer.install('offer-1')).toMatchObject({ ok: true })
    expect(w.lines()).toEqual(['floti version', 'floti update --preview 3.7.0-preview.2'])
    expect(host.payloads('update:check')).toEqual([])
  })

  it('a floti already up to date on its channel is its own outcome, not a failure', async () => {
    const w = world(
      [OLDER, ['floti update --floti-only', { code: 4, stdout: 'floti 2.5.0 is up to date on stable (its newest is 2.5.0).\n' }]],
      { protocol: PROTOCOL_3_1 }
    )
    await w.installer.checkUpdate(HOST, null)
    expect(await w.installer.install('offer-1')).toEqual({
      ok: null,
      ended: 'upToDate',
      lastLine: 'floti 2.5.0 is up to date on stable (its newest is 2.5.0).'
    })
  })

  it('reads up to date from floti’s words where a PowerShell login reports its status as 1', async () => {
    const w = world(
      [OLDER, ['floti update --floti-only', { code: 1, stdout: 'floti 2.5.0 is up to date on stable (its newest is 2.5.0).\n' }]],
      { protocol: PROTOCOL_3_1 }
    )
    await w.installer.checkUpdate(HOST, null)
    expect(await w.installer.install('offer-1')).toMatchObject({ ok: null, ended: 'upToDate' })
  })

  it('a floti update that fails there says its last line, at the update step', async () => {
    const w = world(
      [OLDER, ['floti update', { code: 1, stderr: 'floti update: floti-2.6.0-linux-x64 does not match its signature.\n' }]],
      { protocol: PROTOCOL_3_1 }
    )
    await w.installer.checkUpdate(HOST, null)
    expect(await w.installer.install('offer-1')).toEqual({
      ok: false,
      step: 'update',
      lastLine: 'floti update: floti-2.6.0-linux-x64 does not match its signature.'
    })
  })

  it('stops waiting for a floti update over the login at Stop waiting, or once the patience runs out, ending the run on this PC', async () => {
    for (const how of ['cancel', 'patience'] as const) {
      const timers = steppedTimers()
      const stopped: AbortSignal[] = []
      const w = world([], {
        protocol: PROTOCOL_3_1,
        patienceMs: PATIENCE,
        setTimeout: timers.setTimeout,
        clearTimeout: timers.clearTimeout,
        run: (argv, signal) => {
          if ((argv.at(-1) ?? '').endsWith(' version')) {
            return Promise.resolve({ code: 0, stdout: 'floti 2.5.0 protocol 3.1 linux x64\n', stderr: '' })
          }
          // A run that never ends by itself, as one stuck on its network.
          return new Promise((resolve) => {
            signal?.addEventListener('abort', () => {
              stopped.push(signal)
              resolve({ code: null, stdout: 'Downloading floti-2.6.0-linux-x64.\n', stderr: '' })
            })
          })
        }
      })
      await w.installer.checkUpdate(HOST, null)
      const outcome = w.installer.install('offer-1')
      expect(timers.waiting(PATIENCE)).toBe(true)
      if (how === 'cancel') w.installer.cancel('offer-1')
      else timers.pass(PATIENCE)
      await expect(outcome).resolves.toEqual({
        ok: null,
        ended: 'stoppedWaiting',
        lastLine: 'Downloading floti-2.6.0-linux-x64.'
      })
      expect(stopped).toHaveLength(1)
      expect(timers.waiting(PATIENCE)).toBe(false)
    }
  })

  /** A connected host, its check answering `state`, and its update taken and run. */
  async function checked(state: P.UpdateState, rules: [string, Answer][] = [OLDER]) {
    const host = new FakeConnection().answer('update:check', () => state)
    const w = world(rules, { protocol: PROTOCOL_3_1 })
    await w.installer.checkUpdate(HOST, host.asConnection())
    return { host, w, outcome: await w.installer.install('offer-1') }
  }

  it('a connected host is made to look for a new version, and one whose channel has nothing newer is up to date', async () => {
    const u = await checked({ ...IDLE, newest: '2.5.0' })
    expect(u.host.payloads('update:check')).toEqual([null])
    expect(u.host.payloads('update:install')).toEqual([])
    expect(u.outcome).toEqual({ ok: null, ended: 'upToDate', lastLine: null })
  })

  it('a check that could not look fails the update with why, though an older one had found a newer floti', async () => {
    for (const newest of [null, '2.6.0']) {
      const u = await checked({ ...IDLE, newest, failed: 'Could not reach floti.dev.' })
      expect(u.outcome).toEqual({ ok: false, step: 'update', lastLine: 'Could not reach floti.dev.' })
      expect(u.host.payloads('update:install')).toEqual([])
    }
  })

  it('an update already running there is followed, not called up to date', async () => {
    const running = { ...step('Downloading floti-2.6.0-linux-x64.'), newest: null }
    const host = new FakeConnection()
      .answer('update:check', () => running)
      .answer('update:install', () => null)
    const w = world([OLDER], { protocol: PROTOCOL_3_1, hostVersionAfter: async () => '2.6.0' })
    await w.installer.checkUpdate(HOST, host.asConnection())
    const asked = new Promise<void>((resolve) =>
      host.answer('update:install', () => {
        resolve()
        return null
      })
    )
    const outcome = w.installer.install('offer-1')
    await asked
    host.snapshot('update:state', running)
    host.close()
    await expect(outcome).resolves.toEqual({ ok: true, startsAtNextSignIn: false })
  })

  it('a connected host that does not keep floti up to date is updated over its login', async () => {
    const u = await checked({ ...IDLE, unavailable: 'notStandalone' }, [OLDER, UPDATES])
    expect(u.w.lines()).toEqual(['floti version', 'floti update --floti-only'])
    expect(u.outcome).toMatchObject({ ok: true })
  })

  it('a host that relaunched before it answered the check went well once it connects again newer', async () => {
    const host = new FakeConnection().answer('update:check', () => {
      throw new HostConnectionEnded('The connection to the host was closed.')
    })
    const w = world([OLDER], { protocol: PROTOCOL_3_1, hostVersionAfter: async () => '2.6.0' })
    await w.installer.checkUpdate(HOST, host.asConnection())
    expect(await w.installer.install('offer-1')).toEqual({ ok: true, startsAtNextSignIn: false })
  })

  it('Stop waiting ends a check that does not answer', async () => {
    const host = new FakeConnection().answer('update:check', () => new Promise(() => undefined) as never)
    const w = world([OLDER], { protocol: PROTOCOL_3_1 })
    await w.installer.checkUpdate(HOST, host.asConnection())
    const outcome = w.installer.install('offer-1')
    w.installer.cancel('offer-1')
    await expect(outcome).resolves.toEqual({ ok: null, ended: 'stoppedWaiting', lastLine: null })
  })

  /** A connected host's update under way: its offer taken, `update:install` answered. */
  async function updatingOverConnection(hostVersionAfter: RemoteInstallDeps['hostVersionAfter']) {
    const host = new FakeConnection().answer('update:check', () => IDLE)
    const timers = steppedTimers()
    const said: string[] = []
    const w = world([OLDER], {
      protocol: PROTOCOL_3_1,
      hostVersionAfter,
      patienceMs: PATIENCE,
      graceMs: GRACE,
      setTimeout: timers.setTimeout,
      clearTimeout: timers.clearTimeout
    })
    await w.installer.checkUpdate(HOST, host.asConnection())
    const asked = new Promise<void>((resolve) =>
      host.answer('update:install', () => {
        resolve()
        return null
      })
    )
    const outcome = w.installer.install('offer-1', (line) => said.push(line))
    await asked
    return { host, timers, said, outcome, installer: w.installer }
  }

  it('follows the update over the connection, showing each step, and it went well once the host connects again on a newer floti', async () => {
    const after: string[] = []
    const u = await updatingOverConnection(async (id) => {
      after.push(id)
      return '2.6.0'
    })
    expect(u.host.payloads('update:install')).toEqual([null])
    u.host.push('update:state', step('Downloading floti-2.6.0-linux-x64.'))
    u.host.push('update:state', step('floti is updated from 2.5.0 to 2.6.0.'))
    u.host.close()
    await expect(u.outcome).resolves.toEqual({ ok: true, startsAtNextSignIn: false })
    expect(after).toEqual(['h-build'])
    expect(u.said).toEqual([
      'Looking for a new version…',
      'Downloading floti-2.6.0-linux-x64.',
      'floti is updated from 2.5.0 to 2.6.0.',
      'Waiting for the host to connect…'
    ])
    expect(u.host.subscriptions.has('update:state')).toBe(false)
    expect(u.timers.waiting(PATIENCE)).toBe(false)
  })

  it('an update that ends its run before the connection ends, as the old host does while it stops, still waits for the connection', async () => {
    const u = await updatingOverConnection(async () => '2.6.0')
    u.host.push('update:state', step('floti is updated from 2.5.0 to 2.6.0.'))
    u.host.push('update:state', IDLE)
    expect(u.timers.waiting(GRACE)).toBe(true)
    u.host.close()
    await expect(u.outcome).resolves.toEqual({ ok: true, startsAtNextSignIn: false })
    expect(u.timers.waiting(GRACE)).toBe(false)
  })

  it('an update that ends its run and keeps the connection past the grace is unconfirmed, with its last line', async () => {
    const u = await updatingOverConnection(async () => '2.6.0')
    u.host.push('update:state', step('floti update could not ask the host to start floti 2.6.0.'))
    u.host.push('update:state', IDLE)
    u.timers.pass(GRACE)
    await expect(u.outcome).resolves.toEqual({
      ok: null,
      ended: 'unconfirmed',
      lastLine: 'floti update could not ask the host to start floti 2.6.0.'
    })
  })

  it('a host that connects again on the same floti, as after a dropped link, is unconfirmed, naming what it runs', async () => {
    const u = await updatingOverConnection(async () => '2.5.0')
    u.host.push('update:state', step('Downloading floti-2.6.0-linux-x64.'))
    u.host.close()
    await expect(u.outcome).resolves.toEqual({
      ok: null,
      ended: 'unconfirmed',
      lastLine: 'The host connected again as 2.5.0.'
    })
  })

  it('a host that has not connected again when the patience runs out, or at Stop waiting, is stopped waiting', async () => {
    for (const how of ['cancel', 'patience'] as const) {
      const u = await updatingOverConnection(
        (_id, signal) => new Promise((resolve) => signal.addEventListener('abort', () => resolve(null)))
      )
      u.host.push('update:state', step('floti is updated from 2.5.0 to 2.6.0.'))
      u.host.close()
      await vi.waitFor(() => expect(u.said.at(-1)).toContain('Waiting for the host to connect'))
      if (how === 'cancel') u.installer.cancel('offer-1')
      else u.timers.pass(PATIENCE)
      await expect(u.outcome).resolves.toEqual({
        ok: null,
        ended: 'stoppedWaiting',
        lastLine: 'floti is updated from 2.5.0 to 2.6.0.'
      })
    }
  })

  it('a failed update says the line it failed with', async () => {
    const u = await updatingOverConnection(async () => '2.6.0')
    u.host.push('update:state', step('Starting floti update.'))
    u.host.push('update:state', { ...IDLE, installFailed: 'floti-2.6.0-linux-x64 does not match its SHA-256 in update.json.' })
    await expect(u.outcome).resolves.toEqual({
      ok: false,
      step: 'update',
      lastLine: 'floti-2.6.0-linux-x64 does not match its SHA-256 in update.json.'
    })
  })
})

describe('following a floti update over a host’s connection', () => {
  const IDLE: P.UpdateState = {
    running: '2.5.0',
    channel: 'stable',
    unavailable: null,
    newest: '2.6.0',
    checkedAt: null,
    failed: null,
    checking: false,
    installing: null,
    installFailed: null
  }
  const step = (line: string): P.UpdateState => ({ ...IDLE, installing: { line, waitingForApp: false } })

  function following(host: FakeConnection) {
    const timers = steppedTimers()
    const stop = new AbortController()
    const said: string[] = []
    const end = followUpdate(host.asConnection(), {
      signal: stop.signal,
      progress: (line) => said.push(line),
      graceMs: GRACE,
      setTimeout: timers.setTimeout,
      clearTimeout: timers.clearTimeout
    })
    return { end, timers, stop, said }
  }

  it('a state from before the update started is not its end', async () => {
    const host = new FakeConnection()
    const asked = new Promise<void>((resolve) =>
      host.answer('update:install', () => {
        resolve()
        return null
      })
    )
    const f = following(host)
    host.snapshot('update:state', IDLE)
    expect(f.timers.waiting(GRACE)).toBe(false)
    await asked
    host.push('update:state', step('Starting floti update.'))
    host.close()
    await expect(f.end).resolves.toEqual({ kind: 'ended', lastLine: 'Starting floti update.' })
    expect(f.said).toEqual(['Starting floti update.'])
  })

  it('a refused update:install is the host’s reason', async () => {
    const host = new FakeConnection().answer('update:install', () => {
      throw new Error('This host does not update itself: it runs a floti from inside the desktop app.')
    })
    await expect(following(host).end).resolves.toEqual({
      kind: 'failed',
      lastLine: 'This host does not update itself: it runs a floti from inside the desktop app.'
    })
  })

  it('a connection that ended before the host answered is the host’s relaunch after its check', async () => {
    const host = new FakeConnection()
    host.close()
    host.answer('update:install', () => new Promise<null>(() => undefined) as unknown as null)
    await expect(following(host).end).resolves.toEqual({ kind: 'ended', lastLine: null })
  })

  it('a stopped wait ends at once, unsubscribed', async () => {
    const host = new FakeConnection()
    const f = following(host)
    host.push('update:state', step('Downloading floti-2.6.0-linux-x64.'))
    f.stop.abort()
    await expect(f.end).resolves.toEqual({ kind: 'stopped', lastLine: 'Downloading floti-2.6.0-linux-x64.' })
    expect(host.subscriptions.has('update:state')).toBe(false)
  })

})
