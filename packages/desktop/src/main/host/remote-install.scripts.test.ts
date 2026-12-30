import { execFile, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, lstatSync } from 'node:fs'
import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises'
import { createServer, type Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { delimiter, join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { promisify } from 'node:util'
import type { FlotiOs, HostTransport } from '@floti/core/types'
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest'
import { PATIENCE } from '../../../../../test/patience'
import { RUN_ROOT } from '../../../../../test/run-root'
import { createRemoteInstaller, spawnTransportRun, type RemoteInstallDeps, type RunTransport } from './remote-install'

/**
 * The install command the desktop sends a host's computer, run for real on
 * this one, against a stand-in for floti.dev's script served from this
 * computer, and HOME or LOCALAPPDATA in the test's own folder, so nothing is
 * installed for real. And the install steps of scripts/install, which
 * floti.dev's scripts carry.
 */

const REPO = resolve(import.meta.dirname, '../../../../..')
const CARRY = join(REPO, 'test', 'fake-ssh', 'carry.mjs')
const TRANSPORT: HostTransport = { kind: 'command', program: process.execPath, args: [CARRY] }
const WINDOWS = process.platform === 'win32'
const OS: FlotiOs = WINDOWS ? 'windows' : process.platform === 'darwin' ? 'macos' : 'linux'
const VERSION = '9.9.9'
/** The CPU the computer says it has: one floti has a build for on its OS, whatever this machine's is. */
const CPU = OS === 'macos' ? 'arm64' : 'x64'
/** What that computer answers the check's line for its OS and CPU. */
const SYSTEM = { windows: 'Windows_NT AMD64', macos: 'Darwin arm64', linux: 'Linux x86_64' }[OS]

/**
 * A stand-in for floti.dev's install script: it puts `floti` where floti goes
 * and ends as setup would, with `status`. On Windows `floti` is compiled
 * there, so the check's own line can run it; `$env:STAND_IN` picks a failure.
 */
const STAND_IN: Record<'windows' | 'posix', (status: number) => string> = {
  windows: (status) => `function Get-Floti {
  if ($env:STAND_IN -eq 'refuses') { [Console]::Error.WriteLine('floti install: the stand-in refuses.'); return }
  $dir = Join-Path $env:LOCALAPPDATA 'Programs\\Floti\\bin'
  New-Item -ItemType Directory -Force -Path $dir | Out-Null
  $code = 'class F { static void Main() { System.Console.WriteLine("floti ${VERSION} protocol 1.0 windows ${CPU}"); } }'
  Add-Type -TypeDefinition $code -OutputAssembly (Join-Path $dir 'floti.exe') -OutputType ConsoleApplication
  Write-Host 'Installing floti ${VERSION}.'
  & cmd /c exit ${status}
}
Get-Floti
`,
  posix: (status) => `
if [ "$STAND_IN" = refuses ]; then echo "floti install: the stand-in refuses." >&2; exit 1; fi
mkdir -p "$HOME/.local/bin"
printf '#!/bin/sh\\necho "floti ${VERSION} protocol 1.0 ${OS} ${CPU}"\\n' > "$HOME/.local/bin/floti"
chmod 755 "$HOME/.local/bin/floti"
echo "Installing floti ${VERSION}."
exit ${status}
`
}

let server: Server
let site: string

beforeAll(async () => {
  server = createServer((request, response) => {
    const [, status, name] = request.url?.split('/') ?? []
    const script = name === 'install.ps1' ? STAND_IN.windows : name === 'install.sh' ? STAND_IN.posix : null
    if (script === null) {
      response.writeHead(404).end()
      return
    }
    response.writeHead(200, { 'Content-Type': 'text/plain' }).end(script(Number(status)))
  })
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  site = `http://127.0.0.1:${String((server.address() as AddressInfo).port)}`
})

afterAll(() => new Promise<void>((done) => server.close(() => done())))

async function computer(name: string): Promise<{ root: string; env: NodeJS.ProcessEnv; installed: string }> {
  const root = await mkdtemp(join(inject(RUN_ROOT), `${name} `))
  const home = join(root, 'home dir')
  const local = join(home, 'AppData', 'Local')
  await mkdir(local, { recursive: true })
  const installed = WINDOWS ? join(local, 'Programs', 'Floti', 'bin', 'floti.exe') : join(home, '.local', 'bin', 'floti')
  return { root, env: { ...process.env, HOME: home, LOCALAPPDATA: local }, installed }
}

function installer(run: RunTransport, deps: Partial<RemoteInstallDeps> = {}): ReturnType<typeof createRemoteInstaller> {
  return createRemoteInstaller({
    hostVersionAfter: () => Promise.reject(new Error('Nothing waits for a host to connect again here.')),
    run,
    version: VERSION,
    protocol: { major: 1, minor: 0 },
    released: () => true,
    log: () => undefined,
    ...deps
  })
}

/** Checks the computer, which has no floti, installs what it offers from `from`, and hears what it says. */
async function checkAndInstall(run: RunTransport, from: string, transport: HostTransport = TRANSPORT) {
  const said: string[] = []
  const each = installer(run, { site: from })
  const check = await each.check({ transport })
  expect(check).toMatchObject({ kind: 'offer', offer: { how: 'install', action: 'install' } })
  const outcome = await each.install(check.kind === 'offer' ? check.id : '', (line) => said.push(line))
  return { outcome, said }
}

describe('the install command, run where floti goes', () => {
  /** A login through the fake ssh, which finds no `floti` on its PATH and plays the probe for one installed. */
  const carried = (env: NodeJS.ProcessEnv, extra: NodeJS.ProcessEnv = {}): RunTransport =>
    spawnTransportRun(spawn, {
      ...env,
      FAKE_SSH_SYSTEM: SYSTEM,
      FAKE_SSH_MISSING_LINE: 'floti ',
      FAKE_SSH_STANDALONE_VERSION: `floti ${VERSION} protocol 1.0 ${OS} ${CPU}`,
      ...extra
    })

  it(
    'finds the floti the install scripts put there when the login’s PATH has no such folder, and keeps it by its full path',
    { timeout: PATIENCE },
    async () => {
      const { env, installed } = await computer('standalone')
      await mkdir(resolve(installed, '..'), { recursive: true })
      await writeFile(installed, 'the floti there\n')
      const check = await installer(carried(env)).check({ transport: TRANSPORT })
      expect(check).toMatchObject({ kind: 'ready', floti: installed, found: { version: VERSION } })
    }
  )

  it(
    'S10: runs the script, says what it says as it comes, and reads a setup that waits for the next sign-in',
    { timeout: PATIENCE },
    async () => {
      const { env, installed } = await computer('install')
      const { outcome, said } = await checkAndInstall(carried(env), `${site}/10`)
      expect(outcome).toEqual({ ok: true, floti: installed, startsAtNextSignIn: true })
      expect(said).toContain(`Installing floti ${VERSION}.`)
      expect(existsSync(installed)).toBe(true)
    }
  )

  it.each([
    ['a script that gives up before it installs', '0', { STAND_IN: 'refuses' }, /^floti install: the stand-in refuses\.$/],
    ['a download of the script that fails', 'gone/0', {}, /404/]
  ])('S15: %s is a failed install with its plain last line', { timeout: PATIENCE }, async (_name, path, extra, line) => {
    const { env } = await computer('failed')
    const { outcome } = await checkAndInstall(carried(env, extra), `${site}/${path}`)
    expect(outcome).toMatchObject({ ok: false, step: 'install' })
    expect(outcome.ok === false ? outcome.lastLine : '').toMatch(line)
  })
})

/** PowerShell 7 on this computer, or undefined where it has none. */
const PWSH = [
  ...(process.env.PATH ?? '').split(delimiter),
  join(process.env.ProgramFiles ?? '', 'PowerShell', '7'),
  join(process.env.LOCALAPPDATA ?? '', 'Microsoft', 'WindowsApps')
]
  .map((folder) => join(folder, 'pwsh.exe'))
  // lstat: the Microsoft Store's alias is a link `stat` cannot follow.
  .find((path) => {
    try {
      return lstatSync(path) !== null
    } catch {
      return false
    }
  })

/** Each shell Windows' OpenSSH may run a login's line in, and how it is given the line. */
const SHELLS = [
  { shell: 'cmd', program: 'cmd.exe', flags: ['/d', '/c'], asWritten: true },
  { shell: 'Windows PowerShell', program: 'powershell.exe', flags: ['-NoProfile', '-c'], asWritten: false },
  { shell: 'PowerShell 7', program: PWSH ?? '', flags: ['-NoProfile', '-c'], asWritten: false }
]

describe.runIf(WINDOWS)('the check and the install, through each shell of a Windows login', () => {
  it.for(SHELLS)(
    '$shell: a computer with no floti is named, installed on and found',
    { timeout: PATIENCE },
    async ({ program, flags, asWritten }, { skip }) => {
      if (program === '') skip()
      const { env, installed } = await computer('shell')
      // No floti on PATH: this computer's own is never asked anything.
      const system = process.env.SystemRoot ?? 'C:\\Windows'
      const path = [join(system, 'System32'), join(system, 'System32', 'WindowsPowerShell', 'v1.0')].join(delimiter)
      const there = { ...env }
      for (const name of Object.keys(there)) if (name.toUpperCase() === 'PATH') delete there[name]
      const run = spawnTransportRun(
        (_program, args, options) =>
          spawn(program, [...flags, args.at(-1) ?? ''], {
            ...options,
            ...(asWritten ? { windowsVerbatimArguments: true } : {})
          }),
        { ...there, PATH: path }
      )
      // Status 10: a setup with nobody signed in, which a PowerShell login would report as 1.
      const { outcome, said } = await checkAndInstall(run, `${site}/10`, { kind: 'ssh', target: 'me@build-box' })
      // Plain lines alone: none of PowerShell's XML.
      expect(said.filter((line) => line.includes('<') || line.includes('CLIXML'))).toEqual([])
      expect(said).toContain(`Installing floti ${VERSION}.`)
      expect(outcome).toEqual({ ok: true, floti: installed, startsAtNextSignIn: true })
      // The path kept, which has a space, is one this shell runs.
      expect(await installer(run).check({ transport: { kind: 'ssh', target: 'me@build-box' }, floti: installed })).toMatchObject({
        kind: 'ready',
        found: { version: VERSION }
      })
    }
  )
})

describe('the install steps floti.dev’s scripts carry', () => {
  const run = promisify(execFile)
  const script = join(REPO, 'scripts', 'install', WINDOWS ? 'install.ps1' : 'install.sh')
  const steps = (env: NodeJS.ProcessEnv, args: string[]) =>
    WINDOWS
      ? run('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', script, ...args], { env })
      : run('sh', [script, ...args], { env })

  it(
    'S15: download the release’s file and put it in place only when its SHA-256 matches, the floti there left as it was otherwise',
    { timeout: PATIENCE },
    async () => {
      const { root, env, installed } = await computer('steps')
      const release = join(root, 'release v9.9.9')
      await mkdir(release)
      const bytes = Buffer.from('floti from the release\n')
      await writeFile(join(release, 'floti-file'), bytes)
      const from = pathToFileURL(release).href
      const sha256 = createHash('sha256').update(bytes).digest('hex')

      expect((await steps(env, [VERSION, 'floti-file', sha256, from])).stdout.trim()).toBe(installed)
      expect((await readFile(installed)).equals(bytes)).toBe(true)

      await writeFile(join(release, 'floti-file'), 'something else\n')
      await expect(steps(env, [VERSION, 'floti-file', sha256, from])).rejects.toMatchObject({
        stderr: expect.stringMatching(/floti install: .*SHA-256/)
      })
      expect((await readFile(installed)).equals(bytes)).toBe(true)
    }
  )
})
