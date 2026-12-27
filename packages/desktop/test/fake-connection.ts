import type {
  HostConnection,
  HostStream,
  HostSubscription,
  KeyOf,
  StreamHandlers,
  SubscriptionHandlers
} from '../src/shared/host/client'
import type { BackendDescriptor, Capability, EventChannels, RequestChannels, StreamChannels, TerminalState } from '../src/shared/host/protocol'

/**
 * A protocol client with no host behind it, for the adapters that sit on one:
 * each request is recorded and answered by what the test said, each
 * subscription's handlers are kept for the test to push to, and each stream
 * records what was written to it and takes what the test sends.
 */

type Answer = (payload: unknown) => unknown

export interface SentRequest {
  channel: string
  payload: unknown
}

export class FakeStream implements HostStream {
  readonly written: Uint8Array[] = []
  closed = false
  constructor(
    readonly id: number,
    readonly channel: string,
    readonly params: unknown,
    readonly handlers: StreamHandlers
  ) {}

  write(bytes: Uint8Array): boolean {
    if (this.closed) return false
    this.written.push(bytes)
    return true
  }

  /** How much the client has said it consumed of what the host sent. */
  consumedBytes = 0

  consumed(bytes: number): void {
    this.consumedBytes += bytes
  }

  /** Nothing waits on credit here: every write is taken at once. */
  queued(): number {
    return 0
  }

  close(): void {
    this.closed = true
  }

  /** What was written, as text. */
  text(): string {
    return this.written.map((bytes) => new TextDecoder().decode(bytes)).join('')
  }

  /** Bytes from the host. */
  send(bytes: Uint8Array | string): void {
    this.handlers.data(typeof bytes === 'string' ? new TextEncoder().encode(bytes) : bytes)
  }

  /** The host saying where a followed terminal stands. */
  state(state: Partial<TerminalState> & { cols: number; rows: number }): void {
    this.handlers.state?.({ stream: this.id, position: { run: '1', offset: 0 }, answers: true, ...state })
  }

  /** The host closes it: with a reason when it did not end normally, such as a refused open. */
  end(reason: string | null = null): void {
    if (this.closed) return
    this.closed = true
    this.handlers.close?.(reason, false)
  }

  /** The connection it was on ended. */
  endWithConnection(why: string): void {
    if (this.closed) return
    this.closed = true
    this.handlers.close?.(why, true)
  }
}

export class FakeConnection {
  readonly welcome: {
    protocol: { major: number; minor: number }
    hostVersion: string
    capabilities: Capability[]
    /** The host's backends, in its order; none unless a test names them. */
    backends: BackendDescriptor[]
  }

  /** A connection whose host accepted `capabilities`, on protocol `protocol`. */
  constructor(capabilities: Capability[] = ['terminal'], protocol = { major: 0, minor: 0 }) {
    this.welcome = { protocol, hostVersion: 'test', capabilities, backends: [] }
    // Asked for with every session's stream.
    this.answer('session:size', () => ({ cols: 100, rows: 30 }))
  }

  readonly sent: SentRequest[] = []
  readonly streams: FakeStream[] = []
  readonly subscriptions = new Map<string, SubscriptionHandlers<keyof EventChannels>>()
  /** What each channel was last subscribed on, for a keyed one. */
  readonly keys = new Map<string, unknown>()
  private readonly answers = new Map<string, Answer>()
  private nextStream = 1
  private endWith: (sentence: string) => void = () => undefined
  readonly ended = new Promise<string>((resolve) => {
    this.endWith = resolve
  })
  closed = false

  /** How `channel` is answered from now on. A throw is the host's error reply. */
  answer<C extends keyof RequestChannels>(
    channel: C,
    answer: (payload: RequestChannels[C]['request']) => RequestChannels[C]['response']
  ): this {
    this.answers.set(channel, answer as Answer)
    return this
  }

  request<C extends keyof RequestChannels>(
    channel: C,
    payload: RequestChannels[C]['request']
  ): Promise<RequestChannels[C]['response']> {
    this.sent.push({ channel, payload })
    const answer = this.answers.get(channel)
    if (answer === undefined) return Promise.resolve(null as RequestChannels[C]['response'])
    return new Promise((resolve) => resolve(answer(payload) as RequestChannels[C]['response']))
  }

  /** The payloads sent on `channel`, in order. */
  payloads(channel: string): unknown[] {
    return this.sent.filter((request) => request.channel === channel).map((request) => request.payload)
  }

  subscribe<C extends keyof EventChannels>(channel: C, handlers: SubscriptionHandlers<C>, ...key: KeyOf<C>): HostSubscription {
    this.keys.set(channel, key[0])
    this.subscriptions.set(channel, handlers as unknown as SubscriptionHandlers<keyof EventChannels>)
    return {
      unsubscribe: () => {
        if (this.subscriptions.get(channel) === (handlers as unknown)) this.subscriptions.delete(channel)
      }
    }
  }

  /** An event on `channel`, to whatever subscribed. */
  push<C extends keyof EventChannels>(channel: C, event: EventChannels[C]['event']): void {
    const handlers = this.subscriptions.get(channel) as SubscriptionHandlers<C> | undefined
    handlers?.event(event)
  }

  snapshot<C extends keyof EventChannels>(channel: C, state: EventChannels[C]['snapshot']): void {
    const handlers = this.subscriptions.get(channel) as SubscriptionHandlers<C> | undefined
    handlers?.snapshot?.(state)
  }

  openStream<C extends keyof StreamChannels>(
    channel: C,
    params: StreamChannels[C]['open'],
    handlers: StreamHandlers
  ): HostStream {
    const stream = new FakeStream(this.nextStream++, channel, params, handlers)
    this.streams.push(stream)
    return stream
  }

  /** The streams opened on `channel` for `id`, oldest first. */
  streamsFor(channel: string, id: number): FakeStream[] {
    return this.streams.filter((stream) => stream.channel === channel && (stream.params as { id: number }).id === id)
  }

  /** The connection ends: every stream still open closes with it, as the real client's do. */
  close(): void {
    if (this.closed) return
    this.closed = true
    const why = 'The connection to the host was closed.'
    for (const stream of this.streams) stream.endWithConnection(why)
    this.endWith(why)
  }

  asConnection(): HostConnection {
    return this as unknown as HostConnection
  }
}

/** How the host's side of a connection ended, as a page's link says (`renderer/src/app/host/link.ts`). */
export interface FakeHostEnd {
  planned: boolean
  restarts: boolean
  restarting?: boolean
}

/**
 * A page's link that connects to `first`, then to each connection the test
 * hands it, as a page reconnects after its connection ended.
 */
export function reconnectingReach(first: FakeConnection): {
  connection(): Promise<HostConnection>
  onConnected(listener: (connection: HostConnection) => void): void
  onEnded(listener: (end: FakeHostEnd) => void): void
  /** The host's side ends the connection there is now, as main says it did. */
  lose(end: FakeHostEnd): void
  reconnect(next: FakeConnection): Promise<void>
} {
  const listeners: Array<(connection: HostConnection) => void> = []
  const endListeners: Array<(end: FakeHostEnd) => void> = []
  let current = first
  let attempt: Promise<HostConnection> | null = null
  const reach = {
    connection(): Promise<HostConnection> {
      attempt ??= Promise.resolve().then(() => {
        for (const listener of listeners) listener(current.asConnection())
        return current.asConnection()
      })
      return attempt
    },
    onConnected(listener: (connection: HostConnection) => void) {
      listeners.push(listener)
    },
    onEnded(listener: (end: FakeHostEnd) => void) {
      endListeners.push(listener)
    },
    lose(end: FakeHostEnd) {
      current.close()
      for (const listener of endListeners) listener(end)
    },
    async reconnect(next: FakeConnection) {
      current.close()
      current = next
      attempt = null
      await reach.connection()
    }
  }
  return reach
}

/**
 * A page's link already connected to `connection`, or failing with `failure`,
 * for the window's host adapters. Nothing in it reaches Node, so the window's
 * tests use it too.
 */
export function fakeReach(
  connection: FakeConnection | null,
  failure = 'No host.'
): {
  connection(): Promise<HostConnection>
  onConnected(listener: (connection: HostConnection) => void): void
  onEnded(listener: (end: FakeHostEnd) => void): void
  connect(): Promise<void>
} {
  const listeners: Array<(connection: HostConnection) => void> = []
  let attempt: Promise<HostConnection> | null = null
  const reach = {
    connection(): Promise<HostConnection> {
      if (connection === null) return Promise.reject(new Error(failure))
      attempt ??= Promise.resolve().then(() => {
        for (const listener of listeners) listener(connection.asConnection())
        return connection.asConnection()
      })
      return attempt
    },
    onConnected(listener: (connection: HostConnection) => void) {
      listeners.push(listener)
    },
    onEnded: () => undefined,
    async connect() {
      await reach.connection()
    }
  }
  return reach
}

/**
 * This PC's page link while its host cannot be used, until `makeUsable`: a
 * read (`connection`) waits, a read with its own answer (`connectionIfUsable`)
 * and an action a person started (`connectionForAction`) fail at once, the
 * action with `actionSentence`, the short sentence the window shows. Once
 * usable, all three are the connection.
 */
export function unusableReach(
  connection: FakeConnection,
  actionSentence: string
): {
  connection(): Promise<HostConnection>
  connectionIfUsable(): Promise<HostConnection>
  connectionForAction(): Promise<HostConnection>
  onConnected(listener: (connection: HostConnection) => void): void
  makeUsable(): void
} {
  const listeners: Array<(connection: HostConnection) => void> = []
  let usable = false
  let connected: (connection: HostConnection) => void = () => undefined
  const attempt = new Promise<HostConnection>((resolve) => {
    connected = resolve
  })
  return {
    connection: () => attempt,
    connectionIfUsable: () => (usable ? attempt : Promise.reject(new Error('This PC’s host refused this Floti.'))),
    connectionForAction: () => (usable ? attempt : Promise.reject(new Error(actionSentence))),
    onConnected(listener) {
      listeners.push(listener)
    },
    makeUsable() {
      usable = true
      for (const listener of listeners) listener(connection.asConnection())
      connected(connection.asConnection())
    }
  }
}
