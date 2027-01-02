/** What the runtime is given: the core, the clock, the phone and its storage. */
import type { PushRegistration, RouteAddress, TimingNetwork, Welcome } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Clock } from '../../../core/src/chat/host'
import type { StepTimes } from './steps'
import type {
  Host,
  HostAddress,
  HostCode,
  HostFacts,
  HostId,
  HostProblem,
  HostSession,
  HostSessions,
  KeyFailure,
  TerminalId
} from './types'

export type { Clock }

/** What a connection leaves for the next one: its pins and what is shown of the host. */
export interface KnownHost {
  /** Null for a host by its own door. */
  readonly sshHostKey: string | null
  readonly flotiHostKey: string
  /** Whether the host with that key said that it takes the first asks in the first message. Absent in what an older app kept. */
  readonly takesEarly?: boolean | undefined
  readonly flotiPath: string | null
  readonly facts: HostFacts
  /** Its address from anywhere, as the host last said it. A secret, never logged. */
  readonly route?: RouteAddress | null
  /** The way that led there last, to be tried first. Absent in what an older app kept. */
  readonly way?: KnownWay | undefined
}

/** How a host was reached. */
export interface KnownWay {
  /** By its address from anywhere, or its own door. */
  readonly byRoute: boolean
  /** The relay it went through, and how long that took, in ms. */
  readonly relay?: { readonly url: string; readonly ms: number } | undefined
  /** The computer's own addresses it was reached at with no relay, the newest first. Never logged or shown. */
  readonly direct?: readonly string[] | undefined
}

/** A connection was not made. */
export class NotConnected extends Error {
  constructor(readonly problem: HostProblem) {
    super(problem.kind)
    this.name = 'NotConnected'
  }
}

/** When the message that brought a snapshot came, by the phone's clock: its first bytes, and its last. */
export interface SnapshotCame {
  readonly firstAt: number
  readonly wholeAt: number
  /** Its size as it came, compressed where it was. */
  readonly bytes: number
}

export interface LinkSubscriber {
  /** `came` is when it did, by the core. Absent where that is not known. */
  snapshot(state: unknown, came?: SnapshotCame): void
  event(event: unknown): void
  missed(): void
  /** `refusal` is why the host does not serve it, or null when the connection ended. */
  ended(refusal: string | null): void
}

export interface LinkReader {
  data(bytes: Uint8Array): void | Promise<void>
  ended(end: { by: 'host'; reason: string | null } | { by: 'connection' }): void
}

export interface LinkTerminalReader {
  shown(): void
  ready(): void
  sized(size: { readonly cols: number; readonly rows: number }): void
  letGo(): void
  ended: LinkReader['ended']
}

export interface LinkStream {
  write(bytes: Uint8Array): boolean
  close(): void
}

export interface LinkTerminalStream extends LinkStream {
  /** Resolves once it was closed and what was written has gone, or can go nowhere any more. */
  closed(): Promise<void>
}

/** One connection, made once. After its end the runtime makes another. */
export interface Link {
  /** Rejects with `NotConnected`. */
  connect(): Promise<{ welcome: Welcome; known: KnownHost }>
  /** How long each step of connecting took, or has until now. */
  steps(): StepTimes
  /** Rejects with `RequestFailed`. Bytes are `Uint8Array`s, in what is sent and what comes, here and in what is followed. */
  request(channel: string, payload: unknown): Promise<unknown>
  /** Answers how to end it. */
  subscribe(channel: string, key: unknown, subscriber: LinkSubscriber): () => void
  openStream(channel: string, params: unknown, reader: LinkReader): LinkStream
  /** Opens a stream that the core reads into its terminal `terminal`. */
  openTerminal(terminal: TerminalId, channel: string, params: unknown, reader: LinkTerminalReader): LinkTerminalStream
  /** How many bytes have come from the host. */
  received(): number
  /** How long nothing has come from the host, in ms. */
  quiet(): number
  /** The way there as it is now, for the next connection, or null before it is made. */
  way(): KnownWay | null
  /** Whether a relay passes it on now, which changes under it. */
  relayed(): boolean
  /** Whether the host still answers, within `ms`. Of a connection that has ended it says no at once. */
  probe(ms: number): Promise<boolean>
  /** Ends it. It is always called: dropping a link tells its listeners nothing. */
  close(): void
}

/** Told of a link that it logged in, and that it ended after it was made. */
export interface LinkEvents {
  loggedIn(): void
  closed(problem: HostProblem): void
}

/** What gets the phone in where it has not been let in. */
export interface FirstTime {
  /** What a host not `known` yet is held to, once a login there has seen its key. */
  readonly sshHostKey: string | null
  /** The code the user gave for a host by its own door. */
  readonly code: HostCode | null
}

export type Dial = (host: Host, known: KnownHost | null, events: LinkEvents, first: FirstTime) => Link

/**
 * Logs in at `address` with `password` and adds the phone's key. The password is
 * sent only to a computer that proves `sshHostKey`, and is kept nowhere.
 * Rejects with `NotConnected` when it came to no login.
 */
export type AddKey = (
  address: HostAddress,
  sshHostKey: string,
  password: string,
  signal: AbortSignal
) => Promise<KeyFailure | null>

export interface SavedHost {
  readonly host: Host
  readonly known: KnownHost | null
}

/** Where hosts and their keys are kept: the OS's secure storage. */
export interface HostBook {
  /** In the order they were added. */
  load(): Promise<SavedHost[]>
  save(saved: SavedHost): Promise<void>
  remove(id: HostId): Promise<void>
}

/** Where each host's last session list is kept: the app's private files. */
export interface SessionsCache {
  load(id: HostId): Promise<HostSessions | null>
  save(id: HostId, sessions: HostSessions): Promise<void>
  remove(id: HostId): Promise<void>
}

/** The network the phone is on. `via` changes when it moves to another one. */
export interface Network {
  readonly connected: boolean
  readonly via: string
  readonly kind: TimingNetwork
}

/** Where the hosts send this phone's notifications. */
export interface PushSide {
  /** Null with the switch off, and until the push service has given an address. */
  registration(): Promise<PushRegistration | null>
  /** Calls `changed` each time it may be another. */
  subscribe(changed: () => void): void
  /**
   * How a host's sessions stood once it was connected to, as a host that ran
   * anew says nothing of what it told before, and as the app came to the front.
   */
  stand(host: HostId, sessions: readonly HostSession[]): void
}

export interface Ports {
  readonly clock: Clock
  readonly dial: Dial
  readonly addKey: AddKey
  /** Has the core let go of the terminals it keeps of a host. */
  readonly letGoTerminals: (host: HostId) => void
  /** Has the core let go of what it goes to a host’s own door from. */
  readonly letGoDoor: (endpoint: string) => void
  /** Null on a phone that has none. */
  readonly push: PushSide | null
  readonly book: HostBook
  readonly cache: SessionsCache
  /** Told of what the app went on without, such as a list that was not saved. */
  readonly log: (what: string, error: unknown) => void
  /** Told what happened, in a line that names no computer, person or key. */
  readonly note: (line: string) => void
  readonly newId: () => HostId
}
