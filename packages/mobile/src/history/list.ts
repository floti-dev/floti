import type { HistorySearchScope } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { awayOf } from '../hosts/home'
import type { Clock } from '../runtime/ports'
import { Cell } from '../runtime/store'
import { type HostId, type HostRuntime, type HostState, RequestFailed, type Store, type Subscription } from '../runtime/types'
import { type PastSession, pastOf } from './past'

/**
 * How many sessions a host is asked for: a screenful, and more each time the
 * list's end is reached. An older one than the last of these is found by a search.
 */
export const STEPS = [20, 60, 200] as const

/** How long the user has stopped typing when a search is asked for. */
export const PAUSE = 300

type HistoryHost = Pick<HostRuntime, 'id' | 'state' | 'sessions' | 'request' | 'subscribe' | 'ahead'>

export interface HistoryView {
  /** What was searched for, or nothing for the whole list. */
  readonly search: string
  /** The newest first. */
  readonly sessions: readonly PastSession[]
  /** Not every host that is there has answered yet. */
  readonly loading: boolean
  /** Older ones are on their way. */
  readonly loadingMore: boolean
  /** The hosts that are there and could not say. */
  readonly failed: readonly HostId[]
  /** The hosts that are away, whose sessions are not in the list. */
  readonly away: readonly HostId[]
}

/** One question to one host, asked with a larger limit as the list goes on. */
interface Source {
  readonly host: HistoryHost
  readonly search: string
  readonly scope: HistorySearchScope | null
  step: number
  /** What it answered last, the newest first, or null until it has. */
  rows: readonly PastSession[] | null
  /** It has older ones than those, which a larger limit gives. */
  more: boolean
  failed: boolean
  /** Stands for the request that is out. */
  asking: object | null
  /** Older ones were asked for, and are not there yet. */
  growing: boolean
  /** What it answered may no longer be so. */
  stale: boolean
  /** The connection that ended before it answered: it is asked again on another. */
  lost: HostState | null
}

/** A host, followed while the list is open. */
interface Followed {
  readonly host: HistoryHost
  readonly stops: readonly (() => void)[]
  readonly changed: Subscription
  /** The connection its sources were asked on. */
  on: HostState | null
}

const key = (hostId: HostId, conversationId: string) => `${hostId}/${conversationId.toLowerCase()}`

/** The past sessions of every host that can be resumed, as one list, and a search over them. */
export class HistoryList {
  readonly #view = new Cell<HistoryView>({ search: '', sessions: [], loading: true, loadingMore: false, failed: [], away: [] })
  readonly #clock: Clock
  readonly #hosts: Store<readonly HistoryHost[]>
  #followed: Followed[] = []
  #search = ''
  /** The whole list, and what the search found. The first stays while there is a search. */
  #all: Source[] = []
  #found: Source[] = []
  #callOffSearch = () => {}
  #showing = true

  constructor(hosts: Store<readonly HistoryHost[]>, clock: Clock) {
    this.#hosts = hosts
    this.#clock = clock
  }

  get view(): Store<HistoryView> {
    return this.#view
  }

  /** Reads and follows every host. Answers how to stop. */
  open(): () => void {
    const stop = this.#hosts.subscribe(() => this.#follow())
    this.#follow()
    return () => {
      stop()
      this.#callOffSearch()
      for (const each of this.#followed) unfollow(each)
      this.#followed = []
      this.#all = []
      this.#found = []
    }
  }

  /** Whether the user is looking at it. Behind another page it asks for nothing. */
  show(showing: boolean): void {
    this.#showing = showing
    if (showing) this.#askStale()
  }

  /** Searches for `typed` once the typing pauses. */
  type(typed: string): void {
    const search = typed.trim()
    this.#callOffSearch()
    if (search === this.#search) return
    if (search === '') this.#searchFor('')
    else this.#callOffSearch = this.#clock.after(PAUSE, () => this.#searchFor(search))
  }

  /** The end of the list is near: asks the hosts whose older sessions come next. */
  more(): void {
    const { from, sources } = this.#cut()
    if (from === null) return
    for (const source of sources) {
      if (!source.more || source.asking || source.failed || oldestOf(source) < from) continue
      source.step += 1
      source.growing = true
      this.#ask(source)
    }
    this.#publish()
  }

  /** Asks the hosts again that could not say. */
  retry(): void {
    for (const source of this.#sources) if (source.failed && !source.asking) this.#ask(source)
    this.#publish()
  }

  get #sources(): Source[] {
    return this.#search === '' ? this.#all : this.#found
  }

  #searchFor(search: string): void {
    this.#search = search
    // An answer to what was searched for before belongs to a source that is gone.
    this.#found = search === '' ? [] : this.#followed.flatMap(({ host }) => this.#searching(host))
    this.#askStale()
    this.#publish()
  }

  /** What was said is one question, and what a session is called, where it ran and what the user typed the other. */
  #searching(host: HistoryHost): Source[] {
    return [sourceOf(host, this.#search, 'messages'), sourceOf(host, this.#search, 'prompts')]
  }

  #follow(): void {
    const hosts = this.#hosts.get()
    for (const each of this.#followed) if (!hosts.includes(each.host)) unfollow(each)
    this.#followed = hosts.map((host) => this.#followed.find((each) => each.host === host) ?? this.#begin(host))
    const isThere = ({ host }: Source) => hosts.includes(host)
    this.#all = this.#all.filter(isThere)
    this.#found = this.#found.filter(isThere)
    this.#askStale()
    this.#publish()
  }

  #begin(host: HistoryHost): Followed {
    this.#all.push(sourceOf(host, '', null))
    if (this.#search !== '') this.#found.push(...this.#searching(host))
    const followed: Followed = {
      host,
      on: onlineOf(host),
      stops: [
        host.state.subscribe(() => this.#moved(followed)),
        // One that is resumed anywhere leaves the list at once.
        host.sessions.subscribe(() => this.#publish())
      ],
      changed: host.subscribe('history:changed', null, { event: () => this.#changed(host) })
    }
    return followed
  }

  #moved(followed: Followed): void {
    const on = onlineOf(followed.host)
    // What it said on an earlier connection may have changed since.
    const isAnother = on !== null && on !== followed.on
    followed.on = on ?? followed.on
    if (isAnother) this.#changed(followed.host)
    else this.#publish()
  }

  #changed(host: HistoryHost): void {
    for (const source of [...this.#all, ...this.#found]) if (source.host === host) source.stale = true
    this.#askStale()
    this.#publish()
  }

  /** Asks each source that is shown and not up to date, one request at a time. */
  #askStale(): void {
    if (!this.#showing) return
    for (const source of this.#sources) if (source.stale && !source.asking && source.lost !== source.host.state.get()) this.#ask(source)
  }

  #ask(source: Source): void {
    const { host, search, scope, step } = source
    const on = onlineOf(host)
    if (!on) return
    const asking = {}
    source.asking = asking
    source.stale = false
    source.failed = false
    // The running ones are among those it answers, and are not shown.
    const limit = (STEPS[step] ?? 0) + host.sessions.get().list.length
    host
      .request('history:sessions', {
        search: search || null,
        scope,
        project: null,
        resumableOnly: true,
        topLevel: true,
        limit
      })
      .then(
        ({ sessions, total }) => {
          if (source.asking !== asking) return
          source.asking = null
          source.growing = false
          source.lost = null
          const ahead = host.ahead()
          source.rows = sessions.map((session) => pastOf(session, host.id, ahead))
          source.more = total > sessions.length && step < STEPS.length - 1
        },
        (error: unknown) => {
          if (source.asking !== asking) return
          source.asking = null
          if (error instanceof RequestFailed && error.kind === 'offline') {
            source.stale = true
            source.lost = on
            return
          }
          source.growing = false
          source.failed = true
        }
      )
      .then(() => {
        this.#askStale()
        this.#publish()
      })
  }

  /**
   * The sources that are shown, and the time down to which each of them has
   * said all it has: what one has from before it may have others of another
   * host between. Null where nothing is left to ask for.
   */
  #cut(): { from: number | null; sources: Source[] } {
    const sources = this.#sources.filter(({ host }) => awayOf(host.state.get()) === null)
    const oldest = sources.filter(({ more, failed }) => more && !failed).map(oldestOf)
    return { from: oldest.length > 0 ? Math.max(...oldest) : null, sources }
  }

  #publish(): void {
    const { from, sources } = this.#cut()
    const running = new Set(
      this.#followed.flatMap(({ host }) =>
        host.sessions.get().list.flatMap(({ conversationId }) => (conversationId ? [key(host.id, conversationId)] : []))
      )
    )
    const sessions = new Map<string, PastSession>()
    for (const session of sources.flatMap(({ rows }) => rows ?? [])) {
      const id = key(session.hostId, session.conversationId)
      if (running.has(id) || (from !== null && session.at < from)) continue
      // What was said comes first, and has the line it was found by.
      if (!sessions.has(id)) sessions.set(id, session)
    }
    const hostsOf = (some: readonly Source[]) => [...new Set(some.map(({ host }) => host.id))]
    this.#view.set({
      search: this.#search,
      sessions: [...sessions.values()].sort((a, b) => b.at - a.at),
      loading: sources.some(({ rows, failed }) => rows === null && !failed),
      loadingMore: sources.some(({ growing }) => growing),
      failed: hostsOf(sources.filter(({ failed }) => failed)),
      away: hostsOf(this.#sources.filter(({ host }) => awayOf(host.state.get()) !== null))
    })
  }
}

function sourceOf(host: HistoryHost, search: string, scope: HistorySearchScope | null): Source {
  return { host, search, scope, step: 0, rows: null, more: false, failed: false, asking: null, growing: false, stale: true, lost: null }
}

/** The connection `host` is on, or null while it has none. */
function onlineOf({ state }: HistoryHost): HostState | null {
  const now = state.get()
  return now.state === 'online' ? now : null
}

/** When the last of its rows is from, or no time at all where it has none. */
const oldestOf = ({ rows }: Source) => rows?.at(-1)?.at ?? Number.NEGATIVE_INFINITY

function unfollow({ stops, changed }: Followed): void {
  for (const stop of stops) stop()
  changed.unsubscribe()
}
