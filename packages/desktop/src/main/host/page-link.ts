import { LOCAL_HOST_KEY } from '@floti/core/types'
import type { EventPayload, HostLinkOpened, RefusedVersions } from '../../shared/ipc'
import type { PageBridge } from './launcher'

/**
 * Each desktop page's own connection to the local host, while sessions run there.
 *
 * A desktop page that reaches a host feature does so over a protocol connection
 * of its own: main starts a `floti bridge` for it and pipes its frames both
 * ways over `hostLink:*`, reading none of them. The device key and the Noise
 * session stay in the bridge, so no window holds a key, and main logs no
 * frame.
 *
 * - Only the desktop's own pages may open one, checked by web-contents id: never a
 *   plugin frame, an artifact frame or a page in the Browser tab.
 * - A page's connection is answered only after main's own link has connected,
 *   so the host key it pinned and the settings main writes come first.
 * - For a remote host whose key is already pinned, main has a bridge started
 *   beside its own (`prepare`), and the next page to open takes that one, so
 *   it waits for one login rather than two in a row. No page knows of a bridge
 *   until it takes it: one main's failed try ends, or that fails by itself, is
 *   heard of nowhere. One taken that then fails, or says nothing for
 *   `PREPARED_ANSWER_MS`, before the host's first byte is replaced once by a
 *   new one, given again what the page has sent.
 * - A page has one connection at a time: opening again ends the last one, and
 *   a page that navigates, reloads or closes has its bridge ended.
 * - At quit every bridge is ended before main's link stops the host.
 * - A bridge that ends by itself tells the page whether main's link ended the
 *   host on purpose (Stop host, or a quit), and whether the desktop starts a new host
 *   in place of this one, so a page tells a crash from a stop and says what
 *   comes next.
 * - When main's link finds its host no longer answering (`drop`), every
 *   bridge is ended and each page told at once, as if it had ended by itself,
 *   rather than when a transport that went dead notices, which can take
 *   minutes.
 * - A bridge let go of before the host's first byte may still be logging in,
 *   when it does not read its input: it is ended with its processes, where it
 *   can be, so no ssh is left waiting on a login nobody wants.
 */

/** How long a bridge started ahead waits for a page once main has connected: less than a host waits for a `hello` (10 s). */
export const PREPARED_KEEP_MS = 5_000

/** How long a page waits for the first byte over a bridge started ahead, before a new one takes its place. */
export const PREPARED_ANSWER_MS = 5_000

/** A desktop page, as much of its web contents as this needs. */
export interface FlotiPage {
  readonly id: number
  send<K extends 'hostLink:data' | 'hostLink:ended'>(channel: K, payload: EventPayload<K>): void
  /** Calls `listener` each time the page navigates away, reloads or closes. */
  onGone(listener: () => void): void
}

export interface PageLinksDeps {
  /** The desktop's version, for the page's `hello`. */
  appVersion: string
  /** The computer's name, for the page's `hello`, as main's gives it. */
  deviceName?: string
  /** What the log calls the host: the local host when absent. */
  name?: string
  /** Whether a web contents is one of the desktop's own pages. */
  isFlotiPage: (id: number) => boolean
  /** Settles once main's own link has connected; rejects with the sentence saying why it could not. */
  ready: () => Promise<unknown>
  /** Whether main's link ended the host on purpose, and whether the desktop starts a new one if it is gone. */
  howEnded: () => { planned: boolean; restarts: boolean; restarting?: boolean }
  /** Starts a bridge whose host bytes go to `data`. */
  openBridge: (data: (bytes: Uint8Array) => void) => PageBridge
  /**
   * The number the next connection is opened under. Every host's page links
   * share one counter, so a number names one connection whichever host it
   * reaches; each counts from 1 on its own when absent.
   */
  nextConnection?: () => number
  log: (line: string) => void
  /** The clock a bridge started ahead is bounded by; the process's own when absent. */
  setTimeout?: (run: () => void, ms: number) => unknown
  clearTimeout?: (timer: unknown) => void
  /** The clock, in ms, how long each page waited for the host is logged by; not logged when absent. */
  now?: () => number
}

export interface PageLinks {
  /** Opens `page`'s connection, ending any it had. Throws for a page that is not the desktop's. */
  open(page: FlotiPage): Promise<HostLinkOpened>
  /**
   * Starts a bridge now, before any page asks, for the next page to open.
   * One started before and not taken yet is ended.
   */
  prepare(): void
  /** Main's link has connected: a bridge started ahead that no page takes within `PREPARED_KEEP_MS` is ended. */
  prepared(): void
  /** Ends a bridge started ahead that no page has taken, saying nothing to any page. */
  discard(): void
  /** A page's bytes for its bridge; anything not from the page that opened `connection` is dropped. */
  send(pageId: number, connection: number, bytes: Uint8Array): void
  /** The page closed `connection`. */
  close(pageId: number, connection: number): void
  /**
   * Main's link found the host no longer answering: ends every bridge, with
   * its processes where it has `kill`, and tells each page at once that its
   * connection ended with `why`, as a bridge that ended by itself does. Pages
   * may open again after it.
   */
  drop(why: string): void
  /** Ends every bridge and resolves once each has exited. Nothing opens after it. */
  stop(): Promise<void>
}

interface Open {
  page: FlotiPage
  bridge: PageBridge
  /** Whether the host has sent anything over `bridge`. */
  answered: boolean
  /** Over a bridge started ahead, until the host answers or it is replaced: what the page has sent, for the one in its place. */
  replay: Uint8Array[] | null
  /** What a silent bridge started ahead is replaced by. */
  timer: unknown
  openedAt: number
}

/** A bridge started before any page asked. */
interface Ahead {
  bridge: PageBridge
  /** Where the host's bytes go once a page has taken it. */
  heard: (bytes: Uint8Array) => void
  timer: unknown
}

export const FOREIGN_PAGE = 'Only Floti’s own pages may connect to the local host.'

export function createPageLinks(deps: PageLinksDeps): PageLinks {
  const open = new Map<number, Open>()
  /** The connection each page has now, and the one it is opening, by page id. */
  const byPage = new Map<number, number>()
  const watched = new Set<number>()
  let next = 1
  const nextConnection = deps.nextConnection ?? (() => next++)
  let stopped = false
  let ahead: Ahead | null = null
  /** The bridges ended with their processes that have not exited yet. */
  const leaving = new Set<PageBridge>()
  const setTimer = deps.setTimeout ?? ((run: () => void, ms: number): unknown => setTimeout(run, ms))
  const clearTimer = deps.clearTimeout ?? ((timer: unknown): void => clearTimeout(timer as NodeJS.Timeout))

  /** Ends `bridge` with every process it started, where it can be; by its input otherwise. */
  const kill = (bridge: PageBridge): void => {
    if (bridge.kill === undefined) {
      bridge.end()
      return
    }
    leaving.add(bridge)
    void bridge.ended.then(() => leaving.delete(bridge))
    bridge.kill()
  }

  /** Lets go of `entry`'s bridge: by its input once the host has answered over it, at once before that. */
  const letGo = (entry: Open): void => {
    clearTimer(entry.timer)
    if (entry.answered) entry.bridge.end()
    else kill(entry.bridge)
  }

  const discard = (): void => {
    const made = ahead
    if (made === null) return
    ahead = null
    clearTimer(made.timer)
    kill(made.bridge)
  }

  const end = (connection: number): void => {
    const entry = open.get(connection)
    if (entry === undefined) return
    open.delete(connection)
    if (byPage.get(entry.page.id) === connection) byPage.delete(entry.page.id)
    letGo(entry)
  }

  /** `connection`'s bridge ended without the page closing it: the page is told how. */
  const ended = (connection: number, why: string | null): void => {
    const entry = open.get(connection)
    if (entry === undefined) return
    open.delete(connection)
    clearTimer(entry.timer)
    if (byPage.get(entry.page.id) === connection) byPage.delete(entry.page.id)
    if (why !== null) deps.log(`host: a page’s connection to ${deps.name ?? 'the local host'} ended`)
    entry.page.send('hostLink:ended', { connection, why, ...deps.howEnded() })
  }

  /** The host's bytes over `bridge`, for the page while it is the connection's bridge. */
  const heard = (connection: number, bridge: PageBridge, bytes: Uint8Array): void => {
    const entry = open.get(connection)
    if (entry === undefined || entry.bridge !== bridge) return
    if (!entry.answered) {
      entry.answered = true
      entry.replay = null
      clearTimer(entry.timer)
      if (deps.now !== undefined) {
        const waited = Math.round(deps.now() - entry.openedAt)
        deps.log(`host: ${deps.name ?? 'the local host'} answered a page ${waited} ms after it connected`)
      }
    }
    entry.page.send('hostLink:data', { connection, bytes })
  }

  /** Hears `connection`'s bridge end by itself. */
  const watch = (connection: number, bridge: PageBridge): void => {
    void bridge.ended.then((why) => {
      const entry = open.get(connection)
      if (entry === undefined || entry.bridge !== bridge) return
      if (entry.replay === null) ended(connection, why)
      else replace(connection, entry, why)
    })
  }

  const startBridge = (connection: number): PageBridge => {
    const bridge: PageBridge = deps.openBridge((bytes) => heard(connection, bridge, bytes))
    return bridge
  }

  /**
   * The bridge started ahead that `entry` took ended (`why`), or said nothing
   * for too long, before the host answered: a new one takes its place, unless
   * main's link has gone meanwhile.
   */
  const replace = (connection: number, entry: Open, why: string | null): void => {
    clearTimer(entry.timer)
    const last = entry.bridge
    void deps.ready().then(
      () => {
        if (open.get(connection) !== entry || entry.bridge !== last || entry.replay === null) return
        const sent = entry.replay
        entry.replay = null
        entry.bridge = startBridge(connection)
        watch(connection, entry.bridge)
        for (const bytes of sent) entry.bridge.write(bytes)
        kill(last)
      },
      () => {
        if (open.get(connection) !== entry) return
        ended(connection, why)
        kill(last)
      }
    )
  }

  const pageGone = (pageId: number): void => {
    const connection = byPage.get(pageId)
    // A newer open for this page waits on `ready`; it is ended when it gets there.
    byPage.delete(pageId)
    if (connection !== undefined) end(connection)
  }

  return {
    async open(page) {
      if (!deps.isFlotiPage(page.id)) throw new Error(FOREIGN_PAGE)
      if (!watched.has(page.id)) {
        watched.add(page.id)
        page.onGone(() => pageGone(page.id))
      }
      const last = byPage.get(page.id)
      if (last !== undefined) end(last)
      const connection = nextConnection()
      byPage.set(page.id, connection)
      try {
        await deps.ready()
      } catch (error) {
        if (byPage.get(page.id) === connection) byPage.delete(page.id)
        // A refused hello keeps the versions it named (`LocalHostRefusedError`).
        const refused = (error as { refused?: RefusedVersions }).refused
        return { unreachable: (error as Error).message, ...(refused !== undefined ? { refused } : {}) }
      }
      if (stopped) return { unreachable: 'Floti is quitting.' }
      // The page went, or opened again, while main's link connected.
      if (byPage.get(page.id) !== connection) {
        return { unreachable: 'The page that asked for this connection has gone.' }
      }
      const made = ahead
      ahead = null
      if (made !== null) clearTimer(made.timer)
      const bridge = made?.bridge ?? startBridge(connection)
      const entry: Open = {
        page,
        bridge,
        answered: false,
        replay: made === null ? null : [],
        timer: null,
        openedAt: deps.now?.() ?? 0
      }
      open.set(connection, entry)
      if (made !== null) {
        made.heard = (bytes) => heard(connection, bridge, bytes)
        entry.timer = setTimer(() => {
          if (open.get(connection) === entry && entry.replay !== null) replace(connection, entry, null)
        }, PREPARED_ANSWER_MS)
      }
      watch(connection, bridge)
      return {
        connection,
        appVersion: deps.appVersion,
        ...(deps.deviceName !== undefined ? { deviceName: deps.deviceName } : {})
      }
    },

    prepare() {
      if (stopped) return
      discard()
      // A host says nothing before a page's hello but that it waited too long
      // for one: a bridge that speaks, or ends, before a page has it is no use.
      const made: Ahead = { bridge: deps.openBridge((bytes) => made.heard(bytes)), heard: () => drop(), timer: null }
      const drop = (): void => {
        if (ahead === made) discard()
      }
      ahead = made
      void made.bridge.ended.then(drop)
    },

    prepared() {
      const made = ahead
      if (made === null) return
      made.timer = setTimer(() => {
        if (ahead === made) discard()
      }, PREPARED_KEEP_MS)
    },

    discard,

    send(pageId, connection, bytes) {
      const entry = open.get(connection)
      if (entry === undefined || entry.page.id !== pageId) return
      entry.replay?.push(bytes)
      entry.bridge.write(bytes)
    },

    close(pageId, connection) {
      const entry = open.get(connection)
      if (entry === undefined || entry.page.id !== pageId) return
      end(connection)
    },

    drop(why) {
      discard()
      for (const [connection, entry] of [...open]) {
        ended(connection, why)
        // A dead transport would wait out its socket for minutes; its processes end now.
        kill(entry.bridge)
      }
    },

    async stop() {
      stopped = true
      const entries = [...open.values()]
      open.clear()
      byPage.clear()
      discard()
      for (const entry of entries) letGo(entry)
      const bridges = [...entries.map((entry) => entry.bridge), ...leaving]
      await Promise.all(bridges.map((bridge) => bridge.ended))
    }
  }
}

/**
 * Every desktop page's connections: to this PC's host, and to each host on
 * another computer, named by its id in `hostLink:open`. Bytes and closes
 * carry the connection's number, which every host's page links take from one
 * counter, so each goes to the one link that opened it.
 */
export interface HostPageLinks {
  /** Opens `page`'s connection to `host`: this PC's when null or `local`. */
  open(page: FlotiPage, host: string | null): Promise<HostLinkOpened>
  send(pageId: number, connection: number, bytes: Uint8Array): void
  close(pageId: number, connection: number): void
  /** Ends this PC's host's page bridges; each remote host's are its link's. */
  stop(): Promise<void>
}

export function routePageLinks(
  local: PageLinks,
  remote: { pageLinks(id: string): PageLinks | null; allPageLinks(): readonly PageLinks[] } | null
): HostPageLinks {
  const everyLink = (): readonly PageLinks[] => [local, ...(remote?.allPageLinks() ?? [])]
  return {
    open(page, host) {
      if (host === null || host === LOCAL_HOST_KEY) return local.open(page)
      const links = remote?.pageLinks(host) ?? null
      if (links === null) return Promise.resolve({ unreachable: 'This PC has no such host.' })
      return links.open(page)
    },
    send(pageId, connection, bytes) {
      for (const links of everyLink()) links.send(pageId, connection, bytes)
    },
    close(pageId, connection) {
      for (const links of everyLink()) links.close(pageId, connection)
    },
    stop: () => local.stop()
  }
}
