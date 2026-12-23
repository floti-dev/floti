import type { HostTransport } from '@floti/core/types'
import { describe, expect, it } from 'vitest'
import { FakeChild, answersRestart, connects, type Program } from '../../../test/fake-child'
import { FrameDecoder, encodeFrame } from './frame'
import { BRIDGE_EXIT, type HostPlaces } from './launcher'
import {
  KEY_CHANGED_LINE,
  RemoteHostError,
  askRemoteHostRestart,
  hostKeyPinned,
  openRemotePageBridge,
  STOPPED_LINE,
  remoteClientFolder,
  startRemoteHost,
  type RemoteLauncherDeps
} from './remote-launcher'

const PLACES: HostPlaces = {
  appMode: 'dev',
  dataDir: 'C:\\Users\\me\\AppData\\Local\\Floti Dev\\dev\\floti-data',
  packaged: false,
  resourcesPath: 'C:\\Program Files\\Floti\\resources',
  repoRoot: 'C:\\src\\my floti',
  templatesDir: 'C:\\Users\\me\\AppData\\Local\\Floti Dev\\dev\\floti-data\\templates',
  execPath: 'C:\\src\\my floti\\node_modules\\electron\\dist\\electron.exe',
  appPath: 'C:\\src\\my floti\\packages\\desktop'
}
const FLOTI = 'C:\\src\\my floti\\target\\debug\\floti.exe'
const FOLDER = 'C:\\Users\\me\\AppData\\Local\\Floti Dev\\dev\\floti-data\\remote-hosts\\0123456789abcdef'
const SSH: HostTransport = { kind: 'ssh', target: 'me@build-box' }
const COMMAND: HostTransport = {
  kind: 'command',
  program: 'C:\\Windows\\System32\\wsl.exe',
  args: ['-d', 'Ubuntu 24.04', '--']
}

/** The user's own environment, which the bridge and its ssh get as it is. */
const USER_ENV = { PATH: 'C:\\Windows', SSH_AUTH_SOCK: '\\\\.\\pipe\\openssh-ssh-agent' }

function world(programs: Program[]) {
  const spawned: FakeChild[] = []
  /** Everything written on each bridge's standard input, from the start. */
  const input: Uint8Array[][] = []
  const log: string[] = []
  const deps: RemoteLauncherDeps = {
    platform: 'win32',
    env: USER_ENV,
    exists: () => true,
    spawn: (command, args, options) => {
      const child = new FakeChild(command, args, options)
      spawned.push(child)
      const written: Uint8Array[] = []
      input.push(written)
      child.stdin.on('data', (chunk: Uint8Array) => written.push(chunk))
      const program = programs.shift()
      if (program === undefined) throw new Error(`nothing scripted for ${args.join(' ')}`)
      program(child)
      return child
    },
    appVersion: '2.4.0',
    log: (line) => log.push(line)
  }
  return { deps, spawned, input, log }
}

/** A bridge whose transport wrote `lines` on standard error and ended with `code`. */
const endsWith =
  (code: number, ...lines: string[]): Program =>
  (child) => {
    for (const line of lines) child.stderr.write(`${line}\r\n`)
    queueMicrotask(() => child.exit(code))
  }

async function remoteError(promise: Promise<unknown>): Promise<RemoteHostError> {
  const error = await promise.then(
    () => null,
    (caught: unknown) => caught
  )
  expect(error).toBeInstanceOf(RemoteHostError)
  return error as RemoteHostError
}

describe('reaching a host on another computer', () => {
  it('S6: runs the user’s own ssh in batch mode with the target as typed and adds no other option', async () => {
    const w = world([connects])
    const host = await startRemoteHost(PLACES, w.deps, {
      folder: FOLDER,
      transport: SSH,
      deviceName: 'my laptop'
    })

    const [bridge] = w.spawned
    expect(bridge?.command).toBe(FLOTI)
    expect(bridge?.args).toEqual(['bridge', FOLDER, '--', 'ssh', '-o', 'BatchMode=yes', 'me@build-box'])
    // Nothing that would skip a host-key check, and no file of the user's named.
    expect(bridge?.args.join(' ')).not.toMatch(/StrictHostKeyChecking|UserKnownHostsFile|known_hosts|IdentityFile|\.ssh/)
    // The user's environment as it is: their agent, their PATH; no Floti folders of this run.
    expect(bridge?.options.env).toBe(USER_ENV)
    expect(bridge?.options.windowsHide).toBe(true)
    expect(host.startedHost).toBe(false)
    await host.close()
  })

  it('S6: types nothing into the transport: all the bridge is given is protocol frames', async () => {
    const w = world([connects])
    const host = await startRemoteHost(PLACES, w.deps, {
      folder: FOLDER,
      transport: SSH,
      deviceName: 'my laptop'
    })
    await host.close()
    const decoder = new FrameDecoder()
    for (const chunk of w.input[0] ?? []) decoder.push(chunk)
    const frames: string[] = []
    for (let next = decoder.next(); next !== null; next = decoder.next()) {
      frames.push('message' in next ? next.message.type : 'not a frame')
    }
    // The hello, and nothing a person would type: no password, no yes.
    expect(frames).toEqual(['hello'])
  })

  it('S4: runs a custom command as its program and arguments, with no shell', async () => {
    const w = world([connects])
    const host = await startRemoteHost(PLACES, w.deps, {
      folder: FOLDER,
      transport: COMMAND,
      deviceName: 'my laptop'
    })
    expect(w.spawned[0]?.args).toEqual([
      'bridge',
      FOLDER,
      '--',
      'C:\\Windows\\System32\\wsl.exe',
      '-d',
      'Ubuntu 24.04',
      '--'
    ])
    expect(w.spawned[0]?.options).not.toHaveProperty('shell')
    await host.close()
  })

  it.each([
    ['a password', 'me@build-box: Permission denied (publickey,password).'],
    ['a host key to accept', 'Host key verification failed.'],
    ['a host it cannot reach', 'ssh: connect to host build-box port 22: Connection timed out'],
    ['a name it cannot resolve', 'ssh: Could not resolve hostname build-box: No such host is known. ']
  ])('S6: ssh that needs %s fails with its last line, unedited', async (_need, line) => {
    const w = world([endsWith(BRIDGE_EXIT.transportEnded, 'debug: an earlier line', line)])
    const error = await remoteError(
      startRemoteHost(PLACES, w.deps, {
        folder: FOLDER,
        transport: SSH,
        deviceName: 'my laptop'
      })
    )
    expect(error.lastLine).toBe(line)
  })

  it('says that no Floti host runs there in floti connect’s own words', async () => {
    const w = world([endsWith(BRIDGE_EXIT.unreachable, 'floti connect: no Floti host is running there.')])
    const error = await remoteError(
      startRemoteHost(PLACES, w.deps, {
        folder: FOLDER,
        transport: SSH,
        deviceName: 'my laptop'
      })
    )
    expect(error.lastLine).toBe('floti connect: no Floti host is running there.')
  })

  it('S4: a window’s own bridge goes through the same transport and the same client folder', async () => {
    const w = world([endsWith(BRIDGE_EXIT.transportEnded, 'Connection to build-box closed by remote host.')])
    const bridge = openRemotePageBridge(PLACES, w.deps, { folder: FOLDER, transport: SSH }, () => undefined)
    expect(w.spawned[0]?.args).toEqual(['bridge', FOLDER, '--', 'ssh', '-o', 'BatchMode=yes', 'me@build-box'])
    await expect(bridge.ended).resolves.toBe('Connection to build-box closed by remote host.')
  })

  it('S7: a host that proves another key than the one pinned is said to have changed its key, in the bridge’s own words', async () => {
    const line = 'floti bridge: the host proved key SHA256:new, not SHA256:pinned, which this client pinned for it.'
    const w = world([endsWith(BRIDGE_EXIT.hostNotProven, line)])
    const error = await remoteError(
      startRemoteHost(PLACES, w.deps, {
        folder: FOLDER,
        transport: SSH,
        deviceName: 'my laptop'
      })
    )
    expect(error.keyChanged).toBe(true)
    expect(error.lastLine).toBe(line)
    // With nothing written, it still says the key changed.
    const quiet = world([endsWith(BRIDGE_EXIT.hostNotProven)])
    const said = await remoteError(
      startRemoteHost(PLACES, quiet.deps, {
        folder: FOLDER,
        transport: SSH,
        deviceName: 'my laptop'
      })
    )
    expect(said).toMatchObject({
      keyChanged: true,
      lastLine: KEY_CHANGED_LINE
    })
    // Any other failure is no changed key.
    const other = world([endsWith(BRIDGE_EXIT.transportEnded, 'Host key verification failed.')])
    expect(
      (
        await remoteError(
          startRemoteHost(PLACES, other.deps, {
            folder: FOLDER,
            transport: SSH,
            deviceName: 'my laptop'
          })
        )
      ).keyChanged
    ).toBe(false)
  })

  it('S4: names this device with the computer’s name in its hello, and passes the bridge nothing but its folder and the transport', async () => {
    const w = world([connects])
    const host = await startRemoteHost(PLACES, w.deps, {
      folder: FOLDER,
      transport: SSH,
      deviceName: 'my-laptop'
    })
    await host.close()
    const decoder = new FrameDecoder()
    for (const chunk of w.input[0] ?? []) decoder.push(chunk)
    const first = decoder.next()
    expect(
      first !== null && 'message' in first && first.message.type === 'hello' ? first.message.client : null
    ).toEqual({
      name: 'Floti 2.4.0',
      kind: 'desktop',
      deviceName: 'my-laptop'
    })
    expect(w.spawned[0]?.args.join(' ')).not.toMatch(/--pair|--approve|devices/)
  })

  it('keeps each host’s keys in a folder of its own inside Floti’s data, whatever its id', () => {
    const one = remoteClientFolder(PLACES, 'win32', 'h-build')
    const other = remoteClientFolder(PLACES, 'win32', '..\\..\\escape')
    expect(one).toMatch(/^C:\\Users\\me\\AppData\\Local\\Floti Dev\\dev\\floti-data\\remote-hosts\\[0-9a-f]{16}$/)
    expect(other).toMatch(/^C:\\Users\\me\\AppData\\Local\\Floti Dev\\dev\\floti-data\\remote-hosts\\[0-9a-f]{16}$/)
    expect(one).not.toBe(other)
    expect(remoteClientFolder(PLACES, 'win32', 'h-build')).toBe(one)
  })
})

describe('the floti a host keeps, and a host that refuses this Floti', () => {
  it('S16: gives the bridge the full path of the floti Floti installed there, before the transport', async () => {
    const w = world([connects])
    const host = await startRemoteHost(PLACES, w.deps, {
      folder: FOLDER,
      transport: SSH,
      floti: '/home/me/.local/bin/floti',
      deviceName: 'my laptop'
    })
    expect(w.spawned[0]?.args).toEqual([
      'bridge',
      FOLDER,
      '--floti',
      '/home/me/.local/bin/floti',
      '--',
      'ssh',
      '-o',
      'BatchMode=yes',
      'me@build-box'
    ])
    await host.close()
  })

  it('S18: a host that refuses the hello hands on both protocol versions and the side to update', async () => {
    const refuses: Program = (child) => {
      const decoder = new FrameDecoder()
      child.stdin.on('data', (chunk: Uint8Array) => {
        decoder.push(chunk)
        for (let next = decoder.next(); next !== null; next = decoder.next()) {
          if ('message' in next && next.message.type === 'hello') {
            child.stdout.write(
              encodeFrame({
                type: 'refused',
                host: { major: 0, minor: 9 },
                client: { major: 1, minor: 0 },
                update: 'host',
                message: 'This host speaks protocol 0.9 and Floti speaks 1.0: update floti there.'
              })
            )
          }
        }
      })
      child.stdin.once('end', () => child.exit(BRIDGE_EXIT.closed))
    }
    const w = world([refuses])
    const error = await remoteError(
      startRemoteHost(PLACES, w.deps, {
        folder: FOLDER,
        transport: SSH,
        deviceName: 'my laptop'
      })
    )
    expect(error.refused).toEqual({ host: '0.9', client: '1.0', update: 'host' })
  })
})

describe('asking a remote host what a restart would end', () => {
  it('sends restartAsk in place of hello through its own bridge in the host’s client folder, and reads the host’s answer', async () => {
    const asked: string[] = []
    const w = world([answersRestart({ hostVersion: '2.3.0', sessions: 4, keeperLink: 1 }, asked)])
    const state = await askRemoteHostRestart(PLACES, w.deps, {
      folder: FOLDER,
      transport: SSH,
      floti: '/home/me/.local/bin/floti',
      deviceName: 'my-pc'
    })
    expect(state).toMatchObject({ hostVersion: '2.3.0', sessions: 4, keeperLink: 1 })
    expect(asked).toEqual(['restartAsk'])
    expect(w.spawned[0]?.args).toEqual([
      'bridge',
      FOLDER,
      '--floti',
      '/home/me/.local/bin/floti',
      '--',
      'ssh',
      '-o',
      'BatchMode=yes',
      'me@build-box'
    ])
    expect(w.spawned[0]?.options.env).toEqual(USER_ENV)
  })

  it('a bridge that ends before the host answers says its last line', async () => {
    const w = world([endsWith(BRIDGE_EXIT.transportEnded, 'ssh: connect to host build-box port 22: Connection refused')])
    const error = await remoteError(
      askRemoteHostRestart(PLACES, w.deps, { folder: FOLDER, transport: SSH, deviceName: 'my-pc' })
    )
    expect(error.lastLine).toBe('ssh: connect to host build-box port 22: Connection refused')
    // The log has the kind of failure: ssh's line names the host.
    expect(w.log).toEqual(['host: asking a remote host what a restart would end failed (unreachable)'])
  })
})

describe('a connection ended before it connected', () => {
  it('ends its bridge with every process that started, says it was stopped, and ends nothing once connected', async () => {
    const w = world([() => undefined, connects])
    const ended: number[] = []
    w.deps.treeKill = (pid) => {
      ended.push(pid)
      w.spawned.find((child) => child.pid === pid)?.kill()
    }
    const target = { folder: FOLDER, transport: SSH, deviceName: 'my laptop' }
    const stopping = new AbortController()
    let running = 0
    const hanging = startRemoteHost(PLACES, w.deps, {
      ...target,
      signal: stopping.signal,
      started: () => (running += 1)
    })
    expect(running).toBe(1)
    stopping.abort()
    expect((await remoteError(hanging)).lastLine).toBe(STOPPED_LINE)
    expect(ended).toEqual([w.spawned[0]?.pid])

    const later = new AbortController()
    const host = await startRemoteHost(PLACES, w.deps, { ...target, signal: later.signal })
    later.abort()
    expect(ended).toHaveLength(1)
    await host.close()
    // Its bridge has exited: its process id may be another program's by now.
    host.kill?.()
    expect(ended).toHaveLength(1)
  })

  it('a host’s key is pinned once its client folder holds it', () => {
    const files = new Set<string>()
    const deps = { platform: 'win32' as const, exists: (path: string) => files.has(path) }
    expect(hostKeyPinned(FOLDER, deps)).toBe(false)
    files.add(`${FOLDER}\\host.pub`)
    expect(hostKeyPinned(FOLDER, deps)).toBe(true)
  })
})

describe('a bridge whose connection stopped answering', () => {
  it('main’s and a page’s are ended with every process they started, by their own process ids, and nothing else', async () => {
    const w = world([connects, () => undefined])
    const ended: number[] = []
    // The tree kill ends the fake bridge it names, as ending its tree would.
    w.deps.treeKill = (pid) => {
      ended.push(pid)
      w.spawned.find((child) => child.pid === pid)?.kill()
    }
    const host = await startRemoteHost(PLACES, w.deps, { folder: FOLDER, transport: SSH, deviceName: 'my laptop' })
    const page = openRemotePageBridge(PLACES, w.deps, { folder: FOLDER, transport: SSH }, () => undefined)
    const [main, pageChild] = w.spawned
    expect(ended).toEqual([])

    host.kill?.()
    expect(ended).toEqual([main?.pid])
    await main?.inputClosed()
    // The connection ends at once, not when the transport notices.
    await expect(host.connection.ended).resolves.toBe('The connection to the local host was closed.')
    expect(pageChild?.running).toBe(true)

    page.kill?.()
    expect(ended).toEqual([main?.pid, pageChild?.pid])
    await pageChild?.inputClosed()
    await page.ended
    expect(pageChild?.running).toBe(false)
  })
})
