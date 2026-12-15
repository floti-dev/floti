import { createHash } from 'node:crypto'
import { posix, win32 } from 'node:path'
import type { Readable, Writable } from 'node:stream'
import { RECONNECT_FIRST_MS } from '../../shared/host/reconnect'
import { unreachable } from '../../shared/host/sentences'
import { HostRefusedError, connectHost, restartFrame, streamTransport, type HostConnection } from './client'
import { hostFlotiOlder, hostUpdatePlan, welcomedHostUpdatePlan, type HostUpdatePlan, type WelcomedHostFacts } from '@floti/core/types'
import {
  KEEPER_LINK_VERSION,
  PROTOCOL_VERSION,
  type ProtocolVersion,
  type RestartState,
  type UpdateSide
} from './protocol'
import type { AppMode, LocalHostRestartOffer, LocalHostStep } from '../../shared/ipc'
import { flotiLogsDirFor, type FolderEnv } from '../dataFolder'

/**
 * Finds the local host and connects the desktop to it, through the `floti`
 * program:
 *
 * - `floti bridge <client folder>` runs the client's half of the Noise
 *   handshake from the keys in the desktop's client folder, then carries protocol
 *   frames on its standard input and output. With no host key pinned yet it
 *   holds the host to the key in the host's own data folder, which only this
 *   OS user can read, and pins it once the host has proven it: reaching the
 *   host's socket as this user is the access, and nothing is asked. Its exit
 *   status says why it ended (`BRIDGE_EXIT`).
 * - `floti host --desktop <desktop> [--desktop-arg <app>]` is the host, started
 *   by the desktop when no host answered, and told which desktop started it (the
 *   command that opens that desktop again). It outlives the desktop: the desktop reads only
 *   its listening line, then lets go of it, and the host decides its own
 *   exit - once it runs nothing and no client is attached, or when it is
 *   stopped. The desktop crashing or being killed ends nothing, and the desktop's next start
 *   connects to the same host through its bridge before it would start one.
 *   A host still ending its sessions holds its folders until it has, so a
 *   start that finds them held waits it out, up to the start deadline.
 *
 * The desktop never opens a key: the bridge reads them, and
 * says what went wrong as an exit status. Nothing the bridge prints is
 * logged, nor anything on the host's standard output, and the one line shown
 * is a host's reason for not starting, which it writes to be shown and which
 * names no code or key. What a host the desktop started writes to standard error
 * before it has pointed it at its own log file goes into the desktop's log, until
 * the desktop lets go of the host: a host that dies that early leaves its reason
 * somewhere. The host writes nothing there that its log file may not hold.
 *
 * Everything that differs by OS for this (the program's name, how paths
 * join, and where the socket can live) is in this module and nowhere else.
 */

/** `floti bridge`'s exit statuses (`crates/host/src/bridge.rs`). */
export const BRIDGE_EXIT = {
  closed: 0,
  failed: 1,
  usage: 2,
  unreachable: 3,
  notPinned: 4,
  hostNotProven: 5,
  hostClosed: 6,
  transportNotStarted: 7,
  transportEnded: 8
} as const

/** The line `floti host` prints once it listens, the first on its standard output. */
const LISTENING = /^Floti host is listening at (.+)\.$/

/** The line `floti host` prints on its standard output when it stops before it listens: why, in one sentence. */
const DID_NOT_START = /^Floti host did not start: (.+)$/

/** How long a host the desktop started has to say it is listening, and how long a start waits out a host still exiting. */
export const HOST_START_DEADLINE_MS = 30_000

/**
 * `floti host`'s exit status when another host still has its folders
 * (`ALREADY_RUNNING_EXIT` in `crates/host/src/lib.rs`).
 */
export const HOST_ALREADY_RUNNING_EXIT = 3

/**
 * How long a start waits before trying again while another host still has
 * the folders, and the first wait before a lost connection is tried again.
 */
export const HOST_RETRY_MS = RECONNECT_FIRST_MS

/**
 * How long a connect waits for a host that welcomed it to answer `restartAsk`
 * before it keeps that host as it is: the window waits on the connect.
 */
export const RESTART_ASK_DEADLINE_MS = 10_000

/**
 * The longest socket path macOS takes, in bytes (`sun_path` is 104 with its
 * terminating NUL); Linux takes 107, so this holds on both.
 */
export const SOCKET_PATH_MAX = 103

/**
 * The longest name of a socket the host puts in its runtime folder: its
 * keeper's, `keeper-<8 hex>.sock` (`keeper_endpoint` in the host's
 * `keeper/mod.rs`). Its own `floti.sock` and `floti.relay` are shorter.
 */
export const LONGEST_SOCKET_NAME = 'keeper-00000000.sock'

/** Where this desktop keeps its data and finds its programs. */
export interface HostPlaces {
  appMode: AppMode
  /** The desktop's data directory (`paths.ts`). */
  dataDir: string
  /** `app.isPackaged`. */
  packaged: boolean
  /** `process.resourcesPath`: where a packaged build carries `floti`. */
  resourcesPath: string
  /**
   * Whether this run uses floti installed on its own (`standaloneFloti`):
   * set for the installed app once `ensureLocalFloti` has found it there,
   * or put it there, no older than the floti the app carries.
   */
  useStandalone?: boolean
  /** The checkout an unpackaged build runs from, whose `target/debug` holds `floti`. */
  repoRoot: string
  /**
   * The desktop's templates folder (`paths.ts`). The host keeps its templates in
   * `templates` inside its config folder, so the folder holding this one is
   * the host's config folder in every run but the installed app's, whose
   * host keeps its own (`hostEnvironment`): one templates folder, whichever
   * of the two serves it.
   */
  templatesDir: string
  /** `process.execPath`: the program that is this desktop. */
  execPath: string
  /** `app.getAppPath()`: what an unpackaged desktop's program is given to run this app. */
  appPath: string
}

/** A child process, as much of one as this needs; `child_process.spawn` returns one. */
export interface HostChild {
  /** Its process id; absent when it never started. */
  readonly pid?: number | undefined
  readonly stdin: Writable | null
  readonly stdout: Readable | null
  readonly stderr: Readable | null
  once(event: 'exit', listener: (code: number | null, signal: NodeJS.Signals | null) => void): this
  once(event: 'error', listener: (error: Error) => void): this
  /** Ends the program: only ever a host the desktop started that never served it. */
  kill(): boolean
  /** Lets the desktop exit without waiting for the program. */
  unref(): void
}

export interface SpawnOptions {
  env: NodeJS.ProcessEnv
  /**
   * A bridge's three pipes; a host's standard output, for its listening line,
   * and its standard error, for what it says before its log file is open.
   */
  stdio: ['pipe', 'pipe', 'pipe'] | ['ignore', 'pipe', 'pipe']
  windowsHide: true
  /**
   * A host apart from the desktop, so it outlives the desktop however the desktop ends. On macOS
   * and Linux it leads a session of its own, so nothing sent to the desktop's
   * process group (a terminal's Ctrl+C or hang-up) reaches it. On Windows it
   * is left out of the job Node puts every other child in, which ends them
   * all when the desktop's process ends; it then has no console, so the host starts
   * every console program it runs outside a terminal with no window
   * (`windowless` in the host's platform launcher).
   */
  detached?: boolean
}

export interface LauncherDeps {
  platform: NodeJS.Platform
  env: NodeJS.ProcessEnv
  /** `os.tmpdir()`: where a socket goes when the data directory is too deep for one. */
  tmpdir: () => string
  exists: (path: string) => boolean
  spawn: (command: string, args: string[], options: SpawnOptions) => HostChild
  appVersion: string
  /** The computer's name, which the desktop's `hello` gives as this device's name. */
  deviceName?: string
  log: (line: string) => void
  setTimeout: (run: () => void, ms: number) => unknown
  clearTimeout: (timer: unknown) => void
  /** The protocol the `hello` names, only ever set by a test; `PROTOCOL_VERSION` otherwise. */
  protocol?: ProtocolVersion
  /** Whether main's connection says it has a browser; it does when absent (`mainCapabilities`). */
  browser?: boolean
}

/** A connection to the local host. */
export interface LocalHost {
  readonly connection: HostConnection
  /** Whether the desktop started the host, rather than finding one running. */
  readonly startedHost: boolean
  /**
   * Closes the connection and lets go of the bridge; resolves once the bridge
   * has exited. The host is never stopped here: it decides its own exit.
   */
  close(): Promise<void>
  /**
   * Ends the bridge and every process it started on this computer at once,
   * for a connection that stopped answering, whose transport could otherwise
   * wait out a dead socket for minutes. Only a remote host's bridge has it:
   * those processes are this device's own, and the host is on the other end.
   */
  kill?(): void
}

/** Why the desktop could not reach the local host, as one sentence that says the setting can be turned off. */
export class LocalHostError extends Error {
  override name = 'LocalHostError'
}

/** What a refused `hello` named: both protocol versions, and the side to update. */
export interface RefusedVersions {
  host: ProtocolVersion
  client: ProtocolVersion
  update: UpdateSide
}

/**
 * The local host refused this desktop's `hello`: its sentence, and the versions
 * it named, so the window can say which side to update and offer what fits.
 */
export class LocalHostRefusedError extends LocalHostError {
  override name = 'LocalHostRefusedError'
  constructor(
    message: string,
    readonly refused: RefusedVersions
  ) {
    super(message)
  }
}

/**
 * A restart that found no local host answering: the host it was for has
 * already gone. Restart host to update says so; the update the link runs by
 * itself starts the new host instead (`connectUpdatingLocalHost`).
 */
export class NothingToRestart extends LocalHostError {
  override name = 'NothingToRestart'
  constructor() {
    super(unreachable('No local host answered on its socket, so there was nothing to restart'))
  }
}

export function pathsFor(platform: NodeJS.Platform): typeof posix {
  return platform === 'win32' ? win32 : posix
}

/**
 * What `floti host` is told about the desktop starting it: the command that
 * opens this desktop again, which is its program and, unpackaged, the app it
 * runs.
 */
export function desktopArgs(places: HostPlaces): string[] {
  return ['--desktop', places.execPath, ...(places.packaged ? [] : ['--desktop-arg', places.appPath])]
}

/**
 * The program that is this desktop, for the host to open it again. A packaged
 * Linux build runs from an AppImage, whose `process.execPath` is inside a
 * mount that goes away when the app quits; the AppImage's runtime names the
 * file itself in `APPIMAGE`.
 */
export function desktopProgram(
  execPath: string,
  packaged: boolean,
  deps: Pick<LauncherDeps, 'platform' | 'env'>
): string {
  const appImage = deps.env['APPIMAGE']
  return packaged && deps.platform === 'linux' && appImage ? appImage : execPath
}

/**
 * The `floti` every program the desktop runs on this computer is: the host it
 * starts, its bridges, doctor and the restart. The installed app's is floti
 * installed on its own, once `ensureLocalFloti` has found or put it there
 * (`useStandalone`); every other run's, and the installed app's until then,
 * is the one this build carries.
 */
export function flotiBinary(places: HostPlaces, deps: Pick<LauncherDeps, 'platform' | 'env'>): string {
  const standalone = places.useStandalone === true ? standaloneFloti(deps) : null
  return standalone ?? carriedFloti(places, deps)
}

/**
 * The `floti` this build carries: beside a packaged build's resources, or in
 * the checkout's debug build. In the installed app it is only what is put in
 * place of floti installed on its own (`floti install-self`), and the file
 * Settings > Hosts sends a host of this computer's OS and CPU.
 */
export function carriedFloti(places: HostPlaces, deps: Pick<LauncherDeps, 'platform' | 'env'>): string {
  const paths = pathsFor(deps.platform)
  const name = deps.platform === 'win32' ? 'floti.exe' : 'floti'
  if (places.packaged) return paths.join(places.resourcesPath, name)
  const target = deps.env['CARGO_TARGET_DIR'] || paths.join(places.repoRoot, 'target')
  return paths.join(target, 'debug', name)
}

/**
 * Where floti installed on its own is for this user, as the install scripts
 * and `floti install-self` put it (`platform/standalone` in the host):
 * `%LOCALAPPDATA%\Programs\Floti\bin\floti.exe`, or `~/.local/bin/floti`. Null
 * when the environment names no folder for it: no `LOCALAPPDATA`, or no
 * `HOME`, as the host's own answer is.
 */
export function standaloneFloti(deps: Pick<LauncherDeps, 'platform' | 'env'>): string | null {
  const paths = pathsFor(deps.platform)
  if (deps.platform === 'win32') {
    const local = deps.env['LOCALAPPDATA']
    return local ? paths.join(local, 'Programs', 'Floti', 'bin', 'floti.exe') : null
  }
  const home = deps.env['HOME']
  return home ? paths.join(home, '.local', 'bin', 'floti') : null
}

/** The folder the desktop's device key and pinned host key live in. */
export function clientFolder(places: HostPlaces, platform: NodeJS.Platform): string {
  return pathsFor(platform).join(places.dataDir, 'host-client')
}

/** What tells a host its config folder is another host's to write (`CONFIG_READ_ONLY_VAR` in the host). */
const CONFIG_READ_ONLY = 'FLOTI_CONFIG_READ_ONLY'

/**
 * The environment both programs run with. The installed app uses the host's
 * own folders, so it passes its environment as it is, its config folder
 * included: the host's own rule (`~/.config/floti`) picks the same folder for
 * the host the desktop starts as for one started on its own. Every other run
 * moves the host's folders inside the desktop's data directory, so a dev or
 * check run never meets the user's real host, except the config folder: the
 * folder holding the desktop's templates folder.
 *
 * A development run (`pnpm dev`, `dev:live`, every check) sets
 * `FLOTI_CONFIG_READ_ONLY`, because its config folder can be the installed
 * host's own (`dev:live` shares `~/.config/floti`), and a host built from a
 * checkout must never move, seed or write what the installed one reads: it
 * reads `agents`, else `roles` where it is, else the shipped agents from
 * memory, and seeds no templates. The installed and the portable app are
 * never handed it, whatever this process inherited: the portable app's
 * config folder is its own, and the installed app's host writes the
 * folder its own rule picks, as the host started at sign-in does, and is
 * the one host that does.
 *
 * A build that is not packaged carries no Node beside `floti`, so it hands the
 * host the `node` on PATH (`FLOTI_NODE`, an absolute path) for plugin
 * services: `pnpm dev` and the checks run them on it. A packaged build passes
 * none, and the host uses the Node shipped beside it. A `FLOTI_NODE` already
 * in the environment is kept.
 */
/** The folder a run other than the installed app gives the host it starts: its own, in the desktop's data directory. */
function ownHostFolder(places: Pick<HostPlaces, 'dataDir'>, platform: NodeJS.Platform): string {
  return pathsFor(platform).join(places.dataDir, 'host')
}

/**
 * Where the host this desktop starts keeps its logs (`hostEnvironment`), so
 * main writes its own `main.log` beside the host's `host.log`: the host's own
 * rule for the installed app, the folder this run gives it otherwise.
 */
export function hostLogsFolder(
  places: Pick<HostPlaces, 'appMode' | 'dataDir'>,
  deps: { platform: NodeJS.Platform; env: FolderEnv; home: string }
): string {
  return places.appMode === 'installed'
    ? flotiLogsDirFor(deps.platform, deps.env, deps.home)
    : pathsFor(deps.platform).join(ownHostFolder(places, deps.platform), 'logs')
}

export function hostEnvironment(
  places: HostPlaces,
  deps: Pick<LauncherDeps, 'platform' | 'env' | 'tmpdir'> & Partial<Pick<LauncherDeps, 'exists'>>
): NodeJS.ProcessEnv {
  const paths = pathsFor(deps.platform)
  const config = paths.dirname(places.templatesDir)
  const node = places.packaged || deps.env['FLOTI_NODE'] !== undefined ? null : nodeOnPath(deps)
  const inherited = withoutAppImage(deps.env)
  const { [CONFIG_READ_ONLY]: _inherited, ...env } =
    node === null ? inherited : { ...inherited, FLOTI_NODE: node }
  // The host's own rule decides, as it does for the host started at sign-in.
  if (places.appMode === 'installed') return env
  const root = ownHostFolder(places, deps.platform)
  return {
    ...env,
    FLOTI_DATA_DIR: paths.join(root, 'data'),
    FLOTI_LOG_DIR: paths.join(root, 'logs'),
    FLOTI_CONFIG_DIR: config,
    ...(places.appMode === 'portable' ? {} : { [CONFIG_READ_ONLY]: '1' }),
    FLOTI_RUNTIME_DIR: runtimeFolder(places.dataDir, deps)
  }
}

/** What an AppImage's runtime and its AppRun set to say where the image is mounted. */
const APPIMAGE_VARIABLES = ['APPDIR', 'APPIMAGE', 'ARGV0', 'OWD']

/** The search lists AppRun puts the mounted image at the front of. */
const APPIMAGE_LISTS = ['PATH', 'LD_LIBRARY_PATH', 'XDG_DATA_DIRS', 'GSETTINGS_SCHEMA_DIR']

/**
 * `env` without what running from an AppImage put in it. The image is mounted
 * at a temporary folder (`APPDIR`) for as long as the desktop runs, and AppRun puts
 * that folder at the front of PATH, LD_LIBRARY_PATH, XDG_DATA_DIRS and
 * GSETTINGS_SCHEMA_DIR. The host and its sessions outlive the desktop, so they would
 * keep searching a folder that is gone once the desktop quits - and that anybody
 * who saw its name could make again and fill. So the image's own entries are
 * taken out of those lists, a list left empty is dropped, and so are the
 * runtime's variables. Without `APPIMAGE` and `APPDIR` the environment is
 * returned as it is.
 */
export function withoutAppImage(env: NodeJS.ProcessEnv): NodeJS.ProcessEnv {
  const mount = env['APPDIR']
  if (env['APPIMAGE'] === undefined || mount === undefined || mount === '') return env
  const root = mount.replace(/\/+$/, '')
  const inImage = (entry: string): boolean => entry === root || entry.startsWith(`${root}/`)
  const cleaned: NodeJS.ProcessEnv = {}
  for (const [name, value] of Object.entries(env)) {
    if (APPIMAGE_VARIABLES.includes(name) || value === undefined) continue
    if (!APPIMAGE_LISTS.includes(name)) {
      cleaned[name] = value
      continue
    }
    const kept = value.split(':').filter((entry) => entry !== '' && !inImage(entry))
    if (kept.length > 0) cleaned[name] = kept.join(':')
  }
  return cleaned
}

/** The absolute path of the first `node` on PATH, or null when there is none (or nothing to look with). */
export function nodeOnPath(deps: Pick<LauncherDeps, 'platform' | 'env'> & Partial<Pick<LauncherDeps, 'exists'>>): string | null {
  const { exists } = deps
  if (exists === undefined) return null
  const paths = pathsFor(deps.platform)
  // Windows spells the variable however it likes; the first spelling found wins.
  const key = Object.keys(deps.env).find((name) => name.toUpperCase() === 'PATH')
  const list = key === undefined ? '' : (deps.env[key] ?? '')
  const name = deps.platform === 'win32' ? 'node.exe' : 'node'
  for (const folder of list.split(deps.platform === 'win32' ? ';' : ':')) {
    const dir = folder.trim().replace(/^"(.*)"$/, '$1')
    if (dir === '' || !paths.isAbsolute(dir)) continue
    const candidate = paths.join(dir, name)
    if (exists(candidate)) return candidate
  }
  return null
}

/**
 * The folder the host's sockets go in. Inside the desktop's data directory when the
 * longest of them fits macOS's and Linux's limit there; otherwise a folder of
 * its own, named from the data directory, in the user's runtime folder or temp
 * folder, which on both is the user's own. Windows names a pipe from the
 * folder instead, so any folder does.
 *
 * The name is short because macOS's temp folder already takes nearly half the
 * limit (`/var/folders/<2>/<30>/T`), and a test run's own folder sits inside
 * it, leaving twelve bytes for the name beside the keeper's socket: six hex
 * characters of the hash still tell one data directory from another.
 */
function runtimeFolder(dataDir: string, deps: Pick<LauncherDeps, 'platform' | 'env' | 'tmpdir'>): string {
  const paths = pathsFor(deps.platform)
  const inside = paths.join(dataDir, 'host', 'run')
  if (deps.platform === 'win32') return inside
  if (Buffer.byteLength(paths.join(inside, LONGEST_SOCKET_NAME)) <= SOCKET_PATH_MAX) return inside
  const runtime = deps.env['XDG_RUNTIME_DIR']
  const base = runtime !== undefined && paths.isAbsolute(runtime) ? runtime : deps.tmpdir()
  const name = `floti-${createHash('sha256').update(dataDir).digest('hex').slice(0, 6)}`
  return paths.join(base, name)
}

export interface Exit {
  code: number | null
  signal: NodeJS.Signals | null
  /** Set when the program could not be run at all. */
  error?: Error
}

/** Settles when `child` has exited or could not be started. */
export function exitOf(child: HostChild): Promise<Exit> {
  return new Promise((resolve) => {
    child.once('exit', (code, signal) => resolve({ code, signal }))
    child.once('error', (error) => resolve({ code: null, signal: null, error }))
  })
}

function failure(sentence: string): LocalHostError {
  return new LocalHostError(unreachable(sentence))
}

/** The sentence for a bridge that ended without connecting. */
function bridgeFailure(exit: Exit, binary: string, hostStarted: boolean): LocalHostError {
  if (exit.error !== undefined) return couldNotRun(binary, exit.error)
  switch (exit.code) {
    case BRIDGE_EXIT.unreachable:
      return failure(
        hostStarted
          ? 'The local host Floti started did not answer on its socket'
          : 'No local host answered on its socket'
      )
    case BRIDGE_EXIT.notPinned:
      return failure('Floti has no key pinned for the local host, and no local host has started on this computer yet')
    case BRIDGE_EXIT.hostNotProven:
      return failure('The local host did not prove the key Floti expected, so Floti did not connect to it')
    case BRIDGE_EXIT.hostClosed:
      return failure('The local host closed the connection')
    default:
      return failure(
        exit.code === null
          ? `The connection to the local host ended when floti bridge was stopped by ${exit.signal ?? 'a signal'}`
          : `The connection to the local host failed: floti bridge exited with status ${exit.code}`
      )
  }
}

function couldNotRun(binary: string, error: Error): LocalHostError {
  const code = (error as NodeJS.ErrnoException).code
  return failure(`Floti could not run the local host program at ${binary} (${code ?? error.message})`)
}

/** Ends a sentence's full stop, so a clause can follow it. */
export function clause(sentence: string): string {
  return sentence.trim().replace(/\.$/, '')
}

/** Closes a child's standard input, which ends the bridge's connection. */
export function closeInput(child: HostChild): void {
  if (child.stdin !== null && !child.stdin.writableEnded && !child.stdin.destroyed) child.stdin.end()
}

type BridgeAttempt = { connection: HostConnection; exited: Promise<Exit>; child: HostChild } | { exit: Exit }

/**
 * Connects to the local host, starting it when none answers. With
 * `startHost` false it only connects: a host that does not answer is a
 * failure, for a host the desktop waits for rather than replaces. Rejects with a
 * `LocalHostError` whose message is the one sentence to show.
 */
export async function startLocalHost(
  places: HostPlaces,
  deps: LauncherDeps,
  {
    startHost: mayStart = true,
    starting
  }: {
    startHost?: boolean
    /** Called as a host is started because none answered. */
    starting?: () => void
  } = {}
): Promise<LocalHost> {
  const binary = flotiBinary(places, deps)
  if (!deps.exists(binary)) {
    throw failure(`Floti could not find the local host program at ${binary}`)
  }
  const env = hostEnvironment(places, deps)
  const folder = clientFolder(places, deps.platform)
  const options: SpawnOptions = {
    env,
    stdio: ['pipe', 'pipe', 'pipe'],
    windowsHide: true
  }
  const hostOptions: SpawnOptions = {
    env,
    stdio: ['ignore', 'pipe', 'pipe'],
    windowsHide: true,
    detached: true
  }
  const hostArgs = ['host', ...desktopArgs(places)]

  const bridge = async (): Promise<BridgeAttempt> => {
    const child = deps.spawn(binary, ['bridge', folder], options)
    const exited = exitOf(child)
    // Its one line on standard error says why it failed; the exit status says
    // the same, and nothing it prints is logged.
    child.stderr?.resume()
    if (child.stdout === null || child.stdin === null) {
      closeInput(child)
      return { exit: await exited }
    }
    try {
      const connection = await connectHost({
        transport: { input: child.stdout, output: child.stdin },
        appVersion: deps.appVersion,
        ...(deps.deviceName !== undefined ? { deviceName: deps.deviceName } : {}),
        ...(deps.protocol !== undefined ? { protocol: deps.protocol } : {}),
        ...(deps.browser !== undefined ? { browser: deps.browser } : {}),
        log: deps.log
      })
      return { connection, exited, child }
    } catch (error) {
      closeInput(child)
      if (error instanceof HostRefusedError) {
        await exited
        const sentence = unreachable(clause(error.message))
        throw error.refused === null ? new LocalHostError(sentence) : new LocalHostRefusedError(sentence, error.refused)
      }
      return { exit: await exited }
    }
  }

  let attempt = await bridge()
  let host: StartedHost | null = null
  const first = 'exit' in attempt && attempt.exit.error === undefined ? attempt.exit.code : null
  // A client that has pinned no host key does not knock on the socket, so
  // "nothing pinned, no host key to learn" is also what it says when no host
  // has ever run here; a host started then writes the key the bridge pins at
  // its first connection. One already running refuses to start a second on
  // its folders, and the sentence stays "nothing pinned".
  if (mayStart && (first === BRIDGE_EXIT.unreachable || first === BRIDGE_EXIT.notPinned)) {
    deps.log(
      first === BRIDGE_EXIT.unreachable
        ? 'host: no local host answered; starting one'
        : 'host: no host key pinned and none to learn yet; starting one'
    )
    const unpinned = attempt
    starting?.()
    try {
      // A host still ending its sessions does not answer but holds the
      // folders; one that answers and only refuses the desktop is not waited for.
      host = await startHost(places, binary, hostArgs, hostOptions, deps, first === BRIDGE_EXIT.unreachable)
    } catch (error) {
      // Only a host that found one already running leaves "nothing pinned"
      // the reason; one that stopped for a reason of its own says that.
      if (first === BRIDGE_EXIT.notPinned && error instanceof HostFoldersHeld && 'exit' in unpinned) {
        throw bridgeFailure(unpinned.exit, binary, false)
      }
      throw error
    }
    try {
      attempt = await bridge()
    } catch (error) {
      await host.abandon()
      throw error
    }
  }
  if ('exit' in attempt) {
    const why = bridgeFailure(attempt.exit, binary, host !== null)
    deps.log(`host: could not connect (${describeExit(attempt.exit)})`)
    await host?.abandon()
    throw why
  }

  const { connection, exited, child } = attempt
  void exited.then((exit) => deps.log(`host: floti bridge ended (${describeExit(exit)})`))
  // Connected: the host the desktop started is the host's own from here on.
  host?.release()
  let closing: Promise<void> | null = null
  return {
    connection,
    startedHost: host !== null,
    close: () => {
      closing ??= (async () => {
        connection.close()
        closeInput(child)
        await exited
      })()
      return closing
    }
  }
}

/**
 * Sends the local host a restart frame through a `floti bridge` of its own,
 * in place of a `hello`: `restartAsk` (what a restart would mean) or, with
 * `restart`, `restart` itself. Resolves with the host's answer, or null when
 * no host answered on the socket. Never starts a host. Rejects with a
 * `LocalHostError` for any other failure, `signal` aborting the wait included.
 */
export async function localHostRestartFrame(
  places: HostPlaces,
  deps: Omit<LauncherDeps, 'setTimeout' | 'clearTimeout'>,
  restart: boolean,
  signal?: AbortSignal
): Promise<RestartState | null> {
  const binary = flotiBinary(places, deps)
  if (!deps.exists(binary)) throw failure(`Floti could not find the local host program at ${binary}`)
  const child = deps.spawn(binary, ['bridge', clientFolder(places, deps.platform)], {
    env: hostEnvironment(places, deps),
    stdio: ['pipe', 'pipe', 'pipe'],
    windowsHide: true
  })
  const exited = exitOf(child)
  child.stderr?.resume()
  if (child.stdout === null || child.stdin === null) {
    closeInput(child)
    throw bridgeFailure(await exited, binary, false)
  }
  try {
    const state = await restartFrame({
      transport: streamTransport(child.stdout, child.stdin),
      appVersion: deps.appVersion,
      ...(deps.deviceName !== undefined ? { deviceName: deps.deviceName } : {}),
      restart,
      ...(signal !== undefined ? { signal } : {})
    })
    closeInput(child)
    await exited
    return state
  } catch {
    closeInput(child)
    const exit = await exited
    if (exit.error === undefined && exit.code === BRIDGE_EXIT.unreachable) return null
    throw bridgeFailure(exit, binary, false)
  }
}

/**
 * What a host's restart state means for the floti this desktop carries: its
 * sessions are taken over, and none ends, only when its keeper speaks this
 * floti's keeper link version; with no keeper, or another link, every one
 * ends and the new host offers them back.
 */
export function restartOffer(state: RestartState): LocalHostRestartOffer {
  const keeps = state.keeperLink === KEEPER_LINK_VERSION
  return { hostVersion: state.hostVersion, sessions: state.sessions, ends: keeps ? 0 : state.sessions }
}

/**
 * The protocol major the restart frames came with. A host on an older one
 * (2.4.1-preview.7's speaks 1.x) closes a connection that starts with one, so
 * it is never sent one, nor `host:stop`.
 */
export const RESTART_FRAMES_MAJOR = 2

/** Whether a host that refused this desktop naming `refused` is one from before the restart frames. */
export function fromBeforeRestart(refused: RefusedVersions | null): refused is RefusedVersions {
  return refused !== null && refused.host.major < RESTART_FRAMES_MAJOR
}

/**
 * Restart host to update for a host from before the restart frames, which
 * cannot be asked what it runs: it is named by the protocol it refused this
 * desktop with, no count is given, and nothing ends, since its process is ended
 * as a crash would end it and the floti this desktop carries takes its keeper
 * back (`endOldLocalHost`).
 */
export function oldHostOffer(refused: RefusedVersions): LocalHostRestartOffer {
  return {
    hostVersion: `protocol ${String(refused.host.major)}.${String(refused.host.minor)}`,
    sessions: null,
    ends: 0
  }
}

/**
 * Ends the local host when it speaks protocol 1.x, from before the restart
 * frames: runs `floti end-old-host` from the floti this desktop carries, which
 * ends that host's process alone, as a crash would, leaving its session
 * keeper running, and exits once it has gone. Nothing is sent to the host
 * that it could handle: no restart frame, no protocol-1.0 `hello` and no
 * `host:stop`. Only on the user's click, or in an update the link runs by
 * itself (`connectUpdatingLocalHost`). Rejects with the sentence to
 * show, its one line on standard error in it, when nothing was ended.
 */
export async function endOldLocalHost(
  places: HostPlaces,
  deps: Omit<LauncherDeps, 'setTimeout' | 'clearTimeout'>
): Promise<void> {
  const binary = flotiBinary(places, deps)
  if (!deps.exists(binary)) throw failure(`Floti could not find the local host program at ${binary}`)
  deps.log('host: ending the local host on protocol 1.x for an update, leaving its session keeper running')
  // Its one line on standard error says why it ended nothing.
  const { exit, said } = await runToEnd(
    deps.spawn(binary, ['end-old-host', clientFolder(places, deps.platform)], {
      env: hostEnvironment(places, deps),
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: true
    })
  )
  if (exit.error !== undefined) throw couldNotRun(binary, exit.error)
  if (exit.code === 0) return
  if (exit.code === BRIDGE_EXIT.unreachable) throw new NothingToRestart()
  const why = said.replace(/^floti end-old-host: /, '').trim()
  deps.log(`host: floti end-old-host ended nothing (${describeExit(exit)})`)
  throw new LocalHostError(
    `This PC’s host was not restarted: ${why === '' ? `floti end-old-host exited with status ${String(exit.code)}.` : why}`
  )
}

/**
 * A program run to its end, nothing it prints on standard output read: how it
 * exited and what it wrote on standard error, which is read to its end
 * unless the program could not be run at all.
 */
async function runToEnd(child: HostChild): Promise<{ exit: Exit; said: string }> {
  const exited = exitOf(child)
  child.stdout?.resume()
  let said = ''
  const { stderr } = child
  const heard =
    stderr === null
      ? Promise.resolve()
      : new Promise<void>((resolve) => {
          stderr.on('data', (chunk: Buffer | string) => {
            said += chunk.toString()
          })
          stderr.on('error', () => resolve())
          stderr.once('end', () => resolve())
          stderr.once('close', () => resolve())
        })
  const exit = await exited
  if (exit.error === undefined) await heard
  return { exit, said }
}

/**
 * Waits until no host holds this computer's host folders, through `floti
 * wait-host-exit` (bounded by the start deadline) from the floti that starts
 * hosts. A host that is ending (restarted, stopped, or killed while its
 * sessions are handed to the keeper) stops answering on its socket first and
 * lets go of its data folder last, once its store is released, which can
 * take seconds; a host started before then only finds the folders held and
 * exits. Resolves true once none holds them, and false for a floti from
 * before that command (it exits with the usage status), which cannot wait.
 * Rejects with `failed`, then why, when the folders were still held.
 */
async function waitForHostFolders(places: HostPlaces, deps: LauncherDeps, failed: string): Promise<boolean> {
  const binary = flotiBinary(places, deps)
  // Its one line on standard error says why it stopped waiting.
  const { exit, said } = await runToEnd(
    deps.spawn(binary, ['wait-host-exit'], {
      env: hostEnvironment(places, deps),
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: true
    })
  )
  if (exit.error !== undefined) throw couldNotRun(binary, exit.error)
  if (exit.code === 0) return true
  if (exit.code === BRIDGE_EXIT.usage) {
    deps.log('host: this floti cannot wait for a host to let go of its folders')
    return false
  }
  const why = said.replace(/^floti wait-host-exit: /, '').trim()
  deps.log(`host: floti wait-host-exit stopped waiting (${describeExit(exit)})`)
  throw new LocalHostError(
    unreachable(`${failed}: ${why === '' ? `floti wait-host-exit exited with status ${String(exit.code)}` : why}`)
  )
}

/**
 * Restarts the local host for an update. A host whose last refusal named
 * protocol 1.x (`fromBeforeRestart`) is ended as a crash would end it
 * (`endOldLocalHost`), which waits until it has let go of its folders. Any
 * other is sent `restart`, which leaves every session running in its keeper
 * when it has one and exits; this then waits until no host answers on the
 * socket, trying every `HOST_RETRY_MS` up to the start deadline, then until
 * it has let go of its folders (`waitForHostFolders`), and resolves with the
 * host's answer. Either way the caller then starts the floti this desktop
 * carries, which takes the sessions over when it speaks the keeper's link,
 * and starts one host, since none holds the folders. On the user's click, or by the link itself
 * for a host that refused this desktop as older, once the floti a restart
 * starts is known to speak this desktop's protocol (`connectUpdatingLocalHost`).
 */
export async function restartLocalHost(
  places: HostPlaces,
  deps: LauncherDeps,
  refused: RefusedVersions | null = null
): Promise<RestartState | null> {
  if (fromBeforeRestart(refused)) {
    await endOldLocalHost(places, deps)
    return null
  }
  const state = await localHostRestartFrame(places, deps, true)
  if (state === null) throw new NothingToRestart()
  deps.log(`host: restarting the local host on floti ${state.hostVersion} for an update`)
  for (let waited = 0; ; waited += HOST_RETRY_MS) {
    if (waited >= HOST_START_DEADLINE_MS) {
      throw failure('The local host was asked to restart and was still answering after 30 seconds')
    }
    await new Promise<void>((resolve) => deps.setTimeout(resolve, HOST_RETRY_MS))
    const still = await localHostRestartFrame(places, deps, false).catch(() => 'failed' as const)
    if (still === null) {
      // A floti that cannot wait leaves it to the start, which waits for the folders itself.
      await waitForHostFolders(places, deps, 'This PC’s host was asked to restart and did not let go of its folders')
      return state
    }
  }
}

/** A step of the local host's connect as the launcher says it; the link adds when it began. */
export type LocalHostStepSaid = LocalHostStep extends infer Step
  ? Step extends LocalHostStep
    ? Omit<Step, 'since'>
    : never
  : never

/**
 * Whether restarting the local host onto the floti a restart starts
 * (`flotiBinary`) gives this desktop a host it can use (`hostUpdatePlan`), asked
 * of that floti's `floti version` (`versionOf`, null when it could not be
 * run). `refused` is the host's last refusal, null for a host that welcomed
 * this desktop with an older floti.
 */
export async function localHostUpdatePlan(
  places: HostPlaces,
  deps: Pick<LauncherDeps, 'platform' | 'env' | 'protocol'>,
  refused: RefusedVersions | null,
  versionOf: (binary: string) => Promise<string | null>
): Promise<HostUpdatePlan> {
  const path = flotiBinary(places, deps)
  return hostUpdatePlan(refused, { path, versionLine: await versionOf(path) }, deps.protocol ?? PROTOCOL_VERSION)
}

/** How `connectUpdatingLocalHost` remembers a floti a restart failed to make usable: its path and what `floti version` printed. */
export function failedTargetKey(path: string, versionLine: string | null): string {
  return JSON.stringify([path, versionLine])
}

/**
 * Brings a local host that welcomed this desktop with an older floti onto the
 * floti a restart starts, inside the connect that reached it, when that ends
 * nothing (`welcomedHostUpdatePlan`): a host on the same protocol is never
 * refused, so a desktop update would otherwise leave it running the old floti.
 * The host is asked which keeper it runs (`restartAsk`, bounded by
 * `RESTART_ASK_DEADLINE_MS`) first, and one whose keeper that floti would not
 * take back, with every session and plain terminal in it, is left running,
 * with its offer in Settings › Hosts, as is one that does not answer. Otherwise the connection is closed, the host is
 * restarted as Restart host to update restarts it (`restartLocalHost`), and
 * the host it starts is connected to. One restart at most: a restart that
 * fails, or whose host still runs an older floti, puts that floti in
 * `failedTargets` and the connect goes on with whichever host answers. Each
 * host kept and each failure is logged.
 */
async function updateWelcomedLocalHost(
  places: HostPlaces,
  deps: LauncherDeps,
  options: {
    versionOf: (binary: string) => Promise<string | null>
    step: (step: LocalHostStepSaid) => void
    starting: () => void
    failedTargets: Set<string>
  },
  local: LocalHost
): Promise<LocalHost> {
  const { hostVersion } = local.connection.welcome
  const facts: WelcomedHostFacts = {
    remote: false,
    hostVersion,
    desktopVersion: deps.appVersion,
    keeperLink: KEEPER_LINK_VERSION
  }
  let plan = welcomedHostUpdatePlan(facts)
  if (plan.kind !== 'askTarget') return local
  const path = flotiBinary(places, deps)
  const versionLine = await options.versionOf(path)
  const target = failedTargetKey(path, versionLine)
  facts.target = hostUpdatePlan(null, { path, versionLine }, deps.protocol ?? PROTOCOL_VERSION)
  plan = welcomedHostUpdatePlan(facts)
  if (plan.kind === 'keep') {
    deps.log(`host: the local host runs floti ${hostVersion}, older than this Floti, and was kept: ${plan.why ?? ''}`)
    return local
  }
  if (plan.kind !== 'askHost') return local
  const to = plan.to
  if (options.failedTargets.has(target)) {
    deps.log(`host: the local host runs floti ${hostVersion}; restarting it onto floti ${to} did not take once in this run, so it is not restarted again`)
    return local
  }
  const deadline = new AbortController()
  const timer = deps.setTimeout(() => deadline.abort(), RESTART_ASK_DEADLINE_MS)
  let state: RestartState | null
  try {
    state = await localHostRestartFrame(places, deps, false, deadline.signal)
  } catch (error) {
    deps.log(
      deadline.signal.aborted
        ? `host: the local host runs floti ${hostVersion} and was kept: it did not say within ${String(RESTART_ASK_DEADLINE_MS / 1000)}s what a restart would end`
        : `host: the local host runs floti ${hostVersion} and was kept: asking what a restart would end failed (${(error as Error).message})`
    )
    return local
  } finally {
    deps.clearTimeout(timer)
  }
  if (state === null) {
    deps.log(`host: the local host runs floti ${hostVersion} and was kept: it did not answer what a restart would end`)
    return local
  }
  facts.host = { keeperLink: state.keeperLink }
  plan = welcomedHostUpdatePlan(facts)
  if (plan.kind !== 'restart') {
    if (plan.kind === 'keep' && plan.why !== null) deps.log(`host: ${plan.why}`)
    return local
  }
  deps.log(`host: the local host runs floti ${hostVersion}, older than this Floti; restarting it onto floti ${to}, which ends nothing`)
  options.step({ step: 'updating', from: hostVersion, to })
  await local.close()
  try {
    await restartLocalHost(places, deps, null)
  } catch (error) {
    if (error instanceof NothingToRestart) {
      deps.log('host: the local host had gone before it could be restarted; starting the new one')
      await waitForHostFolders(places, deps, 'This PC’s host stopped before it could be restarted and did not let go of its folders')
    } else {
      options.failedTargets.add(target)
      deps.log(`host: restarting the local host onto floti ${to} failed (${(error as Error).message}); connecting to the host that runs`)
    }
  }
  const after = await startLocalHost(places, deps, { startHost: true, starting: options.starting })
  const now = after.connection.welcome.hostVersion
  if (hostFlotiOlder(now, to)) {
    options.failedTargets.add(target)
    deps.log(`host: the local host still runs floti ${now} after the restart onto floti ${to}; it is not restarted again in this run`)
  }
  return after
}

/**
 * Connects to the local host as `startLocalHost` does, and updates a host
 * older than this desktop by itself: when the host refuses the `hello` saying to
 * update the host, and the floti a restart starts speaks this desktop's
 * protocol (`localHostUpdatePlan`), it restarts the host onto that floti
 * (`restartLocalHost`; the keeper carries every session over) and connects
 * to the host it starts, all inside this one connect, so whatever waits on
 * the connection waits through the update instead of failing. At most one
 * restart per call: a host that still refuses after it is reported refused,
 * saying the restart did not take, and that floti (its path and its
 * `floti version` line) goes into `failedTargets`, which the caller keeps for
 * the rest of the run: a later connect refused by a host is answered with
 * the refusal instead of restarting onto it again, since every restart hands
 * the keeper over. When the floti cannot serve, nothing is
 * restarted and the refusal says which floti it is and why. With
 * `startHost` false (a host the desktop waits for rather than replaces) a refusal is
 * only reported. A host that welcomes this desktop with an older floti is
 * restarted onto the floti a restart starts in the same connect when that
 * ends nothing (`updateWelcomedLocalHost`), and kept running otherwise. `step` hears each step as it begins; `ready`, `refused` and
 * `unreachable` are the caller's to say, from how this settles.
 */
export async function connectUpdatingLocalHost(
  places: HostPlaces,
  deps: LauncherDeps,
  options: {
    startHost: boolean
    versionOf: (binary: string) => Promise<string | null>
    step: (step: LocalHostStepSaid) => void
    /** The flotis a restart already failed to make usable in this run, by `failedTargetKey`. */
    failedTargets: Set<string>
  }
): Promise<LocalHost> {
  const starting = (): void => options.step({ step: 'starting' })
  options.step({ step: 'connecting' })
  let reached: LocalHost | LocalHostRefusedError
  try {
    reached = await startLocalHost(places, deps, { startHost: options.startHost, starting })
  } catch (error) {
    if (!(error instanceof LocalHostRefusedError) || error.refused.update !== 'host' || !options.startHost) throw error
    reached = error
  }
  if (!(reached instanceof LocalHostRefusedError)) {
    return options.startHost ? await updateWelcomedLocalHost(places, deps, { ...options, starting }, reached) : reached
  }
  const refusal = reached
  const path = flotiBinary(places, deps)
  const versionLine = await options.versionOf(path)
  const plan = hostUpdatePlan(refusal.refused, { path, versionLine }, deps.protocol ?? PROTOCOL_VERSION)
  const target = failedTargetKey(path, versionLine)
  if (plan.kind === 'restart' && options.failedTargets.has(target)) {
    deps.log(`host: the local host is older than this Floti; floti ${plan.to} did not take once in this run, so it is not restarted again`)
    throw new LocalHostRefusedError(
      `${refusal.message} Floti restarted this PC’s host onto floti ${plan.to} once already, and the host it started refused this Floti too, so it was not restarted again.`,
      refusal.refused
    )
  }
  if (plan.kind === 'cannot') {
    deps.log(`host: the local host is older than this Floti and was not restarted (${plan.sentence})`)
    throw new LocalHostRefusedError(`${refusal.message} ${plan.sentence}`, refusal.refused)
  }
  const { host } = refusal.refused
  deps.log(`host: the local host speaks protocol ${String(host.major)}.${String(host.minor)}; restarting it onto floti ${plan.to}`)
  options.step({ step: 'updating', from: `protocol ${String(host.major)}.${String(host.minor)}`, to: plan.to })
  try {
    await restartLocalHost(places, deps, refusal.refused)
  } catch (error) {
    if (!(error instanceof NothingToRestart)) throw error
    // It went by itself since it refused (a host Floti started stops once
    // nothing runs and no client is attached): the new one is started all
    // the same, once the old one has let go of its folders.
    deps.log('host: the local host had gone before it could be restarted; starting the new one')
    await waitForHostFolders(places, deps, 'This PC’s host stopped before it could be restarted and did not let go of its folders')
  }
  try {
    return await startLocalHost(places, deps, { startHost: true, starting })
  } catch (error) {
    if (!(error instanceof LocalHostRefusedError)) throw error
    options.failedTargets.add(target)
    throw new LocalHostRefusedError(
      `${error.message} Floti restarted this PC’s host onto floti ${plan.to}, and the host it started refused this Floti too.`,
      error.refused
    )
  }
}

/**
 * A desktop page's own connection to the local host: a `floti bridge` of its
 * own, run from the desktop's client folder as main's is, whose frames main pipes to
 * the page and never reads. The device key and the Noise session stay in the
 * bridge; the page sees only protocol frames.
 */
export interface PageBridge {
  /** The page's bytes, to the host. Ignored once ended. */
  write(bytes: Uint8Array): void
  /** Closes the bridge's standard input, which ends its connection. */
  end(): void
  /** Ends the bridge and every process it started on this computer at once, as `LocalHost.kill`; a remote host's bridge only. */
  kill?(): void
  /** Settles once the bridge has exited: null when it closed, or the sentence saying why it failed. */
  readonly ended: Promise<string | null>
}

/**
 * Starts a page's bridge to the host that is already running: main opens one
 * only after its own link has connected, so the host key is pinned and the
 * host is listening. `data` gets the host's bytes, unread.
 */
export function openPageBridge(
  places: HostPlaces,
  deps: Pick<LauncherDeps, 'platform' | 'env' | 'tmpdir' | 'exists' | 'spawn'>,
  data: (bytes: Uint8Array) => void
): PageBridge {
  const binary = flotiBinary(places, deps)
  if (!deps.exists(binary)) {
    const missing = failure(`Floti could not find the local host program at ${binary}`).message
    return { write: () => undefined, end: () => undefined, ended: Promise.resolve(missing) }
  }
  const child = deps.spawn(binary, ['bridge', clientFolder(places, deps.platform)], {
    env: hostEnvironment(places, deps),
    stdio: ['pipe', 'pipe', 'pipe'],
    windowsHide: true
  })
  const exited = exitOf(child)
  // Its one line on standard error says why it failed; the exit status says
  // the same, and nothing it prints is logged.
  child.stderr?.resume()
  child.stdout?.on('data', (chunk: Uint8Array) =>
    data(new Uint8Array(chunk.buffer, chunk.byteOffset, chunk.byteLength))
  )
  const stdin = child.stdin
  const open = (): boolean => stdin !== null && !stdin.writableEnded && !stdin.destroyed
  // A write racing the bridge's exit fails on the pipe; the exit says why.
  stdin?.on('error', () => undefined)
  return {
    write: (bytes) => {
      if (open()) stdin?.write(bytes)
    },
    end: () => closeInput(child),
    ended: exited.then((exit) =>
      exit.error === undefined && exit.code === BRIDGE_EXIT.closed ? null : bridgeFailure(exit, binary, false).message
    )
  }
}

export function describeExit(exit: Exit): string {
  if (exit.error !== undefined)
    return `could not run: ${(exit.error as NodeJS.ErrnoException).code ?? exit.error.message}`
  return exit.code === null ? `stopped by ${exit.signal ?? 'a signal'}` : `status ${exit.code}`
}

/** A host the desktop started and has not yet connected through. */
interface StartedHost {
  /** The desktop is through with it: it stops reading it and exits without waiting for it. */
  release(): void
  /** Ends it, for a host the desktop could not connect through: it never served anyone. */
  abandon(): Promise<void>
}

/** Waits `ms` on the launcher's clock. */
function delay(deps: Pick<LauncherDeps, 'setTimeout'>, ms: number): Promise<void> {
  return new Promise((resolve) => {
    deps.setTimeout(resolve, ms)
  })
}

/**
 * Starts the host and resolves once it says it is listening. With
 * `waitOut`, a host that finds another still holding its folders (one that
 * is ending lets them go once its sessions are handed over and its store
 * released) is started once more when none holds them (`waitForHostFolders`),
 * so one host is started for it, not one per try. A floti that cannot wait
 * is tried again every `HOST_RETRY_MS` until the start deadline.
 */
async function startHost(
  places: HostPlaces,
  binary: string,
  args: string[],
  options: SpawnOptions,
  deps: LauncherDeps,
  waitOut: boolean
): Promise<StartedHost> {
  const once = (): Promise<StartedHost> => startHostOnce(binary, args, options, deps)
  try {
    return await once()
  } catch (error) {
    if (!(error instanceof HostFoldersHeld) || !waitOut) throw error
  }
  deps.log('host: another host still has the folders; waiting for it to exit')
  if (await waitForHostFolders(places, deps, "Another local host still had Floti's host folders")) return await once()
  for (let tries = Math.ceil(HOST_START_DEADLINE_MS / HOST_RETRY_MS); tries > 0; tries -= 1) {
    await delay(deps, HOST_RETRY_MS)
    try {
      return await once()
    } catch (error) {
      if (!(error instanceof HostFoldersHeld)) throw error
    }
  }
  throw failure(`Another local host still had Floti's host folders after ${HOST_START_DEADLINE_MS / 1000} seconds`)
}

/** Starts `floti host` once, and resolves once it says it is listening. */
async function startHostOnce(
  binary: string,
  args: string[],
  options: SpawnOptions,
  deps: LauncherDeps
): Promise<StartedHost> {
  const child = deps.spawn(binary, args, options)
  const exited = exitOf(child)
  keepStandardError(child, deps)
  const release = (): void => {
    // What it says after its listening line is not read: a host whose
    // console has gone writes on regardless.
    child.stdout?.destroy()
    // It points its standard error at its own log file first thing, so
    // nothing more is expected there.
    child.stderr?.destroy()
    child.unref()
  }
  const abandon = async (): Promise<void> => {
    child.kill()
    await exited
  }

  // Why it did not start, when it says so, and whether it has said all it
  // will: a process's exit can be seen before the last of its output.
  let reason: string | null = null
  let outputEnded: Promise<void> = Promise.resolve()
  const listening = new Promise<'listening'>((resolve) => {
    const stdout = child.stdout
    if (stdout === null) return
    let pending = ''
    /** Reads one line; true once it is the listening line. */
    const read = (line: string): boolean => {
      if (LISTENING.test(line)) return true
      reason = DID_NOT_START.exec(line)?.[1] ?? reason
      return false
    }
    const onData = (chunk: Buffer | string): void => {
      pending += chunk.toString()
      let newline = pending.indexOf('\n')
      while (newline !== -1) {
        const line = pending.slice(0, newline).replace(/\r$/, '')
        pending = pending.slice(newline + 1)
        if (read(line)) {
          // What it says after that is only drained until the desktop lets go.
          stdout.off('data', onData)
          stdout.resume()
          resolve('listening')
          return
        }
        newline = pending.indexOf('\n')
      }
    }
    stdout.on('data', onData)
    outputEnded = new Promise((ended) => {
      const done = (): void => {
        if (pending !== '') read(pending.replace(/\r$/, ''))
        pending = ''
        ended()
      }
      stdout.once('end', done)
      stdout.once('close', done)
    })
  })
  let timer: unknown = null
  const deadline = new Promise<'late'>((resolve) => {
    timer = deps.setTimeout(() => resolve('late'), HOST_START_DEADLINE_MS)
  })

  const outcome = await Promise.race([listening, deadline, exited])
  if (outcome === 'listening') {
    deps.clearTimeout(timer)
    deps.log('host: the local host Floti started is listening')
    return { release, abandon }
  }
  if (outcome === 'late') {
    await abandon()
    throw failure(`The local host did not say it was listening within ${HOST_START_DEADLINE_MS / 1000} seconds`)
  }
  // It has exited. Its reason is read once its output has ended, which a
  // program it left running could hold open: past the deadline, it has none.
  await Promise.race([outputEnded, deadline])
  deps.clearTimeout(timer)
  if (outcome.error !== undefined) throw couldNotRun(binary, outcome.error)
  if (outcome.code === HOST_ALREADY_RUNNING_EXIT) throw new HostFoldersHeld()
  deps.log(`host: the local host Floti started stopped before it was ready (${describeExit(outcome)})`)
  const why = reason as string | null
  if (why !== null) throw new HostEndedEarly(unreachable(`The local host did not start: ${clause(why)}`))
  throw new HostEndedEarly(
    unreachable(
      outcome.code === null
        ? `The local host stopped before it was ready, stopped by ${outcome.signal ?? 'a signal'}`
        : `The local host stopped before it was ready, with status ${outcome.code}`
    )
  )
}

/**
 * Logs each line a host the desktop started writes to standard error, prefixed so
 * it reads as the host's, until the pipe is let go of or ends.
 */
function keepStandardError(child: HostChild, deps: Pick<LauncherDeps, 'log'>): void {
  const stderr = child.stderr
  if (stderr === null) return
  let pending = ''
  const say = (line: string): void => {
    const text = line.replace(/\r$/, '')
    if (text.trim() !== '') deps.log(`host: floti host said: ${text}`)
  }
  stderr.on('data', (chunk: Buffer | string) => {
    pending += chunk.toString()
    let newline = pending.indexOf('\n')
    while (newline !== -1) {
      say(pending.slice(0, newline))
      pending = pending.slice(newline + 1)
      newline = pending.indexOf('\n')
    }
  })
  const done = (): void => {
    if (pending !== '') say(pending)
    pending = ''
  }
  stderr.once('end', done)
  stderr.once('close', done)
  // A pipe let go of while the host writes fails; that is nothing to report.
  stderr.on('error', () => undefined)
}

/** A host the desktop started that exited before it said it was listening. */
class HostEndedEarly extends LocalHostError {}

/** A host the desktop started that found another host still holding its folders or socket. */
class HostFoldersHeld extends HostEndedEarly {
  constructor() {
    super("Another local host is running on Floti's host folders.")
  }
}
