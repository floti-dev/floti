import type { ChannelListener } from '@floti/core/chat'
import { LOCAL_HOST_KEY, LOCAL_HOST_LABEL, type AppSettings } from '@floti/core/types'
import type { TerminalChannel, TerminalGrid } from '../../../shared/host/streams'
import { createOpenTerminals, type OpenTerminals } from './host/openTerminals'
import type { DesktopBridge, FollowedChannel } from '../../../shared/ipc'
import { createDesktopTools, type DesktopTools } from './host/desktopTools'
import { createDevices, type Devices } from './host/devices'
import { createPhones, type Phones } from './host/phones'
import { createHostSpeech, type HostSpeech } from './host/speech'
import { createUpdates, type Updates } from './host/updates'
import {
  createConnectedHosts,
  createHostBridges,
  type ConnectedHosts,
  type HostBridge
} from './host/hostBridges'
import { createHostState, type HostStateStore } from './host/hostState'
import { createSeenHostVersion, type SeenHostVersionStore } from './host/hostVersions'
import { createLocalHostStep, type LocalHostStepStore } from './host/localHostStep'
import { createLocalHostUsable, usabilityOf, type LocalHostUsableStore } from './host/localHostUsable'
import { WINDOW_CAPABILITIES, createPageLink } from './host/link'
import { createRemoteHosts, type RemoteHostsStore } from './host/remoteHosts'
import { onWindowInFront, windowInFront } from './panels/flotiWindows'
import type { HostAdapter } from './host/router'

declare global {
  interface Window {
    /** Injected by the preload. The renderer's only route to the main process. */
    readonly desktop: DesktopBridge
  }
}

const log = (line: string): void => console.warn(line)

/** What main's link to this PC's host is doing: connecting, starting, updating it, ready (`host/localHostStep.ts`). */
export const localHostStep: LocalHostStepStore = createLocalHostStep(window.desktop, log)

/**
 * Whether this PC's host can be used, from main's steps, kept through main's
 * retries: what the window's one notice, the sidebar and the Restore
 * page say while it cannot be (`host/localHostUsable.ts`).
 */
export const localHostUsable: LocalHostUsableStore = createLocalHostUsable(localHostStep)

/**
 * This window's own connection to the local host, used only while sessions
 * run there (`host/link.ts`). Its reads wait while the host cannot be used.
 */
const link = createPageLink({
  bridge: window.desktop,
  capabilities: WINDOW_CAPABILITIES,
  usability: usabilityOf(localHostUsable),
  log
})

/** What the window calls each host on another computer: its name in the `hosts` setting, learnt from main. */
const hostNames = new Map<string, string>()
let namesAsked = false
const learnNames = (settings: Pick<AppSettings, 'hosts'>): void => {
  hostNames.clear()
  for (const host of settings.hosts) hostNames.set(host.id, host.name)
}
const nameOf = (host: string): string => {
  if (host === LOCAL_HOST_KEY) return LOCAL_HOST_LABEL
  if (!namesAsked) {
    namesAsked = true
    window.desktop.on('ownSettings:changed', learnNames)
    window.desktop.invoke('ownSettings:read').then(learnNames, (error: unknown) => {
      log(`host: the hosts' names were not read (${(error as Error).message})`)
    })
  }
  return hostNames.get(host) ?? host
}

/**
 * One bridge per host: this PC's, and one for each host on another computer
 * the window reaches, each with its own link, adapters and router
 * (`host/hostBridges.ts`).
 */
const hostBridges = createHostBridges({
  own: window.desktop,
  localLink: link,
  front: {
    focused: () => windowInFront() !== null,
    onChange: onWindowInFront
  },
  storage: sessionStorage,
  onFocus: (listener) => window.addEventListener('focus', listener),
  nameOf,
  log
})

const local = hostBridges.hostBridge(LOCAL_HOST_KEY)

/** Whether the window has its host: lost from a crash until it is connected again (`host/hostState.ts`). */
export const hostState: HostStateStore = createHostState(link)

/** The floti version this PC's host last named, or the versions it refused this desktop with (`host/hostVersions.ts`). */
export const seenHostVersion: SeenHostVersionStore = createSeenHostVersion(link)

/**
 * Each host on another computer this device added: where main's link to it
 * stands, and its running sessions over the window's connection to it, the
 * one its bridge holds (`host/remoteHosts.ts`).
 */
export const remoteHosts: RemoteHostsStore = createRemoteHosts({
  bridge: window.desktop,
  pageLink: (host) => hostBridges.hostBridge(host).link,
  log
})

/** The hosts on another computer connected now, in the order main lists them. */
export const connectedHosts: ConnectedHosts = createConnectedHosts(remoteHosts)

/**
 * The bridge to one host: `desktop` for this PC's (`LOCAL_HOST_KEY`), and for a
 * host on another computer, by its id, the router to its own adapters over
 * the window's own connection to it.
 */
export const bridgeFor = (host: string): DesktopBridge => hostBridges.bridgeFor(host)

/**
 * The floti-desktop tools: heard on the window's own connection to every
 * host, this PC's and each remote one as its bridge is made, and answered by
 * what the app registers once it has drawn (`host/desktopTools.ts`).
 */
export const desktopTools: DesktopTools = createDesktopTools(log)
hostBridges.each((bridge: HostBridge) => desktopTools.listen(bridge.host, bridge.link))

/** Calls `listener` with every host's bridge, this PC's first, and each made from now on. Returns the stop. */
export const eachHostBridge = (listener: (host: string, bridge: DesktopBridge) => void): (() => void) =>
  hostBridges.each((bridge: HostBridge) => listener(bridge.host, bridge.desktop))

/**
 * Settings > Computers & phones: who is attached to each connected host, and
 * Disconnect, over the window's own connection to it (`host/devices.ts`).
 */
export const devices: Devices = createDevices({ log })

/** Settings > Computers & phones: the phones each host lets in by a code, and the code (`host/phones.ts`). */
export const phones: Phones = createPhones({ log })

/**
 * Settings > Updates and the status bar's offer: what this PC's host knows
 * about newer releases, Check now and Update, over the window's own
 * connection to it (`host/updates.ts`).
 */
export const updates: Updates = createUpdates(link, { log })

/** Speech dictation on this PC's host, whichever host a session is on (`host/speech.ts`). */
export const hostSpeech: HostSpeech = createHostSpeech(link, log)

/** The window's own connection to this PC's host, for Settings > Computers & phones and Updates. */
export const localHostConnection = (): ReturnType<typeof link.connection> => link.connection()

/** Drops the window's wait to connect to this PC's host again, and connects now (`PageLink.reconnectNow`). */
export const reconnectLocalHost = (): void => link.reconnectNow()

/**
 * Which of a host's sessions have a panel in this window: the layout is this
 * device's own, so the window tells that host's connection which terminals to
 * carry. This PC's by default.
 */
export const hostSessionPanels = {
  show: (ids: readonly number[], host: string = LOCAL_HOST_KEY): void => hostBridges.hostBridge(host).sessions.show(ids),
  draw: (id: number, hasTerminal: boolean, host: string = LOCAL_HOST_KEY): void =>
    hostBridges.hostBridge(host).sessions.draw(id, hasTerminal),
  release: (id: number, host: string = LOCAL_HOST_KEY): void => hostBridges.hostBridge(host).sessions.release(id)
}

/**
 * Calls `listener` with the size each session's (`session:data`) or plain
 * terminal's (`pterm:data`) terminal has on its host, in order with its output
 * (`onGrid` in `host/sessions.ts`), for every host and each made from now on.
 */
export const eachTerminalGrid = (
  channel: TerminalChannel,
  listener: (host: string, id: number, grid: TerminalGrid) => void
): void => {
  hostBridges.each((bridge: HostBridge) =>
    bridge.sessions.onGrid((id, grid, of) => {
      if (of === channel) listener(bridge.host, id, grid)
    })
  )
}

/** The plain terminals open on each host, for every host and each made from now on. */
export const openTerminals: OpenTerminals = createOpenTerminals((listener) =>
  hostBridges.each((bridge: HostBridge) => listener(bridge.host, bridge.sessions))
)

/**
 * Follows one of a host's sessions, on every connection to that host while it
 * lasts (`follow` in `host/chats.ts`); its answer ends it.
 */
export const hostSessionFollow = <C extends FollowedChannel>(
  host: string,
  channel: C,
  hostSessionId: number,
  listener: ChannelListener<C>
): { unsubscribe(): void } => hostBridges.hostBridge(host).chats.follow(channel, hostSessionId, listener)

/** What a chat asks of a session's host, on the connection there is (`host/chats.ts`). */
export const hostChats = (host: string): HostBridge['chats'] => hostBridges.hostBridge(host).chats

/** What an ended session of one host last printed (`lastLines` in `host/sessions.ts`). */
export const hostSessionLastLines = (host: string, id: number): Promise<readonly string[]> =>
  hostBridges.hostBridge(host).sessions.lastLines(id)

/** The notices standing on a host and the list While you were away holds (`host/notices.ts`). */
export const hostNotices = (host: string): HostBridge['notices'] => hostBridges.hostBridge(host).notices

/** Calls `listener` with every host's notices, this PC's first, and each made from now on. Returns the stop. */
export const eachHostNotices = (listener: (host: string, notices: HostBridge['notices']) => void): (() => void) =>
  hostBridges.each((bridge: HostBridge) => listener(bridge.host, bridge.notices))

/** The window's areas that reach this PC's host over its own connection. */
export const hostAdapters: readonly HostAdapter[] = local.adapters

/**
 * The typed bridge to this PC, as a value the app can import.
 *
 * Everything in the renderer goes through this or `bridgeFor`: there is no
 * `ipcRenderer` here to reach for, and a feature that wants a new capability
 * has to add a channel to `shared/ipc.ts`, where both ends are checked.
 *
 * Each channel `boundary.rs` lists as client-only stays on the preload's
 * bridge, each a host adapter takes goes to the host over this window's own
 * connection, and any other is refused (`host/router.ts`).
 */
export const desktop: DesktopBridge = local.desktop
