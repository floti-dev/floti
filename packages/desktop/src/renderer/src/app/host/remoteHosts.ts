import type { SessionResources } from '@floti/core'
import { agentState, pendingSessions, type RemoteHostConnection, type UrgentState } from '@floti/core/types'
import type { HostConnection, HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import { RECONNECT_FIRST_MS, nextReconnectWait } from '../../../../shared/host/reconnect'
import { createHostResources, type HostResources } from '../../../../shared/host/resources'
import type { DesktopBridge, RemoteHostStates } from '../../../../shared/ipc'
import type { PageLink } from './link'

/**
 * The window's view of each host on another computer this device added:
 * where main's link to it stands, and the sessions running there, listed
 * over the window's own connection to that host (`hostLink:open` naming it):
 * the one that host's bridge holds (`hostBridges.ts`), one per host. Opening
 * or starting a remote session in a panel goes through that bridge: this lists
 * them.
 *
 * - Main says where each host stands on `remoteHosts:changed`. The window
 *   connects to a host once main says it is connected, and never asks main to
 *   try: a host that cannot be reached holds up no other.
 * - A host that drops keeps its last rows, which the sidebar dims: its
 *   sessions are still running there. Once main says it is connected again,
 *   the window connects again and its rows come back live by themselves.
 * - The window's own connection can end or fail while main's stays up. The
 *   window then connects again by itself, waiting between tries as every link
 *   does (`shared/host/reconnect.ts`), for as long as main says that host is
 *   connected. The waits start over only once the host has answered something:
 *   a connection that opens and ends at once is not tried in a fast loop. The
 *   waits are the page's own timers, so they go with the window.
 * - Nothing here ends a session, on any host.
 * - While the window is connected to a host, it asks `host:ping` at once and
 *   every `PING_MS` after, one at a time, and keeps how long the last answer
 *   took: the round trip a keystroke there costs, which its status bar item
 *   shows. A host not connected has none.
 * - What each of a host's sessions is holding (processes and ports) comes
 *   from that host's own pass, over the same connection, while the sessions
 *   pane asks for it (`watch`), as this PC's does.
 */

/** How often the window measures its round trip to each connected host. */
export const PING_MS = 5_000

/** One running session on a host on another computer. */
export interface RemoteSessionRow {
  /** `<host id>:<session id>`: unique across every host, so it never meets this PC's ids. */
  key: string
  name: string
  /** What its agent says it is doing (`session_title`); absent until it says. */
  title?: string
  /** The agent it was started as; absent for none. */
  agent?: string
  /** The backend running it, by the host's id. */
  backend: string
  cwd: string
  state: UrgentState
}

export interface RemoteHostView {
  /** Where main's link to it stands; null until main has said. */
  connection: RemoteHostConnection | null
  /** Its running sessions, as last listed; kept while it is not connected. */
  sessions: readonly RemoteSessionRow[]
  /** How long the window's last `host:ping` there took to come back, in ms; null while not connected or not yet measured. */
  roundTripMs: number | null
  /** What each of its sessions is holding, by session id, from its own pass; empty while nobody is looking or it is not connected. */
  resources: ReadonlyMap<number, SessionResources>
}

export interface RemoteHostsStore {
  /** Every host main has said anything about, by id. The same object until something changes. */
  get(): Readonly<Record<string, RemoteHostView>>
  /** Calls `listener` on every change; the first subscriber starts listening to main. Returns the unsubscribe. */
  subscribe(listener: () => void): () => void
  /** The window's own connection to one host, connecting first when there is none (Settings > Computers & phones). */
  connection(id: string): Promise<HostConnection>
  /**
   * The user's Reconnect now for one host: main's link to it tries at once
   * (`remoteHosts:reconnect`), and so does the window's own link if it is
   * waiting. Asks the host nothing else, and sends nothing typed or asked
   * before the drop.
   */
  reconnect(id: string): void
  /**
   * Whether something in the window is looking at the processes and ports of
   * that host's sessions: it runs its pass only while it is told so, and again
   * by itself once it is back.
   */
  watch(id: string, on: boolean): void
}

export interface RemoteHostsDeps {
  /** The preload's bridge: `remoteHosts:*` and `hostLink:*` only. */
  bridge: Pick<DesktopBridge, 'invoke' | 'send' | 'on'>
  log: (line: string) => void
  /**
   * The window's own connection to one host: the one that host's bridge
   * holds (`hostBridges.ts`), so its sessions are listed over the link every
   * other call to it takes, never a second.
   */
  pageLink: (host: string) => RemoteLink
  /** The clock the round trip is measured and repeated on; the page's own by default. */
  now?: () => number
  setInterval?: (run: () => void, ms: number) => unknown
  clearInterval?: (timer: unknown) => void
  /** The clock the waits before connecting again run on; the page's own by default. */
  setTimeout?: (run: () => void, ms: number) => unknown
  clearTimeout?: (timer: unknown) => void
}

type RemoteLink = Pick<PageLink, 'connection' | 'onConnected' | 'onEnded'> & Partial<Pick<PageLink, 'reconnectNow'>>

/** The agent a host's row says its session was started as, for its agent tag. */
function agentOfRow(row: Pick<P.SessionRecord, 'agent'>): { agent: string } | null {
  const agent = row.agent
  return agent === null || agent === undefined || agent === '' ? null : { agent }
}

interface Host {
  link: RemoteLink
  /** Whether the window's connection is up or on its way. */
  live: boolean
  /** The wait before the window connects again, while there is one. */
  retry: unknown
  /** How long the next such wait is. */
  wait: number
  subscriptions: HostSubscription[]
  rows: readonly P.SessionRecord[]
  activity: ReadonlyMap<number, P.SessionActivity | null>
  /** The window's connection to it now; null between connections. */
  current: HostConnection | null
  roundTripMs: number | null
  resources: ReadonlyMap<number, SessionResources>
  pass: HostResources
  /** Whether `pass` was told somebody is looking. */
  watched: boolean
}

const NO_STATES: RemoteHostStates = {}
const NO_RESOURCES: ReadonlyMap<number, SessionResources> = new Map()

export function createRemoteHosts(deps: RemoteHostsDeps): RemoteHostsStore {
  const listeners = new Set<() => void>()
  const hosts = new Map<string, Host>()
  let states: RemoteHostStates = NO_STATES
  let view: Readonly<Record<string, RemoteHostView>> = {}
  let started = false
  /** The hosts somebody is looking at, connected or not. */
  const watching = new Set<string>()

  const makeLink = deps.pageLink
  const now = deps.now ?? (() => performance.now())
  const every = deps.setInterval ?? ((run: () => void, ms: number): unknown => setInterval(run, ms))
  const stopEvery = deps.clearInterval ?? ((timer: unknown): void => clearInterval(timer as ReturnType<typeof setInterval>))

  const later = deps.setTimeout ?? ((run: () => void, ms: number): unknown => setTimeout(run, ms))
  const cancel = deps.clearTimeout ?? ((timer: unknown): void => clearTimeout(timer as ReturnType<typeof setTimeout>))

  const stopWaiting = (host: Host): void => {
    if (host.retry === null) return
    cancel(host.retry)
    host.retry = null
  }

  /** The window's connection to `id`, unless it is up or on its way. */
  const connect = (id: string, host: Host): void => {
    stopWaiting(host)
    if (host.live) return
    host.live = true
    host.link.connection().catch((error: unknown) => {
      host.live = false
      deps.log(`host: the window could not connect to a remote host (${(error as Error).message})`)
      connectAgain(id, host)
    })
  }

  /** Connects again after the next wait, if main is still connected to that host by then. */
  const connectAgain = (id: string, host: Host): void => {
    if (host.live || host.retry !== null || states[id]?.state !== 'connected') return
    const wait = host.wait
    host.wait = nextReconnectWait(wait)
    host.retry = later(() => {
      host.retry = null
      connect(id, host)
    }, wait)
  }

  /** The host answered over the window's connection, so the next drop starts from the first wait. */
  const answered = (host: Host, connection: HostConnection): void => {
    if (host.current === connection) host.wait = RECONNECT_FIRST_MS
  }

  const render = (): void => {
    const next: Record<string, RemoteHostView> = {}
    for (const id of new Set([...Object.keys(states), ...hosts.keys()])) {
      const host = hosts.get(id)
      const activityOf = (session: number) => host?.activity.get(session)
      const pending = pendingSessions(host?.rows ?? [], activityOf)
      next[id] = {
        connection: states[id] ?? null,
        sessions: (host?.rows ?? [])
          .filter((row) => row.status === 'running')
          .map((row) => ({
            key: `${id}:${String(row.id)}`,
            name: row.label ?? row.name,
            ...(row.title == null ? {} : { title: row.title }),
            ...agentOfRow(row),
            backend: row.backend,
            cwd: row.cwd,
            state: agentState(activityOf(row.id), pending.has(row.id))
          })),
        roundTripMs: host?.roundTripMs ?? null,
        resources: host?.resources ?? NO_RESOURCES
      }
    }
    view = next
    for (const listener of listeners) listener()
  }

  const relist = async (id: string, host: Host, connection: HostConnection): Promise<void> => {
    try {
      const rows = await connection.request('session:list', null)
      if (hosts.get(id) !== host) return
      answered(host, connection)
      host.rows = rows
      render()
    } catch (error) {
      deps.log(`host: listing a remote host's sessions failed (${(error as Error).message})`)
    }
  }

  const hostFor = (id: string): Host => {
    const known = hosts.get(id)
    if (known !== undefined) return known
    const link = makeLink(id)
    // Filled in below: the pass reaches the host it belongs to.
    const host = {
      link,
      live: false,
      retry: null,
      wait: RECONNECT_FIRST_MS,
      subscriptions: [],
      rows: [],
      activity: new Map(),
      current: null,
      roundTripMs: null,
      resources: NO_RESOURCES,
      watched: false
    } as unknown as Host
    hosts.set(id, host)
    host.link.onConnected((connection) => {
      // Whoever asked for it: a wait has nothing left to do.
      host.live = true
      stopWaiting(host)
      host.current = connection
      measure(host, connection)
      for (const subscription of host.subscriptions) subscription.unsubscribe()
      const ignore = (): void => undefined
      const activity = (states: readonly P.SessionActivityState[]): void => {
        const known = new Set(host.rows.map((row) => row.id))
        host.activity = new Map(states.map((state) => [state.id, state.activity]))
        // A session the list has not got yet is listed again, and so is the list while it
        // holds a running session: the host moves the activity when an agent sets its
        // session's title, which only the list carries.
        const running = host.rows.some((row) => row.status === 'running')
        if (running || states.some((state) => !known.has(state.id))) void relist(id, host, connection)
        else render()
      }
      host.subscriptions = [
        connection.subscribe('session:activity', { snapshot: activity, event: activity, error: ignore }),
        connection.subscribe('session:exit', { event: () => void relist(id, host, connection), error: ignore })
      ]
      void relist(id, host, connection)
    })
    host.link.onEnded((end) => {
      host.live = false
      if (!end.planned) connectAgain(id, host)
    })
    // Its pass is asked only over the connection the window has, never one it opens.
    host.pass = createHostResources({
      link: {
        connection: () =>
          host.current !== null ? Promise.resolve(host.current) : Promise.reject(new Error('That host is not connected.')),
        current: () => host.current,
        onConnected: (listener) => link.onConnected(listener)
      },
      emit: (_channel, sets) => {
        host.resources = new Map(sets.map((set) => [set.id, set]))
        render()
      },
      log: deps.log
    })
    if (watching.has(id)) {
      host.watched = true
      host.pass.watch(true)
    }
    return host
  }

  /** Times `host:ping` there now and every `PING_MS` while `connection` lasts, one at a time. */
  const measure = (host: Host, connection: HostConnection): void => {
    let asking = false
    const ping = (): void => {
      if (asking || host.current !== connection) return
      asking = true
      const sent = now()
      connection.request('host:ping', null).then(
        () => {
          asking = false
          if (host.current !== connection) return
          answered(host, connection)
          host.roundTripMs = Math.max(0, Math.round(now() - sent))
          render()
        },
        () => {
          asking = false
        }
      )
    }
    const timer = every(ping, PING_MS)
    ping()
    void connection.ended.then(() => {
      stopEvery(timer)
      if (host.current !== connection) return
      host.current = null
      host.roundTripMs = null
      render()
    })
  }

  /** Connects the window to each host main says is connected and the window is not, and waits for no other. */
  const follow = (next: RemoteHostStates): void => {
    const before = states
    states = next
    for (const [id, host] of hosts) if (next[id]?.state !== 'connected') stopWaiting(host)
    for (const [id, state] of Object.entries(next)) {
      if (state.state !== 'connected') continue
      const host = hostFor(id)
      // Main says this of every host whenever one changes: a wait under way
      // is cut short only by main's own link coming back.
      if (host.retry !== null && before[id]?.state === 'connected') continue
      connect(id, host)
    }
    render()
  }

  const start = (): void => {
    if (started) return
    started = true
    deps.bridge.on('remoteHosts:changed', follow)
    void deps.bridge.invoke('remoteHosts:read').then(
      (read) => {
        // An event that came first is newer than this answer.
        if (states === NO_STATES) follow(read)
      },
      (error: unknown) => deps.log(`host: reading the remote hosts failed (${(error as Error).message})`)
    )
  }

  return {
    get: () => view,
    connection: (id) => hostFor(id).link.connection(),
    reconnect(id) {
      deps.bridge.invoke('remoteHosts:reconnect', { id }).catch((error: unknown) => {
        deps.log(`host: asking to reconnect to a remote host failed (${(error as Error).message})`)
      })
      const host = hosts.get(id)
      host?.link.reconnectNow?.()
      if (host === undefined || host.retry === null) return
      host.wait = RECONNECT_FIRST_MS
      connect(id, host)
    },
    watch(id, on) {
      if (on) watching.add(id)
      else watching.delete(id)
      const host = hosts.get(id)
      if (host === undefined || host.watched === on) return
      host.watched = on
      host.pass.watch(on)
    },
    subscribe(listener) {
      listeners.add(listener)
      start()
      return () => {
        listeners.delete(listener)
      }
    }
  }
}
