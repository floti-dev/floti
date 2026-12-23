import { spawn } from 'node:child_process'
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import type { RemoteHost } from '@floti/core/types'
import { afterEach, describe, expect, inject, it, vi } from 'vitest'
import { PATIENCE } from '../../../../../test/patience'
import { RUN_ROOT } from '../../../../../test/run-root'
import { connectHost, type HostConnection } from '../../shared/host/client'
import { flotiBinary, type HostChild, type HostPlaces } from './launcher'
import type { FlotiPage } from './page-link'
import { createRemoteHostLinks, type RemoteHostLinks } from './remote'
import {
  hostKeyPinned,
  openRemotePageBridge,
  remoteClientFolder,
  startRemoteHost,
  type RemoteLauncherDeps
} from './remote-launcher'

/**
 * Main's links to a host on another computer and a window's connection
 * beside main's, against the real thing: the `floti` this checkout built, a
 * `floti host` in this test's own folders standing for the host on another
 * computer, and test/fake-ssh's `ssh`, which runs each line it is given here.
 *
 * It needs the built binary, which the Rust jobs build and the TypeScript
 * jobs do not, so it runs where `floti` has been built and is skipped
 * elsewhere; `remote.test.ts` proves the order and the waits on every OS.
 */

const REPO = resolve(import.meta.dirname, '../../../../..')
const BUILT: HostPlaces = {
  appMode: 'dev',
  dataDir: REPO,
  packaged: false,
  resourcesPath: REPO,
  repoRoot: REPO,
  templatesDir: REPO,
  execPath: process.execPath,
  appPath: REPO
}
const FLOTI = flotiBinary(BUILT, { platform: process.platform, env: process.env })
const SSH = join(REPO, 'test', 'fake-ssh', 'ssh.mjs')
const OWNER = pathToFileURL(join(REPO, 'test', 'fake-agents', 'common.mjs')).href
const LISTENING = /^Floti host is listening at /m
const BOX: RemoteHost = { id: 'h-box', name: 'build-box', transport: { kind: 'ssh', target: 'me@build-box' } }

/** Every process this test started, ended when it ends, by its own pid. */
const started: HostChild[] = []
afterEach(() => {
  for (const child of started.splice(0)) child.kill()
})

/** Starts `floti` with `args` in `env`'s folders. */
function floti(args: string[], env: NodeJS.ProcessEnv) {
  const child = spawn(FLOTI, args, { env, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true })
  started.push(child)
  const exited = new Promise<number | null>((done) => child.once('exit', (code) => done(code)))
  return { child, exited }
}

/** Starts `floti host` in `env`'s folders and resolves once it says it is listening. */
async function startHost(env: NodeJS.ProcessEnv): Promise<{ exited: Promise<number | null> }> {
  const { child, exited } = floti(['host'], env)
  let said = ''
  await new Promise<void>((done, fail) => {
    child.stdout.on('data', (chunk: Buffer) => {
      said += chunk.toString()
      if (LISTENING.test(said)) done()
    })
    child.once('error', fail)
    void exited.then(() => fail(new Error(`floti host exited before listening: ${said}`)))
  })
  return { exited }
}

/** Waits for `check` to pass, for as long as any test waits. */
const eventually = (check: () => void): Promise<void> => vi.waitFor(check, { timeout: PATIENCE })

const running = (pid: number): boolean => {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}

/** Main's links in a data folder of the test's, with every bridge main starts recorded in `events`. */
function desktop(dataDir: string, env: NodeJS.ProcessEnv, events: string[]): RemoteHostLinks {
  const places: HostPlaces = { ...BUILT, dataDir }
  const folderOf = (host: RemoteHost): string => remoteClientFolder(places, process.platform, host.id)
  const launcher = (who: string): RemoteLauncherDeps => ({
    platform: process.platform,
    env,
    exists: existsSync,
    spawn: (command, args, options) => {
      events.push(`${who} starts`)
      const child = spawn(command, args, options)
      started.push(child)
      return child
    },
    appVersion: '0.0.0',
    log: () => undefined,
    programs: { ssh: [process.execPath, SSH] }
  })
  let connection = 1
  return createRemoteHostLinks({
    start: async (host, trying) => {
      const connected = await startRemoteHost(places, launcher('main'), {
        folder: folderOf(host),
        transport: host.transport,
        deviceName: 'my laptop',
        ...trying
      })
      events.push('main is connected')
      return connected
    },
    pinned: (host) => hostKeyPinned(folderOf(host), launcher('nobody')),
    openBridge: (host, data) =>
      openRemotePageBridge(places, launcher('window'), { folder: folderOf(host), transport: host.transport }, data),
    forget: (host) => rm(folderOf(host), { recursive: true, force: true }),
    changed: () => undefined,
    isFlotiPage: () => true,
    appVersion: '0.0.0',
    nextConnection: () => connection++,
    now: () => performance.now(),
    log: () => undefined,
    setTimeout: (run, ms) => setTimeout(run, ms),
    clearTimeout: (timer) => clearTimeout(timer as NodeJS.Timeout)
  })
}

/** A window that connects to the host over its own page link, as the renderer does. */
async function openWindow(links: RemoteHostLinks): Promise<HostConnection> {
  let receive: (bytes: Uint8Array) => void = () => undefined
  let end: (why: string | null) => void = () => undefined
  const page: FlotiPage = {
    id: 1,
    send: (channel, payload) => {
      if (channel === 'hostLink:data' && 'bytes' in payload) receive(payload.bytes)
      else if ('why' in payload) end(payload.why)
    },
    onGone: () => undefined
  }
  const pages = links.pageLinks(BOX.id)!
  const opened = await pages.open(page)
  if (!('connection' in opened)) throw new Error(opened.unreachable)
  return connectHost({
    transport: {
      start(receiver) {
        receive = (bytes) => receiver.data(bytes)
        end = (why) => receiver.end(why)
      },
      write: (bytes) => pages.send(page.id, opened.connection, bytes),
      end: () => pages.close(page.id, opened.connection)
    },
    appVersion: '0.0.0',
    capabilities: ['terminal']
  })
}

describe.runIf(existsSync(FLOTI))('main’s connection to a host on another computer and the window’s, through floti', () => {
  it(
    'a first connection pins the key alone; a known host’s two start together; a host removed while both hang leaves no process',
    { timeout: PATIENCE * 4 },
    async () => {
      const root = await mkdtemp(join(inject(RUN_ROOT), 'both connections '))
      const home = join(root, 'home')
      const dataDir = join(root, 'desktop data')
      await mkdir(home, { recursive: true })
      const transportLog = join(root, 'transport.jsonl')
      const env: NodeJS.ProcessEnv = {
        ...process.env,
        HOME: home,
        USERPROFILE: home,
        FLOTI_DATA_DIR: join(root, 'host', 'data'),
        FLOTI_LOG_DIR: join(root, 'host', 'logs'),
        FLOTI_CONFIG_DIR: join(root, 'host', 'config'),
        FLOTI_RUNTIME_DIR: join(root, 'run'),
        FAKE_SSH_FLOTI: FLOTI,
        FAKE_SSH_LOG: transportLog
      }
      const host = await startHost(env)
      const connected = (links: RemoteHostLinks): Promise<void> =>
        eventually(() => expect(links.states()[BOX.id]?.state).toBe('connected'))

      // Never reached before: main's connection runs alone and pins the key.
      const first: string[] = []
      const adding = desktop(dataDir, env, first)
      adding.sync([BOX])
      await connected(adding)
      expect(first).toEqual(['main starts', 'main is connected'])
      expect((await openWindow(adding)).welcome.away).toBe(true)
      expect(first).toEqual(['main starts', 'main is connected', 'window starts'])
      await adding.quit(() => false)

      // The next start of the desktop: both logins run at once, and the window takes the one beside main's.
      const second: string[] = []
      const known = desktop(dataDir, env, second)
      known.sync([BOX])
      await connected(known)
      expect((await openWindow(known)).welcome.away).toBe(true)
      expect(second).toEqual(['main starts', 'window starts', 'main is connected'])
      await known.quit(() => false)

      // Every ssh there was has ended with its bridge.
      const logins = readFileSync(transportLog, 'utf8').trim().split('\n')
      for (const line of logins) {
        const { pid, options } = JSON.parse(line) as { pid: number; options: string[] }
        expect(options).toEqual(['BatchMode=yes'])
        await eventually(() => expect(running(pid)).toBe(false))
      }

      // A login that hangs: both are opening when the host is removed.
      const pids = join(root, 'hanging')
      await mkdir(pids)
      const hang = join(root, 'hang.mjs')
      await writeFile(
        hang,
        [
          `import { writeFileSync } from 'node:fs'`,
          `import { watchOwner } from ${JSON.stringify(OWNER)}`,
          `watchOwner(${JSON.stringify(root)}, () => process.exit(1))`,
          `setInterval(() => undefined, 60_000)`,
          `writeFileSync(${JSON.stringify(pids)} + '/' + process.pid, '')`
        ].join('\n')
      )
      const hanging = desktop(dataDir, env, [])
      hanging.sync([{ ...BOX, transport: { kind: 'command', program: process.execPath, args: [hang] } }])
      await eventually(() => expect(readdirSync(pids)).toHaveLength(2))
      hanging.sync([])
      await eventually(() => expect(readdirSync(pids).filter((pid) => running(Number(pid)))).toEqual([]))
      await eventually(() => expect(existsSync(remoteClientFolder({ dataDir }, process.platform, BOX.id))).toBe(false))

      const stop = floti(['update-stop', '--stop'], env)
      expect(await stop.exited).toBe(0)
      await host.exited
    }
  )
})
