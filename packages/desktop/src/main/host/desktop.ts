import { app, powerMonitor, type BrowserWindow } from 'electron'
import { execFile, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { createReadStream, existsSync } from 'node:fs'
import { readFile, rm, writeFile } from 'node:fs/promises'
import { homedir, hostname, networkInterfaces, tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import {
  finishHostSettingsCarry,
  hostSettingsToCarry,
  listProfiles,
  readPluginFolders,
  readPluginSettings,
  readSettings,
  type AppSettings
} from '@floti/core'
import { parseSums, type FlotiOs, type RemoteHost, type SshConfigHosts, type WslDistroList } from '@floti/core/types'
import { createClientFolderRemoteAdder, type RemoteHostAdder } from './remote-add'
import { readSshConfigHosts } from './ssh-config'
import { discoverClaudeExecutable, setClaudeOverride } from '../claude-cli'
import { emit } from '../ipc'
import { appMode, dataDir, templatesDir } from '../paths'
import type { Confirm, QuitConfirm } from './session-host'
import type { BrowserMcpHost } from '../browser-mcp'
import { nativeProfileDialogs } from '../profiles'
import { updateSettings, type Services } from '../services'
import { createBrowserToolRelay, type BrowserToolRelay } from './browser-tools'
import { createHostFiles, type HostFiles } from './files'
import { withBrowserAvailability } from '../browser-sandbox'
import type { BrowserAvailability } from '../../shared/ipc'
import {
  LocalHostError,
  LocalHostRefusedError,
  carriedFloti,
  connectUpdatingLocalHost,
  desktopProgram,
  withoutAppImage,
  fromBeforeRestart,
  localHostRestartFrame,
  localHostUpdatePlan,
  oldHostOffer,
  openPageBridge,
  restartLocalHost,
  restartOffer,
  startLocalHost,
  type LauncherDeps,
  type RefusedVersions,
  type HostChild,
  type HostPlaces,
  type LocalHost,
  type SpawnOptions
} from './launcher'
import { createHostLink, type HostLink } from './link'
import { createLocalHostSteps, type LocalHostSteps } from './local-host-step'
import { createLocalFloti, ensureLocalFloti, type Ran } from './local-floti'
import { createOwnDataCopy, type OwnDataCopy } from './own-data'
import { createPageLinks, type PageLinks } from './page-link'
import { doctorHosts, recordDoctorHosts } from './doctor-hosts'
import type { PortForwards } from './forwards'
import { createRemoteHostLinks, type RemoteHostLinks } from './remote'
import {
  askRemoteHostRestart,
  hostKeyPinned,
  openRemotePageBridge,
  remoteClientFolder,
  startRemoteHost,
  systemWsl
} from './remote-launcher'
import { networkAddresses, watchNetwork } from './network-watch'
import { createRemoteInstaller, spawnTransportRun, type RemoteInstaller } from './remote-install'
import { createWslKeepAwake } from './wsl-awake'
import { listWslDistros } from './wsl-distros'
import { KEEPER_LINK_VERSION, PROTOCOL_VERSION } from './protocol'
import { RELEASES_DOWNLOAD } from '../update'
import type { LocalHostRestartOffer, RemoteHostStates } from '../../shared/ipc'
import {
  createArtifactPages,
  createRemoteArtifactPages,
  type ArtifactPages,
  type RemoteArtifactPages
} from './artifact-pages'
import { createRemotePlugins, type RemotePlugins } from './remote-plugins'
import { createHostPlugins, type HostPlugins } from './plugins'
import { createHostProfiles, type HostProfiles } from './profiles'
import { createHostResources, type HostResources } from './resources'
import { createHostSessions, type Emit, type HostSessions } from './sessions'
import { createHostWorkspace, type HostWorkspace } from './workspace'

/**
 * Everything the app needs to run its sessions and terminals in the local
 * host, put together from the parts in this folder with Electron's and Node's
 * own: where the desktop's data is, how programs are started, and the window.
 */

export interface DesktopHost extends HostSessions {
  link: HostLink
  /** Answers the browser tool calls the host relays from its sessions. */
  browserRelay: BrowserToolRelay
  /** The desktop's saved profiles, which live in the host while sessions run there. */
  profiles: HostProfiles
  /** Plugin folders, switches, settings, secrets and page files, which the host keeps while sessions run there. */
  plugins: HostPlugins
  /** Each remote host's plugins, attached to its main link (`remote-plugins.ts`). */
  remotePlugins: RemotePlugins
  /** The files of the artifacts This PC's host keeps, and of each remote host's, for the frames showing them. */
  artifactPages: ArtifactPages
  remoteArtifactPages: RemoteArtifactPages
  /**
   * Discovery, scan roots, workspaces, setup, templates and the host's half of
   * the settings, which the host keeps while sessions run there.
   */
  workspace: HostWorkspace
  /** The Files view, notes and artifacts, read and written in the host while sessions run there. */
  files: HostFiles
  /** What each hosted session is holding, from the host's processes-and-ports pass. */
  resources: HostResources
  /** What only the desktop's own database holds, copied into the host once; its state is the window's notice. */
  ownData: OwnDataCopy
}

export interface DesktopHostDeps {
  services: Services
  window: () => BrowserWindow | null
  confirm: Confirm
  /** The quit question, with Quit and keep sessions running beside End sessions and quit. */
  confirmQuit: QuitConfirm
  /** The desktop's browser tools, which answer the calls; null until they exist. */
  browserTools: () => BrowserMcpHost | null
  /** Whether the browser pane runs here; while it does not, no session is given the browser tools. */
  browserAvailability: BrowserAvailability
}

/** The checkout an unpackaged build runs from: `out/main` is three folders inside it. */
const repoRoot = (): string => resolve(__dirname, '..', '..', '..', '..')

/**
 * The installed app's floti installed on its own, put in place once per run
 * (`local-floti.ts`). Every link, bridge and doctor record that runs floti
 * starts after it has settled (`localFloti.after`), so none runs the floti
 * inside the install folder for its whole life.
 */
const localFloti = createLocalFloti(() =>
  ensureLocalFloti(places(), {
    platform: process.platform,
    env: process.env,
    exists: existsSync,
    log: (line) => console.log(line),
    appVersion: app.getVersion(),
    run: runProgram
  })
)

/**
 * Runs a program windowless, without a shell, and answers how it ended;
 * rejects only when it could not be run at all.
 */
function runProgram(command: string, args: string[]): Promise<Ran> {
  return new Promise((resolveRun, rejectRun) => {
    execFile(
      command,
      args,
      { windowsHide: true, env: withoutAppImage(process.env), maxBuffer: 4 * 1024 * 1024 },
      (error, stdout, stderr) => {
        if (error !== null && typeof error.code !== 'number') {
          rejectRun(error)
          return
        }
        resolveRun({ code: error === null ? 0 : (error.code as number), stdout, stderr })
      }
    )
  })
}

/**
 * Where this run's data is and where its `floti` is found. Whether it uses
 * floti installed on its own is read when a program is started, so places
 * kept from before the step settled follow it too.
 */
const places = (): HostPlaces => ({
  appMode,
  dataDir,
  packaged: app.isPackaged,
  resourcesPath: process.resourcesPath,
  get useStandalone() {
    return localFloti.useStandalone()
  },
  repoRoot: repoRoot(),
  templatesDir,
  execPath: desktopProgram(process.execPath, app.isPackaged, { platform: process.platform, env: process.env }),
  appPath: app.getAppPath()
})

const programs = {
  platform: process.platform,
  env: process.env,
  tmpdir,
  exists: existsSync,
  spawn: (command: string, args: string[], options: SpawnOptions): HostChild =>
    spawn(command, args, options)
}

/**
 * One connection to this run's local host, through a bridge of its own; the
 * host is started when none answers, unless `startHost` is false.
 */
export function connectLocalHost(log: (line: string) => void, startHost = true): Promise<LocalHost> {
  return startLocalHost(places(), launcherDeps(log), { startHost })
}

/**
 * What the launcher runs this run's `floti` with. `browser`: whether main's
 * connection says it has a browser, which only a desktop whose browser pane
 * can run does (`browser-sandbox.ts`), so the host grants its sessions the
 * browser tools only where a call has somewhere to go.
 */
function launcherDeps(log: (line: string) => void, browser = true): LauncherDeps {
  return {
    ...programs,
    appVersion: app.getVersion(),
    deviceName: hostname(),
    browser,
    log,
    setTimeout: (run, ms) => setTimeout(run, ms),
    clearTimeout: (timer) => clearTimeout(timer as NodeJS.Timeout)
  }
}

/**
 * The versions the local host's last refusal of this desktop named, kept by the
 * local link from every connect (`createLocalHostLink`): null once a host has
 * welcomed it. A refusal naming protocol 1.x is a host from before the
 * restart frames, which Restart host to update ends as a crash would.
 */
let localRefusal: RefusedVersions | null = null

/**
 * What Restart host to update would do to this run's local host, asked in
 * place of a `hello` so a host that refuses this desktop answers too: the floti
 * there, its sessions, and how many the restart ends. Every one ends when the
 * host's keeper speaks another link version than the floti this desktop
 * carries (`KEEPER_LINK_VERSION`), or the host has no keeper; none otherwise.
 * A host whose last refusal named protocol 1.x has no restart frames and is
 * not asked: its offer names its protocol, gives no count and ends none.
 */
export async function askLocalHostRestart(log: (line: string) => void): Promise<LocalHostRestartOffer> {
  await updatePlanOrThrow(log)
  if (fromBeforeRestart(localRefusal)) return oldHostOffer(localRefusal)
  const state = await localHostRestartFrame(places(), launcherDeps(log), false)
  if (state === null) throw new Error('This PC’s host is not running.')
  return restartOffer(state)
}

/**
 * What `floti version` printed for the floti at `binary`, or null when it
 * could not be run or did not exit cleanly: what an update asks of the floti
 * a restart would start before it restarts anything (`hostUpdatePlan`).
 */
async function flotiVersionLine(binary: string): Promise<string | null> {
  if (!existsSync(binary)) return null
  try {
    const ran = await runProgram(binary, ['version'])
    return ran.code === 0 ? ran.stdout : null
  } catch {
    return null
  }
}

/** The side a refusal named for this PC's host, as an update says where it is from. */
function refusedSide(refused: RefusedVersions | null): string | null {
  return refused === null ? null : `protocol ${String(refused.host.major)}.${String(refused.host.minor)}`
}

/**
 * What main's link to this PC's host is doing, step by step
 * (`local-host-step.ts`): `hostLink:currentStep` answers it and the window
 * hears each on `hostLink:step`.
 */
export const localHostSteps: LocalHostSteps = createLocalHostSteps(() => Date.now())

/**
 * The flotis an automatic restart already failed to make usable in this run
 * (`connectUpdatingLocalHost`): none is restarted onto again, so a host that
 * refuses this desktop after its update is not restarted, keeper and all, on
 * every later connect.
 */
const failedUpdateTargets = new Set<string>()

/**
 * Restart host to update applies the plan an update by itself does: a floti
 * that cannot serve this desktop is never restarted onto, and the question
 * fails with the sentence that says so, before anything is asked of the host.
 */
async function updatePlanOrThrow(log: (line: string) => void): Promise<string> {
  const plan = await localHostUpdatePlan(places(), launcherDeps(log), localRefusal, flotiVersionLine)
  if (plan.kind === 'cannot') throw new LocalHostError(plan.sentence)
  return plan.to
}

/**
 * Each desktop page's own connection to the local host: a bridge per page once
 * main's own `link` has connected.
 */
export function createLocalPageLinks(
  link: HostLink,
  isFlotiPage: (id: number) => boolean,
  log: (line: string) => void,
  nextConnection?: () => number
): PageLinks {
  return createPageLinks({
    ...(nextConnection !== undefined ? { nextConnection } : {}),
    appVersion: app.getVersion(),
    deviceName: hostname(),
    isFlotiPage,
    // A page's connection waits through a host that cannot be used, on the
    // link's one connect: a page open never starts a connect of its own.
    ready: () => link.usable(),
    howEnded: () => ({
      planned: link.endedOnPurpose(),
      restarts: link.restartsHost(),
      ...(link.restarting() ? { restarting: true } : {})
    }),
    openBridge: (data) => openPageBridge(places(), programs, data),
    log
  })
}

/**
 * The desktop's links to the hosts on other computers in its `hosts` setting, each
 * through `floti bridge` and that host's own transport, with its own client
 * folder in this run's data directory. Each connection names this device
 * with the computer's name, and the first one to a host pins its key.
 */
export function createDesktopRemoteHosts(options: {
  isFlotiPage: (id: number) => boolean
  nextConnection: () => number
  changed: (states: RemoteHostStates) => void
  /** Each host's plugins, on its main link. */
  plugins: RemotePlugins
  /** Each host's artifacts' files, on its main link. */
  artifactPages: RemoteArtifactPages
  /** The ports of each host's sessions forwarded to this PC, which close with their sessions. */
  forwards: PortForwards
  /** This PC's own host link, which keeps distros here awake. */
  localLink: HostLink
  log: (line: string) => void
}): RemoteHostLinks {
  const folderOf = (id: string): string => remoteClientFolder(places(), process.platform, id)
  // A distro through another PC is held by that PC's host, found on its link.
  let links: RemoteHostLinks | null = null
  const wsl = createWslKeepAwake({
    local: () => options.localLink.current(),
    reachedWithSsh: (target) => links?.reachedWithSsh(target) ?? null,
    log: options.log
  })
  options.localLink.onConnected(() => wsl.localConnected())
  links = createRemoteHostLinks({
    wsl,
    // A page bridge opens only once this link's own has started, so after it too.
    pinned: (host) => hostKeyPinned(folderOf(host.id), programs),
    start: (host, { signal, started }) =>
      localFloti.after(() =>
        startRemoteHost(
        places(),
        { ...programs, appVersion: app.getVersion(), log: options.log },
        {
          folder: folderOf(host.id),
          transport: host.transport,
          floti: host.floti,
          deviceName: hostname(),
          signal,
          started
        }
      )
      ),
    openBridge: (host, data) =>
      openRemotePageBridge(
        places(),
        programs,
        { folder: folderOf(host.id), transport: host.transport, floti: host.floti },
        data
      ),
    // Its device key and the host key it pinned: nothing else is kept there.
    forget: (host) => rm(folderOf(host.id), { recursive: true, force: true }),
    changed: options.changed,
    linked: (host, link) => {
      const plugins = options.plugins.attach(host.id, link)
      const forwards = options.forwards.attach(host.id, link)
      const artifactPages = options.artifactPages.attach(host.id, link)
      return {
        stop() {
          artifactPages.stop()
          forwards.stop()
          plugins.stop()
        }
      }
    },
    // What `floti doctor` checks besides this PC's host, recorded where it looks.
    hostsChanged: (hosts) => {
      localFloti.after(() => recordDoctorHosts(places(), programs, doctorHosts(hosts, folderOf))).catch(() => {
        // What floti says of the list it was given can name a host in it.
        options.log("host: floti doctor was not told this device's hosts")
      })
    },
    // A transport that died while the computer slept is found at once, not when ssh notices.
    onWake: (listener) => {
      powerMonitor.on('resume', listener)
      powerMonitor.on('unlock-screen', listener)
    },
    onNetworkChange: (listener) => {
      const stop = watchNetwork({
        addresses: () => networkAddresses(networkInterfaces()),
        changed: listener,
        setInterval: (run, ms) => setInterval(run, ms),
        clearInterval: (timer) => clearInterval(timer as NodeJS.Timeout)
      })
      app.once('will-quit', stop)
    },
    now: () => performance.now(),
    isFlotiPage: options.isFlotiPage,
    appVersion: app.getVersion(),
    deviceName: hostname(),
    nextConnection: options.nextConnection,
    log: options.log,
    setTimeout: (run, ms) => setTimeout(run, ms),
    clearTimeout: (timer) => clearTimeout(timer as NodeJS.Timeout)
  })
  return links
}

/** The WSL distros on this PC and on each connected Windows host (`remoteHosts:wslDistros`). */
export function readDesktopWslDistros(
  hosts: () => readonly RemoteHost[],
  links: RemoteHostLinks
): Promise<WslDistroList[]> {
  return listWslDistros({
    run: spawnTransportRun(spawn, process.env),
    platform: process.platform,
    programs: { wsl: systemWsl(process.env) },
    hosts,
    states: () => links.states()
  })
}

/**
 * Adding a host on another computer by connecting to it (`remote-add.ts`):
 * its first connection is main's, in the host's own client folder, the same
 * one its link uses after, so the key it pins is the one the link holds the
 * host to. A host not added has that folder removed.
 */
export function createDesktopRemoteAdder(options: {
  hosts: () => readonly RemoteHost[]
  log: (line: string) => void
}): RemoteHostAdder {
  return createClientFolderRemoteAdder({
    places: places(),
    launcher: { ...programs, appVersion: app.getVersion(), log: options.log },
    deviceName: hostname(),
    hosts: options.hosts,
    log: options.log
  })
}

/** The Host names of this PC's `~/.ssh/config`, read from the user's own home folder. */
export function readDesktopSshHosts(): Promise<SshConfigHosts> {
  return readSshConfigHosts(join(homedir(), '.ssh'), homedir())
}

/** A file's SHA-256, read as a stream. */
function sha256OfFile(path: string): Promise<string> {
  return new Promise((done, fail) => {
    const hash = createHash('sha256')
    createReadStream(path)
      .once('error', fail)
      .on('data', (chunk) => hash.update(chunk))
      .once('end', () => done(hash.digest('hex')))
  })
}

/**
 * Installing and updating floti on the hosts this device adds, through each
 * one's own transport (`remote-install.ts`): this build's own floti, the
 * release's SHA-256 list a release build carries beside it
 * (`floti-SHA256SUMS`, absent from a development build), and the install
 * scripts it carries (`install/`, or the checkout's `scripts/install`).
 */
export function createDesktopRemoteInstaller(
  log: (line: string) => void,
  links: Pick<RemoteHostLinks, 'reconnected'>
): RemoteInstaller {
  const at = places()
  const join = (...parts: string[]): string => resolve(...parts)
  const scripts = at.packaged ? join(at.resourcesPath, 'install') : join(at.repoRoot, 'scripts', 'install')
  return createRemoteInstaller({
    run: spawnTransportRun(spawn, process.env),
    env: process.env,
    platform: process.platform,
    arch: process.arch,
    version: app.getVersion(),
    protocol: PROTOCOL_VERSION,
    ownBuild: async () => {
      const path = carriedFloti(at, programs)
      return existsSync(path) ? { path, sha256: await sha256OfFile(path) } : null
    },
    sums: async () => {
      if (!at.packaged) return null
      try {
        return parseSums(await readFile(join(at.resourcesPath, 'floti-SHA256SUMS'), 'utf8'))
      } catch {
        return null
      }
    },
    script: (os: FlotiOs) => readFile(join(scripts, os === 'windows' ? 'install.ps1' : 'install.sh'), 'utf8'),
    releaseBase: (version) => `${RELEASES_DOWNLOAD}/v${version}`,
    restartState: (host) =>
      localFloti.after(() =>
        askRemoteHostRestart(
          at,
          { ...programs, appVersion: app.getVersion(), log },
          { folder: remoteClientFolder(at, process.platform, host.id), transport: host.transport, floti: host.floti, deviceName: hostname() }
        )
      ),
    keeperLink: KEEPER_LINK_VERSION,
    hostVersionAfter: (id, signal) => links.reconnected(id, signal),
    log
  })
}

/**
 * A link to the local host for this run of the desktop: its folders inside this run's
 * data directory (`hostEnvironment`), `floti` from where this build carries it,
 * and a host started when none answers. A host older than this desktop is
 * restarted onto this run's floti inside the connect, with no question, when
 * that floti speaks this desktop's protocol (`connectUpdatingLocalHost`). Each
 * step is published on `localHostSteps`.
 */
export function createLocalHostLink(log: (line: string) => void, browser = true): HostLink {
  let prepared = false
  return createHostLink({
    start: async ({ startHost }) => {
      if (!prepared) localHostSteps.begin({ step: 'preparing' })
      await localFloti.ready()
      prepared = true
      try {
        const host = await connectUpdatingLocalHost(places(), launcherDeps(log, browser), {
          startHost,
          versionOf: flotiVersionLine,
          step: (step) => localHostSteps.begin(step),
          failedTargets: failedUpdateTargets
        })
        localRefusal = null
        localHostSteps.begin({ step: 'ready' })
        return host
      } catch (error) {
        if (error instanceof LocalHostRefusedError) {
          localRefusal = error.refused
          localHostSteps.begin({ step: 'refused', sentence: error.message, versions: error.refused })
        } else {
          localHostSteps.begin({ step: 'unreachable', reason: (error as Error).message })
        }
        throw error
      }
    },
    restart: async () => {
      const before = localHostSteps.current()
      try {
        const to = await updatePlanOrThrow(log)
        localHostSteps.begin({ step: 'updating', from: refusedSide(localRefusal), to })
        return await restartLocalHost(places(), launcherDeps(log, browser), localRefusal)
      } catch (error) {
        // Nothing was restarted, or the host could not be asked: the link stands where it stood.
        localHostSteps.restore(before)
        throw error
      }
    },
    // A host that refuses this Floti or cannot be reached is tried again on
    // the link's own waits; the window's reads wait for it meanwhile.
    retryFailedConnects: true,
    log,
    setTimeout: (run, ms) => setTimeout(run, ms),
    clearTimeout: (timer) => clearTimeout(timer as NodeJS.Timeout)
  })
}

export function createDesktopHost({
  services,
  window,
  confirm,
  confirmQuit,
  browserTools,
  browserAvailability
}: DesktopHostDeps): DesktopHost {
  const log = (line: string): void => console.log(line)
  const link = createLocalHostLink(log, browserAvailability.available)
  const send: Emit = (channel, payload) => emit(window(), channel, payload)
  // The window hears discovery, the settings and profiles over its own
  // connection (`renderer/src/app/host`); main keeps the host's scan and
  // profiles for its own readers and copies the desktop's into a new host.
  const toNoWindow: Emit = () => undefined
  const workspace = createHostWorkspace({
    link,
    emit: toNoWindow,
    own: () => services.settings,
    writeOwn: (patch) => updateSettings(services, patch),
    hostSettingsToCarry: () => hostSettingsToCarry(services.store),
    hostSettingsCarried: () => {
      finishHostSettingsCarry(services.store)
      services.settings = readSettings(services.store)
    },
    discoveredClaude: discoverClaudeExecutable,
    // Main's own spike page and self-test run the `claude` the local host's sessions run.
    claudeChosen: setClaudeOverride,
    log
  })
  /** The local host's settings over this device's, with the browser tools off where the pane cannot run. */
  const settings = (): AppSettings => withBrowserAvailability(workspace.overlay(services.settings), browserAvailability)
  // The window carries its own terminals, hears its sessions' exits and the
  // host's notifications, and asks its own questions over its own connection;
  // main keeps the running count its quit asks about, the browser tools'
  // identities and the plugins' sessions.
  const hosted = createHostSessions({
    link,
    emit: toNoWindow,
    confirm,
    confirmQuit,
    windowFocused: () => false,
    relist: true,
    layout: services.lost.layout,
    knownProject: (cwd) => workspace.knownProject(cwd),
    browserTools: () => settings().browserMcp,
    browserIdentityEnded: (key) => browserTools()?.forgetOpener(key),
    log
  })
  // Where the pane cannot run, main says it has no browser and takes no browser calls.
  const browserRelay: BrowserToolRelay = browserAvailability.available
    ? createBrowserToolRelay({
        link,
        opener: (session) => hosted.sessions.browserOpener(session),
        run: (opener, tool, args) => browserTools()?.runBrowserTool(opener, tool, args) ?? null,
        log
      })
    : { stop: () => undefined }
  const profiles = createHostProfiles({
    link,
    dialogs: nativeProfileDialogs(window),
    emit: toNoWindow,
    ownProfiles: () => listProfiles(services.store),
    copied: () => services.settings.profilesCopiedToHostAt !== null,
    markCopied: () => {
      updateSettings(services, { profilesCopiedToHostAt: new Date().toISOString() })
    },
    readFile: (path) => readFile(path, 'utf8'),
    writeFile: (path, text) => writeFile(path, text, 'utf8'),
    log
  })
  const hostPlugins: HostPlugins = createHostPlugins({
    link,
    copyOwn: {
      folders: () => readPluginFolders(services.store),
      settings: (plugin) => readPluginSettings(services.store, plugin),
      copied: () => services.settings.pluginsCopiedToHostAt !== null,
      markCopied: () => {
        updateSettings(services, { pluginsCopiedToHostAt: new Date().toISOString() })
      }
    },
    log
  })
  const remotePlugins = createRemotePlugins({ log })
  const artifactPages = createArtifactPages(link)
  const remoteArtifactPages = createRemoteArtifactPages()
  // Kept for the artifact frames main answers from the host's bytes.
  const files = createHostFiles({ link, emit: toNoWindow, log })
  // Kept for the session tools' detail; the window reads its own.
  const resources = createHostResources({ link, emit: toNoWindow, log })
  // Read from desktop.db and sent; the host records that it finished.
  const ownData = createOwnDataCopy({ link, store: services.store, log })
  ownData.onChange((state) => send('ownData:changed', state))
  return {
    ...hosted,
    link,
    browserRelay,
    profiles,
    plugins: hostPlugins,
    remotePlugins,
    artifactPages,
    remoteArtifactPages,
    workspace,
    files,
    resources,
    ownData
  }
}
