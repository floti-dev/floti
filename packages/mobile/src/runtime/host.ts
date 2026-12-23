import type {
  LiveSession,
  SessionActivityState,
  SessionRecord,
  SessionsOverview
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Channels } from './channels'
import { Connector, type Phone } from './connection'
import type { KnownHost, Ports, SavedHost } from './ports'
import { waitAfter } from './retries'
import { clockAhead, sessionsOf } from './sessions'
import { Cell } from './store'
import {
  type ChannelListener,
  type EventChannel,
  type Host,
  type HostFacts,
  type HostRuntime,
  type HostSessions,
  type HostState,
  type KeyFailure,
  type KeyOf,
  RequestFailed,
  type RequestChannel,
  type RequestOf,
  type ResponseOf,
  type Store,
  type Stream,
  type StreamChannel,
  type StreamListener,
  type StreamParamsOf,
  type Subscription
} from './types'

const NO_SESSIONS: HostSessions = { list: [], asOf: null }

/** One host, connected and followed while the app is open. */
export class OneHost implements HostRuntime {
  readonly id: string
  readonly host: Cell<Host>
  readonly facts: Cell<HostFacts | null>
  readonly sessions: Cell<HostSessions>
  readonly #ports: Ports
  readonly #channels = new Channels()
  readonly #connector: Connector
  #known: KnownHost | null
  /** What the host said, each null until it has, on this connection. */
  #records: SessionRecord[] | null = null
  #activity: SessionActivityState[] | null = null
  #live: LiveSession[] | null = null
  #ahead = 0
  /** A list is being asked for, and whether another is wanted after it. */
  #listing: 'no' | 'once' | 'again' = 'no'
  /** The last list asked for on this connection was given, and how many in a row were not. */
  #listed = false
  #failures = 0
  #callOffList = () => {}
  #followed: Subscription[] = []
  /** What the cache holds, as it was written. */
  #cached: string | null = null
  #stopped = false

  constructor(
    ports: Ports,
    saved: SavedHost,
    sessions: HostSessions | null,
    phone: Phone,
    private readonly owner: {
      readonly isTrial: () => boolean
      readonly learned: (saved: SavedHost) => void
    }
  ) {
    this.#ports = ports
    this.id = saved.host.id
    this.host = new Cell(saved.host)
    this.#known = saved.known
    this.facts = new Cell(saved.known?.facts ?? null)
    this.sessions = new Cell(sessions ?? NO_SESSIONS)
    this.#connector = new Connector({
      clock: ports.clock,
      dial: ports.dial,
      addKey: ports.addKey,
      phone,
      target: () => ({ host: this.host.get(), known: this.#known }),
      trial: owner.isTrial,
      learned: (known) => {
        this.#known = known
        this.facts.set(known.facts)
        this.owner.learned(this.saved)
      },
      carry: (link) => {
        this.#forget()
        // Followed afresh on each connection: a channel that was refused, or
        // whose listener threw, is not carried to the next.
        for (const each of this.#followed) each.unsubscribe()
        this.#followed = []
        this.#channels.carryOver(link)
        if (!link) return this.#save()
        this.#followSessions()
        this.#list()
      }
    })
  }

  get state(): Store<HostState> {
    return this.#connector.state
  }

  get saved(): SavedHost {
    return { host: this.host.get(), known: this.#known }
  }

  start(): void {
    this.#connector.start()
  }

  retry(): void {
    this.#connector.retry()
  }

  letIn(password: string): Promise<KeyFailure | null> {
    return this.#connector.letIn(password)
  }

  phoneChanged(phone: Phone): void {
    this.#connector.phoneChanged(phone)
    // The app may be ended while it is behind, without being told.
    if (!phone.inFront) this.#save()
  }

  change(host: Host): void {
    const before = this.host.get().address
    this.host.set(host)
    const { address } = host
    const moved = before.host !== address.host || before.port !== address.port || before.user !== address.user
    if (moved) this.#connector.startOver()
  }

  /** Ends it for good, and writes nothing more of it. */
  stop(): void {
    this.#stopped = true
    this.#callOffList()
    this.#connector.stop()
  }

  async request<C extends RequestChannel>(channel: C, payload: RequestOf<C>): Promise<ResponseOf<C>> {
    const { link } = this.#connector
    if (!link) throw new RequestFailed('offline', null, 'the host is not connected')
    return (await link.request(channel, payload)) as ResponseOf<C>
  }

  subscribe<C extends EventChannel>(channel: C, key: KeyOf<C>, listener: ChannelListener<C>): Subscription {
    return this.#channels.follow(channel, key, listener as ChannelListener<EventChannel>)
  }

  openStream<C extends StreamChannel>(channel: C, params: StreamParamsOf<C>, listener: StreamListener): Stream {
    return this.#channels.read(channel, params, listener)
  }

  /** Follows what the list is made of. */
  #followSessions(): void {
    const active = (activity: SessionActivityState[]) => {
      this.#activity = activity
      // A session's title and its children change with what it does.
      this.#list()
      this.#publish()
    }
    const overview = (read: SessionsOverview, fresh: boolean) => {
      this.#ahead = clockAhead(this.#ahead, read, this.#ports.clock.now(), fresh)
      this.#live = read.sessions
      // It is all that is told of a session's new name.
      if (fresh) this.#list()
      this.#publish()
    }
    this.#followed = [
      this.subscribe('session:activity', null, { snapshot: active, event: active, refused: () => active([]) }),
      this.subscribe('sessions:overview', null, {
        snapshot: (read) => overview(read, false),
        event: (read) => overview(read, true),
        refused: () => {
          this.#live = []
          this.#publish()
        }
      }),
      this.subscribe('session:exit', null, { event: () => this.#list(), missed: () => this.#list() })
    ]
  }

  /** Asks for the list, once more after the answer when it is wanted meanwhile. */
  #list(): void {
    const { link } = this.#connector
    if (!link) return
    if (this.#listing !== 'no') {
      this.#listing = 'again'
      return
    }
    this.#listing = 'once'
    this.#callOffList()
    const done = (records: SessionRecord[] | null) => {
      if (this.#connector.link !== link) return
      const again = this.#listing === 'again'
      this.#listing = 'no'
      this.#listed = records !== null
      if (records) {
        this.#records = records
        this.#failures = 0
      }
      this.#publish()
      if (!records) this.#callOffList = this.#ports.clock.after(waitAfter(++this.#failures), () => this.#list())
      else if (again) this.#list()
    }
    this.request('session:list', null).then(done, (error: unknown) => {
      if (!(error instanceof RequestFailed && error.kind === 'offline')) this.#ports.log('listing sessions', error)
      done(null)
    })
  }

  /** What an earlier connection was told, which this one says again. */
  #forget(): void {
    this.#callOffList()
    this.#records = null
    this.#activity = null
    this.#live = null
    this.#listing = 'no'
    this.#listed = false
    this.#failures = 0
    // What is shown was so for as long as that connection was good.
    const { list, asOf, current } = this.sessions.get()
    if (current) this.sessions.set({ list, asOf: Math.max(asOf ?? 0, this.#connector.goodAt), current: false })
  }

  #publish(): void {
    if (!this.#records || !this.#activity || !this.#live) return
    const list = sessionsOf(this.#records, this.#activity, this.#live, this.#ahead)
    const shown = this.sessions.get()
    const current = this.#listed
    const first = this.#cached === null
    if ((shown.current ?? false) !== current || JSON.stringify(shown.list) !== JSON.stringify(list)) {
      const asOf = current || shown.current ? this.#ports.clock.now() : shown.asOf
      this.sessions.set({ list, asOf, current })
    }
    if (first) this.#save()
  }

  #save(): void {
    const { list, asOf } = this.sessions.get()
    if (asOf === null || this.#stopped || this.owner.isTrial()) return
    // What a session waits on is its conversation's, and is not written down.
    const kept: HostSessions = { list: list.map((session) => ({ ...session, detail: null, prompt: undefined })), asOf }
    const text = JSON.stringify(kept)
    if (text === this.#cached) return
    this.#cached = text
    this.#ports.cache.save(this.id, kept).catch((error: unknown) => {
      this.#ports.log('saving a session list', error)
    })
  }
}
