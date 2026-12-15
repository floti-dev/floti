import { describe, expect, it } from 'vitest'
import { PATIENCE } from '../../../../../test/patience'
import { RUN_ROOT_PREFIX } from '../../../../../test/run-root'
import { FakeChild, answersRestart, connects, connectsAs, type Program } from '../../../test/fake-child'
import { FrameDecoder, encodeFrame } from './frame'
import { KEEPER_LINK_VERSION, PROTOCOL_VERSION } from './protocol'
import {
  HOST_ALREADY_RUNNING_EXIT,
  HOST_RETRY_MS,
  HOST_START_DEADLINE_MS,
  LocalHostError,
  LocalHostRefusedError,
  NothingToRestart,
  LONGEST_SOCKET_NAME,
  SOCKET_PATH_MAX,
  carriedFloti,
  clientFolder,
  connectUpdatingLocalHost,
  failedTargetKey,
  desktopArgs,
  desktopProgram,
  flotiBinary,
  fromBeforeRestart,
  hostEnvironment,
  hostLogsFolder,
  oldHostOffer,
  localHostRestartFrame,
  restartLocalHost,
  restartOffer,
  standaloneFloti,
  startLocalHost,
  withoutAppImage,
  type HostPlaces,
  type LauncherDeps
} from './launcher'

/** The local-host failure sentences end at their cause. */
const END = '.'

const WIN_PLACES: HostPlaces = {
  appMode: 'dev',
  dataDir: 'C:\\Users\\me\\AppData\\Local\\Floti Dev\\dev\\floti-data',
  packaged: false,
  resourcesPath: 'C:\\Program Files\\Floti\\resources',
  repoRoot: 'C:\\src\\my floti',
  templatesDir: 'C:\\Users\\me\\AppData\\Local\\Floti Dev\\dev\\floti-data\\templates',
  execPath: 'C:\\src\\my floti\\node_modules\\electron\\dist\\electron.exe',
  appPath: 'C:\\src\\my floti\\packages\\desktop'
}

/** How the host the desktop starts is run: told which desktop started it. */
const HOST_PROGRAM = `host --desktop ${WIN_PLACES.execPath} --desktop-arg ${WIN_PLACES.appPath}`

/** A bridge that says one line, which a real one would never put a secret in, and exits with `code`. */
const exits =
  (code: number): Program =>
  (child) => {
    child.stderr.write('floti bridge: something with code 7Q2K-9XZD in it\n')
    queueMicrotask(() => child.exit(code))
  }

/** A host that says it is listening, and runs until it is killed. */
const listens: Program = (child) => {
  child.stdout.write('Floti host is listening at \\\\.\\pipe\\floti-1f2e.\r\n')
  child.stdout.write('Floti host said something after, with key 0123abcd.\n')
}

/** `floti wait-host-exit` with no host holding the folders: it exits 0 at once. */
const foldersFree: Program = (child) => queueMicrotask(() => child.exit(0))

/** `floti wait-host-exit` run on a floti from before it: the usage line, and the usage status. */
const cannotWait: Program = (child) => {
  child.stderr.write('usage: floti host [--desktop <program>]\n')
  queueMicrotask(() => child.exit(2))
}

/** `floti wait-host-exit` whose host never let go of the folders. */
const stillHeld: Program = (child) => {
  child.stderr.write('floti wait-host-exit: the host had not let go of its data folder within 30s.\n')
  queueMicrotask(() => child.exit(1))
}

const SOCKET_TOO_LONG = 'could not listen on /var/folders/x/T/floti-1f2e/floti.sock: path must be shorter than SUN_LEN'
const FROM_SSH = 'The Floti host starts at your sign-in, not from an SSH session, so it was not started.'

/**
 * A host that did not start: it says other things first, and its reason last,
 * on standard output. As with a real process, the exit can be seen before the
 * last of its output has been read.
 */
const saysWhyItDidNotStart =
  (reason: string): Program =>
  (child) => {
    child.stdout.write('Floti host said something first, with key 0123abcd.\n')
    queueMicrotask(() => {
      child.exitCode = 1
      child.emit('exit', 1, null)
      child.stdout.end(`Floti host did not start: ${reason}\n`)
      child.stderr.end()
    })
  }

/** A host that finds another still holding its folders, and exits saying so. */
const foldersHeld: Program = (child) => queueMicrotask(() => child.exit(HOST_ALREADY_RUNNING_EXIT))

class World {
  readonly spawned: FakeChild[] = []
  readonly log: string[] = []
  readonly timers: Array<() => void> = []
  private readonly bridges: Program[]
  private readonly hosts: Program[]

  constructor(
    { bridges = [connects], hosts = [listens] }: { bridges?: Program[]; hosts?: Program[] } = {},
    private readonly present = true
  ) {
    this.bridges = [...bridges]
    this.hosts = [...hosts]
  }

  deps(overrides: Partial<LauncherDeps> = {}): LauncherDeps {
    return {
      platform: 'win32',
      env: { PATH: 'C:\\Windows' },
      tmpdir: () => 'C:\\Temp',
      exists: () => this.present,
      spawn: (command, args, options) => {
        const child = new FakeChild(command, args, options)
        this.spawned.push(child)
        const program = args[0] === 'bridge' ? this.bridges.shift() : this.hosts.shift()
        if (program === undefined) throw new Error(`nothing scripted for ${args.join(' ')}`)
        program(child)
        return child
      },
      appVersion: '2.4.0',
      log: (line) => this.log.push(line),
      setTimeout: (run) => {
        this.timers.push(run)
        return this.timers.length
      },
      clearTimeout: () => {},
      ...overrides
    }
  }

  programs(): string[] {
    return this.spawned.map((child) => child.args.join(' '))
  }
}

async function refusal(promise: Promise<unknown>): Promise<string> {
  const error = await promise.then(
    () => null,
    (caught: unknown) => caught
  )
  expect(error).toBeInstanceOf(LocalHostError)
  return (error as Error).message
}

describe('the local host launcher', { timeout: PATIENCE }, () => {
  describe('where it looks for floti', () => {
    it('looks beside a packaged build’s resources, and in the checkout’s debug build otherwise', () => {
      expect(flotiBinary({ ...WIN_PLACES, packaged: true }, { platform: 'win32', env: {} })).toBe(
        'C:\\Program Files\\Floti\\resources\\floti.exe'
      )
      expect(flotiBinary(WIN_PLACES, { platform: 'win32', env: {} })).toBe('C:\\src\\my floti\\target\\debug\\floti.exe')
      expect(
        flotiBinary(WIN_PLACES, {
          platform: 'win32',
          env: { CARGO_TARGET_DIR: 'D:\\cargo target' }
        })
      ).toBe('D:\\cargo target\\debug\\floti.exe')
      const mac: HostPlaces = {
        ...WIN_PLACES,
        resourcesPath: '/Applications/Floti.app/Contents/Resources',
        repoRoot: '/src/floti'
      }
      expect(flotiBinary({ ...mac, packaged: true }, { platform: 'darwin', env: {} })).toBe(
        '/Applications/Floti.app/Contents/Resources/floti'
      )
      expect(flotiBinary(mac, { platform: 'linux', env: {} })).toBe('/src/floti/target/debug/floti')
    })

    it('runs floti installed on its own once the installed app uses it, and the carried one until then', () => {
      const installed: HostPlaces = { ...WIN_PLACES, appMode: 'installed', packaged: true }
      const env = { LOCALAPPDATA: 'C:\\Users\\Me Too\\AppData\\Local' }
      const carried = 'C:\\Program Files\\Floti\\resources\\floti.exe'
      expect(flotiBinary(installed, { platform: 'win32', env })).toBe(carried)
      expect(flotiBinary({ ...installed, useStandalone: true }, { platform: 'win32', env })).toBe(
        'C:\\Users\\Me Too\\AppData\\Local\\Programs\\Floti\\bin\\floti.exe'
      )
      // The carried one stays what Settings > Hosts sends and install-self copies.
      expect(carriedFloti({ ...installed, useStandalone: true }, { platform: 'win32', env })).toBe(carried)
      // With no folder of the user's to name, the carried one.
      expect(flotiBinary({ ...installed, useStandalone: true }, { platform: 'win32', env: {} })).toBe(carried)
    })

    it('finds floti installed on its own where the install scripts put it', () => {
      expect(standaloneFloti({ platform: 'win32', env: { LOCALAPPDATA: 'C:\\Users\\me\\AppData\\Local' } })).toBe(
        'C:\\Users\\me\\AppData\\Local\\Programs\\Floti\\bin\\floti.exe'
      )
      // No guess from the profile folder, as the host makes none.
      expect(standaloneFloti({ platform: 'win32', env: { USERPROFILE: 'C:\\Users\\me' } })).toBeNull()
      expect(standaloneFloti({ platform: 'win32', env: {} })).toBeNull()
      expect(standaloneFloti({ platform: 'darwin', env: { HOME: '/Users/me' } })).toBe('/Users/me/.local/bin/floti')
      expect(standaloneFloti({ platform: 'linux', env: { HOME: '/home/me' } })).toBe('/home/me/.local/bin/floti')
      expect(standaloneFloti({ platform: 'linux', env: {} })).toBeNull()
    })

    it('keeps the client’s keys in host-client inside Floti’s data directory', () => {
      expect(clientFolder(WIN_PLACES, 'win32')).toBe(`${WIN_PLACES.dataDir}\\host-client`)
      expect(clientFolder({ ...WIN_PLACES, dataDir: '/home/me/.local/share/floti/desktop' }, 'linux')).toBe(
        '/home/me/.local/share/floti/desktop/host-client'
      )
    })
  })

  describe('which folders the host uses', () => {
    it('moves every host folder inside Floti’s data directory for every run but the installed app', () => {
      for (const appMode of ['dev', 'portable', 'dev-live'] as const) {
        expect(
          hostEnvironment(
            { ...WIN_PLACES, appMode },
            { platform: 'win32', env: { PATH: 'x' }, tmpdir: () => 'C:\\Temp' }
          )
        ).toEqual({
          PATH: 'x',
          FLOTI_DATA_DIR: `${WIN_PLACES.dataDir}\\host\\data`,
          FLOTI_LOG_DIR: `${WIN_PLACES.dataDir}\\host\\logs`,
          FLOTI_CONFIG_DIR: WIN_PLACES.dataDir,
          ...(appMode === 'portable' ? {} : { FLOTI_CONFIG_READ_ONLY: '1' }),
          FLOTI_RUNTIME_DIR: `${WIN_PLACES.dataDir}\\host\\run`
        })
      }
    })

    it('puts main.log in the folder the host it starts logs to', () => {
      for (const appMode of ['dev', 'portable', 'dev-live'] as const) {
        const told = hostEnvironment({ ...WIN_PLACES, appMode }, { platform: 'win32', env: {}, tmpdir: () => 'C:\\Temp' })
        expect(hostLogsFolder({ ...WIN_PLACES, appMode }, { platform: 'win32', env: {}, home: 'C:\\Users\\me' })).toBe(
          told['FLOTI_LOG_DIR']
        )
      }
      // The installed app's host logs where its own rule says.
      expect(
        hostLogsFolder(
          { ...WIN_PLACES, appMode: 'installed' },
          { platform: 'win32', env: { LOCALAPPDATA: 'C:\\Users\\me\\AppData\\Local' }, home: 'C:\\Users\\me' }
        )
      ).toBe('C:\\Users\\me\\AppData\\Local\\Floti\\logs')
    })

    it('tells a development run’s host that its config folder is not its to write, and no other', () => {
      // dev:live's config folder is the installed host's own ~/.config/floti.
      const shared = { ...WIN_PLACES, templatesDir: 'C:\\Users\\me\\.config\\floti\\templates' }
      for (const appMode of ['dev', 'dev-live'] as const) {
        const env = hostEnvironment({ ...shared, appMode }, { platform: 'win32', env: {}, tmpdir: () => 'C:\\Temp' })
        expect(env['FLOTI_CONFIG_READ_ONLY'], appMode).toBe('1')
      }
      // The installed and the portable app's hosts write their own config
      // folders, even when this process was started with the variable set.
      const inherited = { PATH: 'x', FLOTI_CONFIG_READ_ONLY: '1' }
      const installed = hostEnvironment(
        { ...shared, appMode: 'installed' },
        { platform: 'win32', env: inherited, tmpdir: () => 'C:\\Temp' }
      )
      expect(installed).toEqual({ PATH: 'x' })
      const portable = hostEnvironment(
        { ...WIN_PLACES, appMode: 'portable' },
        { platform: 'win32', env: inherited, tmpdir: () => 'C:\\Temp' }
      )
      expect(portable).not.toHaveProperty('FLOTI_CONFIG_READ_ONLY')
    })

    it('leaves the installed app on the host’s own folders, its config folder included, as the host started at sign-in is', () => {
      const env = hostEnvironment(
        { ...WIN_PLACES, appMode: 'installed', templatesDir: 'C:\\Users\\me\\.config\\floti\\templates' },
        { platform: 'win32', env: { PATH: 'x' }, tmpdir: () => 'C:\\Temp' }
      )
      expect(env).toEqual({ PATH: 'x' })
    })

    it('points the host’s config folder at the folder holding Floti’s templates folder in every other run', () => {
      for (const appMode of ['portable', 'dev', 'dev-live'] as const) {
        const env = hostEnvironment(
          { ...WIN_PLACES, dataDir: '/home/me/.local/share/floti/desktop', appMode, templatesDir: '/home/me/.config/floti/templates' },
          { platform: 'linux', env: {}, tmpdir: () => '/tmp' }
        )
        expect(env['FLOTI_CONFIG_DIR']).toBe('/home/me/.config/floti')
      }
    })

    it('hands an unpackaged build’s host the node on PATH, and a packaged one none', () => {
      const env = { Path: 'C:\\Windows;relative\\bin;"C:\\Program Files\\nodejs";C:\\later' }
      const exists = (path: string): boolean =>
        path === 'C:\\Program Files\\nodejs\\node.exe' || path === 'C:\\later\\node.exe'
      const temp = (): string => 'C:\\Temp'
      for (const appMode of ['dev', 'dev-live'] as const) {
        expect(
          hostEnvironment({ ...WIN_PLACES, appMode }, { platform: 'win32', env, tmpdir: temp, exists })['FLOTI_NODE']
        ).toBe('C:\\Program Files\\nodejs\\node.exe')
      }
      for (const appMode of ['installed', 'portable'] as const) {
        expect(
          hostEnvironment({ ...WIN_PLACES, appMode, packaged: true }, { platform: 'win32', env, tmpdir: temp, exists })[
            'FLOTI_NODE'
          ]
        ).toBeUndefined()
      }
      expect(
        hostEnvironment(
          { ...WIN_PLACES, dataDir: '/home/me/floti-data' },
          { platform: 'linux', env: { PATH: '/usr/bin:/opt/node/bin' }, tmpdir: () => '/tmp', exists: (path) => path === '/opt/node/bin/node' }
        )['FLOTI_NODE']
      ).toBe('/opt/node/bin/node')
      // One the environment already names is kept, and no node anywhere passes none.
      expect(
        hostEnvironment(WIN_PLACES, {
          platform: 'win32',
          env: { ...env, FLOTI_NODE: 'D:\\node\\node.exe' },
          tmpdir: temp,
          exists
        })['FLOTI_NODE']
      ).toBe('D:\\node\\node.exe')
      expect(
        hostEnvironment(WIN_PLACES, { platform: 'win32', env, tmpdir: temp, exists: () => false })
      ).not.toHaveProperty('FLOTI_NODE')
    })

    it('keeps the socket under the macOS and Linux path limit when the data directory is too deep for it', () => {
      const shallow = {
        ...WIN_PLACES,
        dataDir: '/Users/me/Library/Application Support/Floti Dev/dev/floti-data'
      }
      expect(
        hostEnvironment(shallow, {
          platform: 'darwin',
          env: {},
          tmpdir: () => '/var/folders/x/T'
        })['FLOTI_RUNTIME_DIR']
      ).toBe(`${shallow.dataDir}/host/run`)

      const deep = {
        ...WIN_PLACES,
        dataDir: `/private/var/folders/ab/T/floti-test-AbC123/world with a space ${'x'.repeat(60)}/floti-data`
      }
      const mac = hostEnvironment(deep, {
        platform: 'darwin',
        env: {},
        tmpdir: () => '/var/folders/ab/cdefgh/T'
      })['FLOTI_RUNTIME_DIR']!
      expect(mac).toMatch(/^\/var\/folders\/ab\/cdefgh\/T\/floti-[0-9a-f]{6}$/)
      expect(Buffer.byteLength(`${mac}/${LONGEST_SOCKET_NAME}`)).toBeLessThanOrEqual(SOCKET_PATH_MAX)
      const linux = hostEnvironment(deep, {
        platform: 'linux',
        env: { XDG_RUNTIME_DIR: '/run/user/1000' },
        tmpdir: () => '/tmp'
      })['FLOTI_RUNTIME_DIR']
      expect(linux).toBe(mac.replace('/var/folders/ab/cdefgh/T', '/run/user/1000'))
      const other = hostEnvironment(
        { ...deep, dataDir: `${deep.dataDir}-2` },
        { platform: 'linux', env: {}, tmpdir: () => '/tmp' }
      )['FLOTI_RUNTIME_DIR']
      expect(other).toMatch(/^\/tmp\/floti-[0-9a-f]{6}$/)
      expect(other!.slice(-6)).not.toBe(mac.slice(-6))

      // A Mac's own temp folder, as long as macOS makes it, with a test run's
      // folder inside it, as every test's `tmpdir()` is: the keeper's socket,
      // the longest, still fits.
      const nested = `/var/folders/76/wrkg31yx61g_4sqkvq4bnt_40000gn/T/${RUN_ROOT_PREFIX}AbC123`
      const run = hostEnvironment(
        { ...WIN_PLACES, dataDir: `${nested}/floti world-XyZ789/app/floti-data` },
        { platform: 'darwin', env: {}, tmpdir: () => nested }
      )['FLOTI_RUNTIME_DIR']!
      expect(run.startsWith(`${nested}/`)).toBe(true)
      expect(Buffer.byteLength(`${run}/${LONGEST_SOCKET_NAME}`)).toBeLessThanOrEqual(SOCKET_PATH_MAX)
    })

    it('moves the socket folder out of a data directory where the host’s own socket would fit but its keeper’s would not', () => {
      // `<dataDir>/host/run/` leaves room for `floti.sock` and not for the
      // keeper's socket beside it, which every session needs.
      const dataDir = `/Users/me/${'d'.repeat(103 - '/Users/me/'.length - '/host/run/floti.sock'.length)}`
      expect(Buffer.byteLength(`${dataDir}/host/run/floti.sock`)).toBe(SOCKET_PATH_MAX)
      const runtime = hostEnvironment(
        { ...WIN_PLACES, dataDir },
        { platform: 'darwin', env: {}, tmpdir: () => '/var/folders/ab/cdefgh/T' }
      )['FLOTI_RUNTIME_DIR']!
      expect(runtime).toMatch(/^\/var\/folders\/ab\/cdefgh\/T\/floti-[0-9a-f]{6}$/)
      expect(Buffer.byteLength(`${runtime}/keeper-0123abcd.sock`)).toBeLessThanOrEqual(SOCKET_PATH_MAX)
    })

    it('leaves out what running from an AppImage put in the environment, since the host outlives the mount', () => {
      const mount = '/tmp/.mount_FlotiAb12'
      const appRun = {
        APPIMAGE: '/home/me/Apps/Floti-3.0.0-linux-x64.AppImage',
        APPDIR: mount,
        ARGV0: './Floti-3.0.0-linux-x64.AppImage',
        OWD: '/home/me',
        PATH: `${mount}:${mount}/usr/sbin:/home/me/.local/bin:/usr/bin`,
        LD_LIBRARY_PATH: `${mount}/usr/lib`,
        XDG_DATA_DIRS: `${mount}/usr/share/:/usr/local/share:/usr/share:/usr/share/gnome:/usr/local/share/:/usr/share/`,
        GSETTINGS_SCHEMA_DIR: `${mount}/usr/share/glib-2.0/schemas`,
        // A list AppRun does not touch is left as it is.
        MANPATH: `${mount}/usr/share/man`,
        HOME: '/home/me'
      }
      const env = hostEnvironment(
        { ...WIN_PLACES, appMode: 'installed', packaged: true, dataDir: '/home/me/.local/share/floti/desktop', templatesDir: '/home/me/.config/floti/templates' },
        { platform: 'linux', env: appRun, tmpdir: () => '/tmp' }
      )
      expect(env).toEqual({
        PATH: '/home/me/.local/bin:/usr/bin',
        XDG_DATA_DIRS: '/usr/local/share:/usr/share:/usr/share/gnome:/usr/local/share/:/usr/share/',
        MANPATH: `${mount}/usr/share/man`,
        HOME: '/home/me'
      })

      // A folder whose name only starts like the mount's is not inside it.
      expect(withoutAppImage({ ...appRun, PATH: `${mount}-other/bin:/usr/bin` })['PATH']).toBe(`${mount}-other/bin:/usr/bin`)
      // Without both of the runtime's variables, nothing says what the mount is.
      const { APPIMAGE: _appImage, ...noImage } = appRun
      expect(withoutAppImage(noImage)).toBe(noImage)
    })
  })

  it('connects through a host that is already running, and starts none', async () => {
    const world = new World()
    const local = await startLocalHost(WIN_PLACES, world.deps())
    expect(world.programs()).toEqual([`bridge ${WIN_PLACES.dataDir}\\host-client`])
    const [bridge] = world.spawned
    expect(bridge!.command).toBe('C:\\src\\my floti\\target\\debug\\floti.exe')
    expect(bridge!.options).toMatchObject({
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true
    })
    expect(bridge!.options.env['FLOTI_DATA_DIR']).toBe(`${WIN_PLACES.dataDir}\\host\\data`)
    expect(local.startedHost).toBe(false)
    expect(local.connection.welcome.hostVersion).toBe('0.4.1')

    await local.close()
    await bridge!.inputClosed()
    expect(bridge!.exitCode).toBe(0)
  })

  it('starts the host when none answers, waits until it is listening, connects, and lets go of it without stopping it', async () => {
    let announce: () => void = () => {}
    const waits: Program = (child) => {
      announce = () => listens(child)
    }
    const world = new World({ bridges: [exits(3), connects], hosts: [waits] })
    const starting = startLocalHost(WIN_PLACES, world.deps())

    await expect
      .poll(() => world.programs(), { timeout: PATIENCE })
      .toEqual([`bridge ${WIN_PLACES.dataDir}\\host-client`, HOST_PROGRAM])
    const host = world.spawned[1]!
    // Apart from the desktop, with no input to close: the host's exit is its own.
    // Its standard output carries only the listening line the desktop waits for, and
    // its standard error what it says before its own log file is open.
    expect(host.options).toEqual({
      env: world.spawned[0]!.options.env,
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: true,
      detached: true
    })
    expect(host.unrefed).toBe(false)
    announce()

    const local = await starting
    expect(world.programs()).toHaveLength(3)
    expect(local.startedHost).toBe(true)
    // Connected: the desktop reads nothing more from it and does not wait for it to exit.
    expect(host.unrefed).toBe(true)
    expect(host.stdout.destroyed).toBe(true)

    await local.close()
    expect(world.spawned[2]!.exitCode).toBe(0)
    expect(host.running).toBe(true)
    expect(host.killed).toBe(false)
  })

  it('keeps what the host it started writes to standard error in Floti’s log, until it lets go of the host', async () => {
    const complains: Program = (child) => {
      child.stderr.write('floti host: could not open its log file in C:\\data\\logs (Access is denied.)\r\n')
      child.stderr.write('floti host: a second line, in two ')
      child.stderr.write('pieces\n')
      listens(child)
    }
    const world = new World({
      bridges: [exits(3), connects],
      hosts: [complains]
    })
    const local = await startLocalHost(WIN_PLACES, world.deps())
    const host = world.spawned[1]!

    await expect
      .poll(() => world.log.filter((line) => line.startsWith('host: floti host said: ')), { timeout: PATIENCE })
      .toEqual([
        'host: floti host said: floti host: could not open its log file in C:\\data\\logs (Access is denied.)',
        'host: floti host said: floti host: a second line, in two pieces'
      ])
    // Let go of: nothing more is read from it.
    expect(host.stderr.destroyed).toBe(true)
    await local.close()
    expect(host.running).toBe(true)
  })

  it('only connects when asked to, and starts no host when none answers', async () => {
    const world = new World({ bridges: [exits(3)], hosts: [] })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps(), { startHost: false }))).toBe(
      `No local host answered on its socket${END}`
    )
    expect(world.programs()).toEqual([`bridge ${WIN_PLACES.dataDir}\\host-client`])
  })

  it('starts the host apart from Floti on macOS and Linux too', async () => {
    const world = new World({ bridges: [exits(3), connects] })
    const local = await startLocalHost(
      { ...WIN_PLACES, dataDir: '/home/me/.local/share/floti/desktop', repoRoot: '/src/my floti' },
      world.deps({ platform: 'linux', env: {}, tmpdir: () => '/tmp' })
    )
    expect(world.spawned[1]!.options.detached).toBe(true)
    await local.close()
    expect(world.spawned[1]!.running).toBe(true)
  })

  it('tells the host the command that opens this Floti again: its program, and the app an unpackaged one runs', () => {
    expect(desktopArgs(WIN_PLACES)).toEqual(['--desktop', WIN_PLACES.execPath, '--desktop-arg', WIN_PLACES.appPath])
    expect(desktopArgs({ ...WIN_PLACES, packaged: true, execPath: 'C:\\Program Files\\Floti\\Floti.exe' })).toEqual([
      '--desktop',
      'C:\\Program Files\\Floti\\Floti.exe'
    ])
  })

  it('names a packaged Linux build by its AppImage, not by the mount it runs from', () => {
    const WIN_EXE = 'C:\\Program Files\\Floti\\Floti.exe'
    const mounted = '/tmp/.mount_FlotiAb12/floti'
    const appImage = '/home/me/Apps/Floti-3.0.0-linux-x64.AppImage'
    expect(desktopProgram(mounted, true, { platform: 'linux', env: { APPIMAGE: appImage } })).toBe(appImage)
    expect(desktopProgram(mounted, true, { platform: 'linux', env: {} })).toBe(mounted)
    expect(desktopProgram('/src/floti/node_modules/electron/dist/electron', false, { platform: 'linux', env: { APPIMAGE: appImage } })).toBe(
      '/src/floti/node_modules/electron/dist/electron'
    )
    expect(desktopProgram(WIN_EXE, true, { platform: 'win32', env: { APPIMAGE: appImage } })).toBe(WIN_EXE)
  })

  it('waits for a host that is still exiting to let go of the folders, then starts one more and connects', async () => {
    // A host stopped or killed a moment ago: it no longer answers, and lets go of its folders once it has ended.
    let letGo: () => void = () => undefined
    const world = new World({
      bridges: [exits(3), connects],
      hosts: [
        foldersHeld,
        (child) => {
          letGo = () => child.exit(0)
        },
        listens
      ]
    })
    const starting = startLocalHost(WIN_PLACES, world.deps())

    await expect.poll(() => world.programs().at(-1), { timeout: PATIENCE }).toBe('wait-host-exit')
    // No host is started while it waits: each would only find the folders held.
    expect(world.programs().filter((program) => program === HOST_PROGRAM)).toHaveLength(1)
    letGo()

    const local = await starting
    expect(local.startedHost).toBe(true)
    expect(world.programs()).toEqual([
      `bridge ${WIN_PLACES.dataDir}\\host-client`,
      HOST_PROGRAM,
      'wait-host-exit',
      HOST_PROGRAM,
      `bridge ${WIN_PLACES.dataDir}\\host-client`
    ])
    expect(world.log.filter((line) => line.includes('waiting for it to exit'))).toHaveLength(1)
    // Only the started hosts' listening deadlines: nothing waits on a timer between tries.
    expect(world.timers).toHaveLength(2)
    await local.close()
  })

  it('says another host still had the folders when they were still held at the start deadline', async () => {
    const world = new World({ bridges: [exits(3)], hosts: [foldersHeld, stillHeld] })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `Another local host still had Floti's host folders: the host had not let go of its data folder within 30s${END}`
    )
    expect(world.programs()).toEqual([`bridge ${WIN_PLACES.dataDir}\\host-client`, HOST_PROGRAM, 'wait-host-exit'])
  })

  it('starts no third host when another took the folders while it waited', async () => {
    const world = new World({ bridges: [exits(3)], hosts: [foldersHeld, foldersFree, foldersHeld] })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(`Another local host is running on Floti's host folders${END}`)
    expect(world.programs().filter((program) => program === HOST_PROGRAM)).toHaveLength(2)
  })

  it('with a floti that cannot wait, tries again until the start deadline, and says so', async () => {
    const tries = Math.ceil(HOST_START_DEADLINE_MS / HOST_RETRY_MS) + 1
    const world = new World({
      bridges: [exits(3)],
      hosts: [foldersHeld, cannotWait, ...Array.from({ length: tries - 1 }, () => foldersHeld)]
    })
    const starting = refusal(startLocalHost(WIN_PLACES, world.deps()))

    // Each try sets its listening deadline, then the wait before the next try.
    for (let waited = 1; waited < tries; waited += 1) {
      await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(waited * 2)
      world.timers[waited * 2 - 1]!()
    }
    expect(await starting).toBe(
      `Another local host still had Floti's host folders after ${HOST_START_DEADLINE_MS / 1000} seconds${END}`
    )
    expect(world.programs()).toHaveLength(2 + tries)
    expect(world.programs()[2]).toBe('wait-host-exit')
  })

  it('S6: starts the host when Floti has pinned no host key and none has started, then pins the key of the one it started at its first connection', async () => {
    const world = new World({ bridges: [exits(4), connects] })
    const local = await startLocalHost(WIN_PLACES, world.deps())

    expect(world.programs()).toEqual([
      `bridge ${WIN_PLACES.dataDir}\\host-client`,
      HOST_PROGRAM,
      `bridge ${WIN_PLACES.dataDir}\\host-client`
    ])
    expect(local.startedHost).toBe(true)
    await local.close()
    expect(world.spawned[1]!.running).toBe(true)
  })

  it('S6: says hello to the local host naming this device with the computer’s name, and asks nothing else of it', async () => {
    const said: unknown[] = []
    const recordsHello: Program = (child) => {
      const decoder = new FrameDecoder()
      child.stdin.on('data', (chunk: Uint8Array) => {
        decoder.push(chunk)
        for (let next = decoder.next(); next !== null; next = decoder.next()) {
          if ('message' in next) said.push(next.message)
        }
      })
      connects(child)
    }
    const world = new World({ bridges: [recordsHello] })
    const local = await startLocalHost(WIN_PLACES, world.deps({ deviceName: 'my-desktop' }))
    await local.close()
    expect(said).toEqual([
      expect.objectContaining({
        type: 'hello',
        client: {
          name: 'Floti 2.4.0',
          kind: 'desktop',
          deviceName: 'my-desktop'
        }
      })
    ])
    expect(world.programs()).toEqual([`bridge ${WIN_PLACES.dataDir}\\host-client`])
  })

  it('says Floti has nothing pinned when the host it would start is already running, and does not wait for it', async () => {
    const world = new World({
      bridges: [exits(4)],
      // A second host on the same folders refuses to start.
      hosts: [foldersHeld]
    })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `Floti has no key pinned for the local host, and no local host has started on this computer yet${END}`
    )
    expect(world.programs()).toEqual([`bridge ${WIN_PLACES.dataDir}\\host-client`, HOST_PROGRAM])
  })

  it('says Floti has nothing pinned when the host it started still has no key to learn, and ends that host', async () => {
    const world = new World({ bridges: [exits(4), exits(4)] })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `Floti has no key pinned for the local host, and no local host has started on this computer yet${END}`
    )
    expect(world.spawned[1]!.killed).toBe(true)
  })

  it.each([
    [5, 'The local host did not prove the key Floti expected, so Floti did not connect to it'],
    [6, 'The local host closed the connection'],
    [1, 'The connection to the local host failed: floti bridge exited with status 1']
  ])(
    'refuses with one sentence of its own when the bridge exits with status %i, starting no host',
    async (code, sentence) => {
      const world = new World({ bridges: [exits(code)] })
      expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(`${sentence}${END}`)
      expect(world.programs()).toEqual([`bridge ${WIN_PLACES.dataDir}\\host-client`])
    }
  )

  it('says the local host program could not be found, and runs nothing', async () => {
    const world = new World({}, false)
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `Floti could not find the local host program at C:\\src\\my floti\\target\\debug\\floti.exe${END}`
    )
    expect(world.spawned).toEqual([])
  })

  it('says the program could not be run when starting it fails', async () => {
    const world = new World({
      bridges: [
        (child) => {
          queueMicrotask(() => {
            child.stdout.destroy()
            child.emit('error', Object.assign(new Error('spawn EACCES'), { code: 'EACCES' }))
          })
        }
      ]
    })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `Floti could not run the local host program at C:\\src\\my floti\\target\\debug\\floti.exe (EACCES)${END}`
    )
  })

  it('says the host it started did not answer, and stops it, when the bridge still finds no host', async () => {
    const world = new World({ bridges: [exits(3), exits(3)] })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `The local host Floti started did not answer on its socket${END}`
    )
    expect(world.spawned[1]!.killed).toBe(true)
    expect(world.spawned[1]!.running).toBe(false)
  })

  it('says the host stopped before it was ready when it exits without listening', async () => {
    const world = new World({
      bridges: [exits(3)],
      hosts: [(child) => queueMicrotask(() => child.exit(1))]
    })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `The local host stopped before it was ready, with status 1${END}`
    )
    expect(world.programs()).toHaveLength(2)
  })

  it('says the host’s own reason when the host it started did not start, even when the reason arrives after its exit', async () => {
    const world = new World({ bridges: [exits(3)], hosts: [saysWhyItDidNotStart(SOCKET_TOO_LONG)] })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `The local host did not start: ${SOCKET_TOO_LONG}${END}`
    )
  })

  it('says the host’s own reason, not that Floti has nothing pinned, when the host it started for it did not start', async () => {
    const world = new World({
      bridges: [exits(4)],
      hosts: [saysWhyItDidNotStart(FROM_SSH)]
    })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `The local host did not start: ${FROM_SSH.replace(/\.$/, '')}${END}`
    )
    expect(world.programs()).toEqual([`bridge ${WIN_PLACES.dataDir}\\host-client`, HOST_PROGRAM])
  })

  it('says only that the host stopped when it did not start without saying why, after a bridge with nothing pinned too', async () => {
    const world = new World({
      bridges: [exits(4)],
      hosts: [(child) => queueMicrotask(() => child.exit(1))]
    })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `The local host stopped before it was ready, with status 1${END}`
    )
  })

  it('ends a host that does not say it is listening by its deadline, and says so', async () => {
    const world = new World({ bridges: [exits(3)], hosts: [() => undefined] })
    const starting = refusal(startLocalHost(WIN_PLACES, world.deps()))
    await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(1)
    world.timers[0]!()
    expect(await starting).toBe(
      `The local host did not say it was listening within ${HOST_START_DEADLINE_MS / 1000} seconds${END}`
    )
    expect(world.spawned[1]!.killed).toBe(true)
  })

  it('passes on the host’s refusal of the hello as its sentence', async () => {
    const refuses: Program = (child) => {
      child.stdin.once('data', () => {
        child.stdout.write(
          encodeFrame({
            type: 'refused',
            host: { major: 2, minor: 0 },
            client: { major: 1, minor: 0 },
            update: 'client',
            message: 'This host speaks protocol 2.0 and Floti speaks 1.0: update Floti.'
          })
        )
      })
      child.stdin.once('end', () => child.exit(6)).resume()
    }
    const world = new World({ bridges: [refuses] })
    expect(await refusal(startLocalHost(WIN_PLACES, world.deps()))).toBe(
      `This host speaks protocol 2.0 and Floti speaks 1.0: update Floti${END}`
    )
  })

  it('S7: keeps the versions a refusal named, and the side it said to update', async () => {
    const refuses: Program = (child) => {
      child.stdin.once('data', () => {
        child.stdout.write(
          encodeFrame({
            type: 'refused',
            host: { major: 2, minor: 0 },
            client: { major: 2, minor: 1 },
            update: 'host',
            message: 'This client speaks Floti protocol 2.1 and the host speaks 2.0. Update the host.'
          })
        )
      })
      child.stdin.once('end', () => child.exit(6)).resume()
    }
    const world = new World({ bridges: [refuses] })
    const error = await startLocalHost(WIN_PLACES, world.deps()).then(
      () => null,
      (caught: unknown) => caught
    )
    expect(error).toBeInstanceOf(LocalHostRefusedError)
    expect((error as LocalHostRefusedError).refused).toEqual({
      host: { major: 2, minor: 0 },
      client: { major: 2, minor: 1 },
      update: 'host'
    })
    expect((error as Error).message).toContain('2.1 and the host speaks 2.0. Update the host')
    // Refused, it never starts a host of its own.
    expect(world.programs()).toEqual([`bridge ${clientFolder(WIN_PLACES, 'win32')}`])
  })

  describe('Restart host to update', () => {
    it('S14: asks in place of a hello, and a keeper on this floti\u2019s link version ends no session', async () => {
      const asked: string[] = []
      const world = new World({
        bridges: [answersRestart({ hostVersion: '2.4.0', sessions: 3, keeperLink: KEEPER_LINK_VERSION }, asked)]
      })
      const state = await localHostRestartFrame(WIN_PLACES, world.deps(), false)
      expect(asked).toEqual(['restartAsk'])
      expect(state).not.toBeNull()
      expect(restartOffer(state!)).toEqual({ hostVersion: '2.4.0', sessions: 3, ends: 0 })
    })

    it('S13: a keeper on another link version, or a host with none, ends every session', () => {
      const protocol = { major: 2, minor: 0 }
      expect(
        restartOffer({ hostVersion: '2.4.0', protocol, sessions: 2, keeperLink: KEEPER_LINK_VERSION + 1 })
      ).toEqual({ hostVersion: '2.4.0', sessions: 2, ends: 2 })
      expect(restartOffer({ hostVersion: '2.4.0', protocol, sessions: 2, keeperLink: null })).toEqual({
        hostVersion: '2.4.0',
        sessions: 2,
        ends: 2
      })
    })

    it('says no host answered, rather than failing, when nothing is on the socket', async () => {
      const world = new World({ bridges: [exits(3)] })
      expect(await localHostRestartFrame(WIN_PLACES, world.deps(), false)).toBeNull()
    })

    it('S12: restarts the host, then waits until no host answers and none holds its folders before the new one is started', async () => {
      const asked: string[] = []
      const world = new World({
        bridges: [
          answersRestart({ hostVersion: '2.4.0', sessions: 1, keeperLink: KEEPER_LINK_VERSION }, asked),
          // Still exiting: it answers one more ask, then is gone.
          answersRestart({ hostVersion: '2.4.0', sessions: 1, keeperLink: KEEPER_LINK_VERSION }, asked),
          exits(3)
        ],
        hosts: [foldersFree]
      })
      const restarting = restartLocalHost(WIN_PLACES, world.deps())
      await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(1)
      world.timers[0]!()
      await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(2)
      world.timers[1]!()
      expect((await restarting)?.hostVersion).toBe('2.4.0')
      expect(asked).toEqual(['restart', 'restartAsk'])
      // Bridges, then the wait for the folders: the new host is the link's to start.
      const folder = clientFolder(WIN_PLACES, 'win32')
      expect(world.programs()).toEqual([`bridge ${folder}`, `bridge ${folder}`, `bridge ${folder}`, 'wait-host-exit'])
      const waiter = world.spawned[3]!
      expect(waiter.command).toBe(flotiBinary(WIN_PLACES, world.deps()))
      expect(waiter.options.env).toEqual(hostEnvironment(WIN_PLACES, world.deps()))
      expect(waiter.options.windowsHide).toBe(true)
    })

    it('a floti from before floti wait-host-exit is not waited on, and the restart goes on as before', async () => {
      const world = new World({
        bridges: [answersRestart({ hostVersion: '2.4.0', sessions: 0, keeperLink: KEEPER_LINK_VERSION }), exits(3)],
        hosts: [cannotWait]
      })
      const restarting = restartLocalHost(WIN_PLACES, world.deps())
      await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(1)
      world.timers[0]!()
      expect((await restarting)?.hostVersion).toBe('2.4.0')
      expect(world.programs().at(-1)).toBe('wait-host-exit')
    })

    it('fails saying why when the old host never lets go of its folders', async () => {
      const world = new World({
        bridges: [answersRestart({ hostVersion: '2.4.0', sessions: 0, keeperLink: KEEPER_LINK_VERSION }), exits(3)],
        hosts: [stillHeld]
      })
      const restarting = refusal(restartLocalHost(WIN_PLACES, world.deps()))
      await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(1)
      world.timers[0]!()
      expect(await restarting).toContain(
        'This PC’s host was asked to restart and did not let go of its folders: the host had not let go of its data folder within 30s.'
      )
    })

    const OLD_HOST = {
      host: { major: 1, minor: 4 },
      client: { major: 2, minor: 0 },
      update: 'host' as const
    }

    it('S15: a host that refused naming protocol 1.x is from before the restart, and is offered as ending no session', () => {
      expect(fromBeforeRestart(OLD_HOST)).toBe(true)
      expect(fromBeforeRestart({ ...OLD_HOST, host: { major: 2, minor: 0 } })).toBe(false)
      expect(fromBeforeRestart(null)).toBe(false)
      expect(oldHostOffer(OLD_HOST)).toEqual({
        hostVersion: 'protocol 1.4',
        sessions: null,
        ends: 0
      })
    })

    it('S15: a protocol-1.x host is ended by floti end-old-host from the carried floti, with no restart frame or bridge to it', async () => {
      const world = new World({
        bridges: [],
        hosts: [(child) => queueMicrotask(() => child.exit(0))]
      })
      expect(await restartLocalHost(WIN_PLACES, world.deps(), OLD_HOST)).toBeNull()
      expect(world.programs()).toEqual([`end-old-host ${clientFolder(WIN_PLACES, 'win32')}`])
      expect(world.spawned[0]!.command).toBe(flotiBinary(WIN_PLACES, world.deps()))
    })

    it('S15: when floti end-old-host ends nothing, the restart fails saying its reason', async () => {
      const world = new World({
        bridges: [],
        hosts: [
          (child) => {
            child.stderr.write('floti end-old-host: This PC’s host speaks Floti protocol 2.0, so it was not ended.\n')
            queueMicrotask(() => child.exit(9))
          }
        ]
      })
      expect(await refusal(restartLocalHost(WIN_PLACES, world.deps(), OLD_HOST))).toBe(
        'This PC’s host was not restarted: This PC’s host speaks Floti protocol 2.0, so it was not ended.'
      )
    })
  })

  it('logs nothing either program prints', async () => {
    const world = new World({ bridges: [exits(3), connects] })
    const local = await startLocalHost(WIN_PLACES, world.deps())
    await local.close()
    expect(world.log.length).toBeGreaterThan(0)
    for (const line of world.log) {
      expect(line).not.toContain('7Q2K')
      expect(line).not.toContain('0123abcd')
      expect(line).not.toContain('floti bridge:')
    }
  })
})

describe('a local host older than this Floti, updated by itself', { timeout: PATIENCE }, () => {
  /** This Floti's protocol in these tests, one minor past the host's. */
  const OURS = { major: 2, minor: 1 }
  /** A host on protocol 2.0, which refuses this Floti's hello saying to update the host. */
  const refusesAsOlder: Program = (child) => {
    child.stdin.once('data', () => {
      child.stdout.write(
        encodeFrame({
          type: 'refused',
          host: { major: 2, minor: 0 },
          client: OURS,
          update: 'host',
          message: 'This client speaks Floti protocol 2.1 and the host speaks 2.0. Update the host.'
        })
      )
    })
    child.stdin.once('end', () => child.exit(6)).resume()
  }
  const steps = (): { said: string[]; step: (step: { step: string }) => void } => {
    const said: string[] = []
    return { said, step: (step) => said.push(JSON.stringify(step)) }
  }
  const folder = clientFolder(WIN_PLACES, 'win32')

  it('restarts the host onto the floti that speaks this Floti’s protocol, with no question, and connects to the new one', async () => {
    const asked: string[] = []
    // The old host stops answering before it lets go of its folders.
    let letGo: () => void = () => undefined
    const world = new World({
      bridges: [
        refusesAsOlder,
        answersRestart({ hostVersion: '2.4.0', sessions: 2, keeperLink: KEEPER_LINK_VERSION }, asked),
        // The old host has gone from the socket: nothing answers the ask, nor the next bridge, and the new host is started.
        exits(3),
        exits(3),
        connects
      ],
      hosts: [
        (child) => {
          letGo = () => child.exit(0)
        },
        listens
      ]
    })
    const heard = steps()
    const versionsAsked: string[] = []
    const connecting = connectUpdatingLocalHost(WIN_PLACES, world.deps({ protocol: OURS }), {
      startHost: true,
      failedTargets: new Set(),
      versionOf: async (binary) => {
        versionsAsked.push(binary)
        return 'floti 2.5.0 protocol 2.1 windows x64\n'
      },
      step: heard.step
    })
    await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(1)
    world.timers[0]!()
    // No host is started while the old one still holds the folders: each would only find them held.
    await expect.poll(() => world.programs().at(-1), { timeout: PATIENCE }).toBe('wait-host-exit')
    expect(world.programs()).not.toContain(HOST_PROGRAM)
    letGo()
    const local = await connecting
    expect(local.startedHost).toBe(true)
    await local.close()
    // The floti asked is the one the restart starts.
    expect(versionsAsked).toEqual([flotiBinary(WIN_PLACES, world.deps())])
    expect(asked).toEqual(['restart'])
    expect(world.programs()).toEqual([
      `bridge ${folder}`,
      `bridge ${folder}`,
      `bridge ${folder}`,
      'wait-host-exit',
      `bridge ${folder}`,
      HOST_PROGRAM,
      `bridge ${folder}`
    ])
    expect(heard.said).toEqual([
      JSON.stringify({ step: 'connecting' }),
      JSON.stringify({ step: 'updating', from: 'protocol 2.0', to: '2.5.0' }),
      JSON.stringify({ step: 'starting' })
    ])
  })

  it('starts the new host in the same connect when the host that refused has gone by itself before it could be restarted', async () => {
    const world = new World({
      bridges: [
        refusesAsOlder,
        // A host Floti started stops once nothing runs and no client is attached: nothing answers the restart.
        exits(3),
        exits(3),
        connects
      ],
      hosts: [foldersFree, listens]
    })
    const heard = steps()
    const local = await connectUpdatingLocalHost(WIN_PLACES, world.deps({ protocol: OURS }), {
      startHost: true,
      failedTargets: new Set(),
      versionOf: async () => 'floti 2.5.0 protocol 2.1 windows x64',
      step: heard.step
    })
    expect(local.startedHost).toBe(true)
    await local.close()
    expect(world.programs()).toEqual([
      `bridge ${folder}`,
      `bridge ${folder}`,
      'wait-host-exit',
      `bridge ${folder}`,
      HOST_PROGRAM,
      `bridge ${folder}`
    ])
    expect(heard.said).toEqual([
      JSON.stringify({ step: 'connecting' }),
      JSON.stringify({ step: 'updating', from: 'protocol 2.0', to: '2.5.0' }),
      JSON.stringify({ step: 'starting' })
    ])
  })

  it('starts the new host in the same connect when a protocol-1.x host that refused has gone before floti end-old-host reached it', async () => {
    const refusesAsProtocol1: Program = (child) => {
      child.stdin.once('data', () => {
        child.stdout.write(
          encodeFrame({
            type: 'refused',
            host: { major: 1, minor: 4 },
            client: OURS,
            update: 'host',
            message: 'This client speaks Floti protocol 2.1 and the host speaks 1.4. Update the host.'
          })
        )
      })
      child.stdin.once('end', () => child.exit(6)).resume()
    }
    const world = new World({
      bridges: [refusesAsProtocol1, exits(3), connects],
      hosts: [
        (child) => {
          child.stderr.write('floti end-old-host: no host answered at \\\\.\\pipe\\floti-1f2e: not found\n')
          queueMicrotask(() => child.exit(3))
        },
        foldersFree,
        listens
      ]
    })
    const local = await connectUpdatingLocalHost(WIN_PLACES, world.deps({ protocol: OURS }), {
      startHost: true,
      failedTargets: new Set(),
      versionOf: async () => 'floti 2.5.0 protocol 2.1 windows x64',
      step: () => undefined
    })
    expect(local.startedHost).toBe(true)
    await local.close()
    expect(world.programs()).toEqual([
      `bridge ${folder}`,
      `end-old-host ${folder}`,
      'wait-host-exit',
      `bridge ${folder}`,
      HOST_PROGRAM,
      `bridge ${folder}`
    ])
  })

  it('Restart host to update still says there was nothing to restart when no host answers', async () => {
    const world = new World({ bridges: [exits(3)] })
    const error = await restartLocalHost(WIN_PLACES, world.deps()).then(
      () => null,
      (caught: unknown) => caught
    )
    expect(error).toBeInstanceOf(NothingToRestart)
    expect((error as Error).message).toContain('No local host answered on its socket, so there was nothing to restart')
  })

  it('restarts nothing onto a floti that speaks the old protocol, and the refusal names that floti', async () => {
    const world = new World({ bridges: [refusesAsOlder] })
    const heard = steps()
    const error = await connectUpdatingLocalHost(WIN_PLACES, world.deps({ protocol: OURS }), {
      startHost: true,
      failedTargets: new Set(),
      versionOf: async () => 'floti 2.4.0 protocol 2.0 windows x64',
      step: heard.step
    }).then(
      () => null,
      (caught: unknown) => caught
    )
    expect(error).toBeInstanceOf(LocalHostRefusedError)
    expect((error as LocalHostRefusedError).refused.update).toBe('host')
    const binary = flotiBinary(WIN_PLACES, world.deps())
    expect((error as Error).message).toContain('2.1 and the host speaks 2.0. Update the host.')
    expect((error as Error).message).toContain(
      `Floti did not restart the host on this computer: the floti at ${binary} is 2.4.0 and speaks protocol 2.0, older than this Floti desktop (2.1)`
    )
    expect(world.programs()).toEqual([`bridge ${folder}`])
    expect(heard.said).toEqual([JSON.stringify({ step: 'connecting' })])
  })

  it('only reports the refusal of a host it waits for rather than replaces', async () => {
    const world = new World({ bridges: [refusesAsOlder] })
    let asked = false
    const error = await connectUpdatingLocalHost(WIN_PLACES, world.deps({ protocol: OURS }), {
      startHost: false,
      failedTargets: new Set(),
      versionOf: async () => {
        asked = true
        return 'floti 2.5.0 protocol 2.1 windows x64'
      },
      step: () => undefined
    }).then(
      () => null,
      (caught: unknown) => caught
    )
    expect(error).toBeInstanceOf(LocalHostRefusedError)
    expect(asked).toBe(false)
    expect(world.programs()).toEqual([`bridge ${folder}`])
  })

  it('restarts once: a host that still refuses after it is reported refused, saying the restart did not take', async () => {
    const world = new World({
      bridges: [
        refusesAsOlder,
        answersRestart({ hostVersion: '2.4.0', sessions: 0, keeperLink: KEEPER_LINK_VERSION }),
        exits(3),
        refusesAsOlder
      ],
      hosts: [foldersFree]
    })
    const connecting = connectUpdatingLocalHost(WIN_PLACES, world.deps({ protocol: OURS }), {
      startHost: true,
      failedTargets: new Set(),
      versionOf: async () => 'floti 2.5.0 protocol 2.1 windows x64',
      step: () => undefined
    }).then(
      () => null,
      (caught: unknown) => caught
    )
    await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(1)
    world.timers[0]!()
    const error = await connecting
    expect(error).toBeInstanceOf(LocalHostRefusedError)
    expect((error as Error).message).toMatch(
      /Floti restarted this PC’s host onto floti 2\.5\.0, and the host it started refused this Floti too\.$/
    )
    // One restart frame, never a second.
    expect(world.programs()).toHaveLength(5)
  })

  it('never restarts again onto a floti whose restart did not take in this run, and later connects get the refusal', async () => {
    const failedTargets = new Set<string>()
    const asked: string[] = []
    const world = new World({
      bridges: [
        refusesAsOlder,
        answersRestart({ hostVersion: '2.4.0', sessions: 1, keeperLink: KEEPER_LINK_VERSION }, asked),
        exits(3),
        refusesAsOlder,
        // A later connect: a page opening, a retry.
        refusesAsOlder,
        refusesAsOlder
      ],
      hosts: [foldersFree]
    })
    const connect = (versionLine: string) =>
      connectUpdatingLocalHost(WIN_PLACES, world.deps({ protocol: OURS }), {
        startHost: true,
        failedTargets,
        versionOf: async () => versionLine,
        step: () => undefined
      }).then(
        () => null,
        (caught: unknown) => caught
      )
    const first = connect('floti 2.5.0 protocol 2.1 windows x64')
    await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(1)
    world.timers[0]!()
    expect(await first).toBeInstanceOf(LocalHostRefusedError)
    expect(failedTargets.size).toBe(1)

    const later = await connect('floti 2.5.0 protocol 2.1 windows x64')
    expect(later).toBeInstanceOf(LocalHostRefusedError)
    expect((later as LocalHostRefusedError).refused.update).toBe('host')
    expect((later as Error).message).toMatch(
      /Update the host\. Floti restarted this PC’s host onto floti 2\.5\.0 once already, and the host it started refused this Floti too, so it was not restarted again\.$/
    )
    // The later connect only bridged: no restart frame, no host started, the keeper left where it is.
    expect(asked).toEqual(['restart'])
    expect(world.programs()).toHaveLength(6)
    expect(world.timers).toHaveLength(1)

    // A different floti in the same place (a new build) is a new target, and would be tried.
    expect(failedTargets.has(failedTargetKey(flotiBinary(WIN_PLACES, world.deps()), 'floti 2.5.0 protocol 2.1 windows x64'))).toBe(true)
    expect(failedTargets.has(failedTargetKey(flotiBinary(WIN_PLACES, world.deps()), 'floti 2.5.1 protocol 2.1 windows x64'))).toBe(false)
  })
})

describe('a local host that welcomes this Floti with an older floti', { timeout: PATIENCE }, () => {
  // The World's desktop runs floti 2.4.0; the floti a restart starts is that release, on this desktop's protocol.
  const ours = `${String(PROTOCOL_VERSION.major)}.${String(PROTOCOL_VERSION.minor)}`
  const ownFloti = `floti 2.4.0 protocol ${ours} windows x64\n`
  const folder = clientFolder(WIN_PLACES, 'win32')
  const keeps = { hostVersion: '2.3.0', sessions: 3, keeperLink: KEEPER_LINK_VERSION }
  /** A bridge to a host that takes the restart frame and never answers it; it exits once its input closes. */
  const silent: Program = (child) => {
    child.stdin.once('end', () => child.exit(0)).resume()
  }
  const steps = (): { said: string[]; step: (step: { step: string }) => void } => {
    const said: string[] = []
    return { said, step: (step) => said.push(JSON.stringify(step)) }
  }
  const connect = (
    world: World,
    failedTargets: Set<string>,
    { versionsAsked = [], step = steps().step, versionLine = ownFloti }: { versionsAsked?: string[]; step?: (step: { step: string }) => void; versionLine?: string } = {}
  ) =>
    connectUpdatingLocalHost(WIN_PLACES, world.deps(), {
      startHost: true,
      failedTargets,
      versionOf: async (binary) => {
        versionsAsked.push(binary)
        return versionLine
      },
      step
    })
  const targetKey = (world: World): string => failedTargetKey(flotiBinary(WIN_PLACES, world.deps()), ownFloti)

  it('restarts it onto this Floti’s own floti, with no question, when its keeper is one that floti takes back, and connects to the new host', async () => {
    const asked: string[] = []
    const versionsAsked: string[] = []
    const world = new World({
      bridges: [
        connectsAs('2.3.0'),
        answersRestart(keeps, asked),
        answersRestart(keeps, asked),
        // The old host has gone from the socket, and the new one answers.
        exits(3),
        connectsAs('2.4.0')
      ],
      hosts: [foldersFree]
    })
    const heard = steps()
    const failedTargets = new Set<string>()
    const connecting = connect(world, failedTargets, { versionsAsked, step: heard.step })
    // The ask's deadline, then the restart's first wait.
    await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(2)
    world.timers[1]!()
    const local = await connecting
    expect(local.connection.welcome.hostVersion).toBe('2.4.0')
    await local.close()
    expect(versionsAsked).toEqual([flotiBinary(WIN_PLACES, world.deps())])
    expect(asked).toEqual(['restartAsk', 'restart'])
    expect(world.programs()).toEqual([
      `bridge ${folder}`,
      `bridge ${folder}`,
      `bridge ${folder}`,
      `bridge ${folder}`,
      'wait-host-exit',
      `bridge ${folder}`
    ])
    // The connection to the old host was closed before it was restarted.
    expect(world.spawned[0]!.exitCode).toBe(0)
    expect(heard.said).toEqual([
      JSON.stringify({ step: 'connecting' }),
      JSON.stringify({ step: 'updating', from: '2.3.0', to: '2.4.0' })
    ])
    expect(failedTargets.size).toBe(0)
  })

  it('keeps it running, and says why in the log, when its keeper speaks another link or it runs none', async () => {
    for (const keeperLink of [KEEPER_LINK_VERSION + 1, null]) {
      const asked: string[] = []
      // No session runs: its plain terminals would end all the same.
      const world = new World({ bridges: [connectsAs('2.3.0'), answersRestart({ hostVersion: '2.3.0', sessions: 0, keeperLink }, asked)] })
      const heard = steps()
      const local = await connect(world, new Set(), { step: heard.step })
      expect(local.connection.welcome.hostVersion).toBe('2.3.0')
      await local.close()
      expect(asked).toEqual(['restartAsk'])
      expect(world.programs()).toEqual([`bridge ${folder}`, `bridge ${folder}`])
      expect(heard.said).toEqual([JSON.stringify({ step: 'connecting' })])
      expect(world.log.join('\n')).toContain('so its sessions and terminals would end. You can restart the host from Settings › Hosts.')
    }
  })

  it('keeps it running, asking the host nothing, when the floti a restart starts is not this Floti’s own release', async () => {
    const world = new World({ bridges: [connectsAs('2.3.0')] })
    const local = await connect(world, new Set(), { versionLine: `floti 2.5.0 protocol ${ours} windows x64` })
    await local.close()
    expect(world.programs()).toEqual([`bridge ${folder}`])
    expect(world.log.join('\n')).toContain('that floti is not this Floti’s own 2.4.0')
  })

  it('never restarts a host on the same or a newer floti, nor asks the floti a restart starts', async () => {
    for (const hostVersion of ['2.4.0', '2.6.0']) {
      const world = new World({ bridges: [connectsAs(hostVersion)] })
      const versionsAsked: string[] = []
      const local = await connect(world, new Set(), { versionsAsked })
      expect(local.connection.welcome.hostVersion).toBe(hostVersion)
      await local.close()
      expect(versionsAsked).toEqual([])
      expect(world.programs()).toEqual([`bridge ${folder}`])
    }
  })

  it('never restarts a host it waits for rather than replaces', async () => {
    const world = new World({ bridges: [connectsAs('2.3.0')] })
    const versionsAsked: string[] = []
    const local = await connectUpdatingLocalHost(WIN_PLACES, world.deps(), {
      startHost: false,
      failedTargets: new Set(),
      versionOf: async (binary) => {
        versionsAsked.push(binary)
        return ownFloti
      },
      step: () => undefined
    })
    await local.close()
    expect(versionsAsked).toEqual([])
    expect(world.programs()).toEqual([`bridge ${folder}`])
  })

  it('keeps it running when asking what a restart would end fails or finds no host', async () => {
    for (const [bridge, said] of [
      [exits(1), 'asking what a restart would end failed'],
      [exits(3), 'it did not answer what a restart would end']
    ] as const) {
      const world = new World({ bridges: [connectsAs('2.3.0'), bridge] })
      const local = await connect(world, new Set())
      expect(local.connection.welcome.hostVersion).toBe('2.3.0')
      await local.close()
      expect(world.programs()).toEqual([`bridge ${folder}`, `bridge ${folder}`])
      expect(world.log.some((line) => line.startsWith('host: the local host runs floti 2.3.0 and was kept: ' + said))).toBe(true)
    }
  })

  it('keeps it running when it does not answer the ask before the deadline', async () => {
    const world = new World({ bridges: [connectsAs('2.3.0'), silent] })
    const connecting = connect(world, new Set())
    await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(1)
    world.timers[0]!()
    const local = await connecting
    expect(local.connection.welcome.hostVersion).toBe('2.3.0')
    await local.close()
    // The ask's bridge was let go of.
    expect(world.spawned[1]!.exitCode).toBe(0)
    expect(world.programs()).toEqual([`bridge ${folder}`, `bridge ${folder}`])
    expect(world.log).toContain('host: the local host runs floti 2.3.0 and was kept: it did not say within 10s what a restart would end')
  })

  it('connects to the old host when the restart fails, logs it, and does not restart it again in this run', async () => {
    const asked: string[] = []
    const failedTargets = new Set<string>()
    const world = new World({
      bridges: [
        connectsAs('2.3.0'),
        answersRestart(keeps, asked),
        // The restart frame's bridge fails before the host answers.
        exits(1),
        connectsAs('2.3.0'),
        // A later connect in the same run.
        connectsAs('2.3.0')
      ]
    })
    const first = await connect(world, failedTargets)
    expect(first.connection.welcome.hostVersion).toBe('2.3.0')
    await first.close()
    expect(asked).toEqual(['restartAsk'])
    expect(failedTargets.has(targetKey(world))).toBe(true)
    expect(world.log.some((line) => line.startsWith('host: restarting the local host onto floti 2.4.0 failed'))).toBe(true)
    expect(world.programs()).toHaveLength(4)

    const later = await connect(world, failedTargets)
    await later.close()
    // Only the bridge: no restart asked, no restart sent.
    expect(asked).toEqual(['restartAsk'])
    expect(world.programs()).toHaveLength(5)
  })

  it('does not restart it again in this run when the host it started still runs an older floti', async () => {
    const asked: string[] = []
    const failedTargets = new Set<string>()
    const world = new World({
      bridges: [
        connectsAs('2.3.0'),
        answersRestart(keeps, asked),
        answersRestart(keeps, asked),
        exits(3),
        // The host after the restart still runs the old floti.
        connectsAs('2.3.0'),
        // A later connect in the same run.
        connectsAs('2.3.0')
      ],
      hosts: [foldersFree]
    })
    const connecting = connect(world, failedTargets)
    await expect.poll(() => world.timers.length, { timeout: PATIENCE }).toBe(2)
    world.timers[1]!()
    const first = await connecting
    expect(first.connection.welcome.hostVersion).toBe('2.3.0')
    await first.close()
    expect(failedTargets.has(targetKey(world))).toBe(true)
    expect(world.log).toContain('host: the local host still runs floti 2.3.0 after the restart onto floti 2.4.0; it is not restarted again in this run')

    const later = await connect(world, failedTargets)
    await later.close()
    expect(asked).toEqual(['restartAsk', 'restart'])
    expect(world.programs()).toHaveLength(7)
  })
})
