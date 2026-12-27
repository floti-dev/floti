/** A phone, a clock and hosts for the runtime's tests, all stepped by hand. */
import type {
  LiveSession,
  SessionActivity,
  SessionRecord,
  Welcome
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Phone } from './connection'
import {
  type AddKey,
  type Clock,
  type FirstTime,
  type HostBook,
  type KnownHost,
  type Link,
  type LinkEvents,
  type LinkReader,
  type LinkSubscriber,
  type LinkTerminalReader,
  NotConnected,
  type Ports,
  type SavedHost,
  type SessionsCache
} from './ports'
import type { StepTimes } from './steps'
import {
  type Host,
  type HostCode,
  type HostProblem,
  type HostSessions,
  type KeyFailure,
  RequestFailed,
  type TerminalId
} from './types'

export const START = 1_000_000

/** Lets everything already settled be told. */
export async function settle(): Promise<void> {
  for (let turn = 0; turn < 30; turn++) await Promise.resolve()
}

export class FakeClock implements Clock {
  #now = START
  #timers = new Set<{ at: number; ring: () => void }>()

  now(): number {
    return this.#now
  }

  after(ms: number, ring: () => void): () => void {
    const timer = { at: this.#now + ms, ring }
    this.#timers.add(timer)
    return () => {
      this.#timers.delete(timer)
    }
  }

  get waiting(): number {
    return this.#timers.size
  }

  /** Steps `ms` on, ringing each timer at its time. */
  async step(ms: number): Promise<void> {
    const end = this.#now + ms
    for (;;) {
      const [next] = [...this.#timers].filter(({ at }) => at <= end).sort((a, b) => a.at - b.at)
      if (!next) break
      this.#timers.delete(next)
      this.#now = next.at
      next.ring()
      await settle()
    }
    this.#now = end
    await settle()
  }
}

export const HOST = {
  id: 'studio',
  name: 'studio',
  address: { host: 'studio.example', port: 22, user: 'dev' }
} satisfies Host

/** What a code of another computer says. */
export const CODE: HostCode = {
  door: { endpoint: 'ee'.repeat(32), relays: ['https://relay.example'] },
  flotiHostKey: 'cd'.repeat(32),
  secret: '5e'.repeat(32)
}

export const WELCOME = { hostVersion: '1.2.3', backends: [], capabilities: [] } as unknown as Welcome

export const KNOWN: KnownHost = {
  sshHostKey: 'ssh-ed25519 AAAA',
  flotiHostKey: 'ab'.repeat(32),
  flotiPath: null,
  facts: { sshHostKey: 'SHA256:ssh', flotiHostKey: 'abababab', version: '1.2.3', backends: [] },
  route: null
}

/** What the first connection by that code leaves. */
export const KNOWN_BY_CODE: KnownHost = {
  sshHostKey: null,
  flotiHostKey: CODE.flotiHostKey,
  flotiPath: null,
  facts: { sshHostKey: null, flotiHostKey: 'cdcdcdcd', version: '1.2.3', backends: [] }
}

export const LOST: HostProblem = { kind: 'lost', reason: 'it went quiet' }
export const UNREACHABLE: HostProblem = { kind: 'unreachable', reason: 'timed out' }

/** One connection, whose every answer the test gives. */
export class FakeLink implements Link {
  closed = false
  throughRelay = false
  times: StepTimes = { lookup: 0, tcp: 800, keyExchange: 100, signIn: 200, floti: 150, welcome: 50 }
  readonly followed: { channel: string; key: unknown; subscriber: LinkSubscriber; stopped: boolean }[] = []
  readonly streams: { params: unknown; reader: LinkReader; written: number[]; closed: boolean }[] = []
  readonly terminals: {
    terminal: TerminalId
    params: unknown
    reader: LinkTerminalReader
    written: number[]
    closed: boolean
  }[] = []
  readonly asked: { channel: string; payload: unknown; answer: (response: unknown) => void; fail: (error: Error) => void }[] = []
  readonly probes: ((answers: boolean) => void)[] = []
  /** The sessions its host says crashed, asked for at once with the first list. Null for a host that cannot say. */
  crashed: SessionRecord[] | null
  #connected = Promise.withResolvers<{ welcome: Welcome; known: KnownHost }>()

  constructor(
    readonly host: Host,
    readonly known: KnownHost | null,
    readonly events: LinkEvents,
    readonly first: FirstTime,
    crashed: SessionRecord[] | null = []
  ) {
    this.crashed = crashed
  }

  connect(): Promise<{ welcome: Welcome; known: KnownHost }> {
    return this.#connected.promise
  }

  async succeed(computer?: string, backends = WELCOME.backends): Promise<void> {
    const welcome = { ...WELCOME, backends, ...(computer !== undefined && { computer }) }
    this.#connected.resolve({ welcome, known: this.host.door ? KNOWN_BY_CODE : KNOWN })
    await settle()
  }

  async fail(problem: HostProblem): Promise<void> {
    this.#connected.reject(new NotConnected(problem))
    await settle()
  }

  async lose(problem: HostProblem = LOST): Promise<void> {
    this.events.closed(problem)
    await settle()
  }

  steps(): StepTimes {
    return this.times
  }

  request(channel: string, payload: unknown): Promise<unknown> {
    if (channel === 'session:crashed') {
      const unknown = () => Promise.reject(new RequestFailed('refused', 'unknownChannel', 'no'))
      return this.crashed ? Promise.resolve(this.crashed) : unknown()
    }
    return new Promise((answer, fail) => this.asked.push({ channel, payload, answer, fail }))
  }

  subscribe(channel: string, key: unknown, subscriber: LinkSubscriber): () => void {
    const following = { channel, key, subscriber, stopped: false }
    this.followed.push(following)
    return () => {
      following.stopped = true
    }
  }

  openStream(_channel: string, params: unknown, reader: LinkReader) {
    const stream = { params, reader, written: [] as number[], closed: false }
    this.streams.push(stream)
    return {
      write: (bytes: Uint8Array) => {
        stream.written.push(...bytes)
        return true
      },
      close: () => {
        stream.closed = true
      }
    }
  }

  openTerminal(terminal: TerminalId, _channel: string, params: unknown, reader: LinkTerminalReader) {
    const opened = { terminal, params, reader, written: [] as number[], closed: false }
    this.terminals.push(opened)
    return {
      write: (bytes: Uint8Array) => {
        opened.written.push(...bytes)
        return true
      },
      close: () => {
        opened.closed = true
      },
      closed: async () => {}
    }
  }

  relayed(): boolean {
    return this.throughRelay
  }

  probe(): Promise<boolean> {
    return new Promise((answer) => this.probes.push(answer))
  }

  close(): void {
    this.closed = true
  }

  subscriber(channel: string): LinkSubscriber {
    const found = this.followed.find((each) => each.channel === channel)
    if (!found) throw new Error(`nothing follows ${channel}`)
    return found.subscriber
  }

  /** Refuses the oldest list asked for. */
  async refuseList(): Promise<void> {
    const asked = this.asked.shift()
    if (asked?.channel !== 'session:list') throw new Error('no list was asked for')
    asked.fail(new RequestFailed('refused', 'internal', 'the store is busy'))
    await settle()
  }

  /** Answers the oldest list asked for. */
  async list(records: SessionRecord[]): Promise<void> {
    const asked = this.asked.shift()
    if (asked?.channel !== 'session:list') throw new Error('no list was asked for')
    asked.answer(records)
    await settle()
  }
}

export const KEY_REFUSED: HostProblem = { kind: 'sshKeyRefused', hostKey: 'ssh-ed25519 SEEN', fingerprint: 'SHA256:seen' }

/** A login with a password, whose outcome the test gives. */
export interface FakeLogin {
  readonly sshHostKey: string
  readonly password: string
  readonly signal: AbortSignal
  answer(failure: KeyFailure | null): Promise<void>
  fail(problem: HostProblem): Promise<void>
}

export class World {
  readonly logins: FakeLogin[] = []
  readonly clock = new FakeClock()
  readonly links: FakeLink[] = []
  readonly logged: string[] = []
  readonly noted: string[] = []
  readonly book = new Map<string, SavedHost>()
  readonly cache = new Map<string, HostSessions>()
  /** The sessions the host says crashed, on each connection from here on. Null for a host before 4.28, which cannot say. */
  crashed: SessionRecord[] | null = []
  phone: Phone = { inFront: true, network: { connected: true, via: 'wifi' } }

  readonly dial = (host: Host, known: KnownHost | null, events: LinkEvents, first: FirstTime): FakeLink => {
    const link = new FakeLink(host, known, events, first, this.crashed)
    this.links.push(link)
    return link
  }

  /** The hosts whose terminals the core let go. */
  readonly letGo: string[] = []

  /** What a host is told of notifications. Null is a phone without. */
  push: Ports['push'] = null

  readonly addKey: AddKey = (_address, sshHostKey, password, signal) => {
    const { promise, resolve, reject } = Promise.withResolvers<KeyFailure | null>()
    this.logins.push({
      sshHostKey,
      password,
      signal,
      answer: (failure) => {
        resolve(failure)
        return settle()
      },
      fail: (problem) => {
        reject(new NotConnected(problem))
        return settle()
      }
    })
    return promise
  }

  get ports(): Ports {
    const book: HostBook = {
      load: async () => [...this.book.values()],
      save: async (saved) => void this.book.set(saved.host.id, saved),
      remove: async (id) => void this.book.delete(id)
    }
    const cache: SessionsCache = {
      load: async (id) => this.cache.get(id) ?? null,
      save: async (id, sessions) => void this.cache.set(id, sessions),
      remove: async (id) => void this.cache.delete(id)
    }
    let made = 0
    return {
      clock: this.clock,
      dial: this.dial,
      addKey: this.addKey,
      letGoTerminals: (host) => this.letGo.push(host),
      push: this.push,
      book,
      cache,
      log: (what) => this.logged.push(what),
      note: (line) => this.noted.push(line),
      newId: () => `host-${++made}`
    }
  }

  /** The newest connection. */
  get link(): FakeLink {
    const link = this.links.at(-1)
    if (!link) throw new Error('nothing was dialled')
    return link
  }
}

export function record(id: number, more: Partial<SessionRecord> = {}): SessionRecord {
  return {
    id,
    name: `session ${id}`,
    label: null,
    cwd: '/work/storefront',
    branch: 'main',
    backend: 'claude-code',
    status: 'running',
    ...more
  } as SessionRecord
}

export function live(id: number, activity: SessionActivity, statusSinceMs: number | null): LiveSession {
  return { hostSessionId: id, activity, statusSinceMs } as LiveSession
}
