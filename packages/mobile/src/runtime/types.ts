/**
 * What the app reads and asks of its hosts. Everything here is plain
 * TypeScript: nothing in this folder imports React, React Native or the core,
 * so its rules are tested by stepping a clock.
 */
import type {
  BackendId,
  EventChannels,
  KeptGroup,
  KeptPanel,
  PlainTerminal,
  RequestChannels,
  NotifyLevel,
  RouteState,
  SessionDoing,
  SessionNotifyLevel,
  SessionPrompt,
  StreamChannels,
  Welcome
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { type ChannelListener, RequestFailed, type Store } from '../../../core/src/chat/host'
import type { ChatLoad } from './channels'
import type { ChatsOpened } from './openings'
import type { Tried } from './steps'

export { type ChannelListener, RequestFailed, type Store }

/** Names a host in this app. Made when the user adds it, and never reused. */
export type HostId = string

/** Where a host is over SSH, as the user typed it. */
export interface HostAddress {
  readonly host: string
  readonly port: number
  readonly user: string
}

/** Where a host's own door is, for one added by a code. It is not to be shown or logged. */
export interface HostDoor {
  /** The public key its end of the route proves. */
  readonly endpoint: string
  /** The relays it may be joined to, or none for the public ones. */
  readonly relays: readonly string[]
}

/** What a scanned or pasted code says. `secret` works once, is kept nowhere and is never logged. */
export interface HostCode {
  readonly door: HostDoor
  /** The key the host is held to from the first connection on. */
  readonly flotiHostKey: string
  readonly secret: string
}

/** A host as the user added it: by its SSH address, or by a code, which leads to its own door. */
export type Host = { readonly id: HostId; readonly name: string } & (
  | { readonly address: HostAddress; readonly door?: undefined }
  | { readonly door: HostDoor; readonly address?: undefined }
)

/**
 * Why a host is not connected, one kind for each thing the user would do about
 * it. `reason` is the core's own sentence, for the details line.
 */
export type HostProblem =
  | { readonly kind: 'noNetwork' }
  | { readonly kind: 'unreachable'; readonly reason: string }
  | { readonly kind: 'noCommonAlgorithm'; readonly reason: string }
  /**
   * `hostKey` is the SSH key the computer proved, which the login that adds the
   * phone's key and the next connection are held to. `fingerprint` names it.
   */
  | { readonly kind: 'sshKeyRefused'; readonly hostKey: string; readonly fingerprint: string }
  | { readonly kind: 'sshHostKeyChanged'; readonly pinned: string; readonly offered: string }
  /** Its own address does not answer, and the way there from anywhere leads to another SSH server. */
  | { readonly kind: 'routeElsewhere' }
  | { readonly kind: 'flotiNotFound' }
  | { readonly kind: 'noHostRunning' }
  /** `offered` is the key the host is known by now, where it said so. */
  | { readonly kind: 'hostKeyChanged'; readonly pinned: string; readonly offered?: string | undefined }
  | { readonly kind: 'versionMismatch'; readonly update: 'app' | 'host' }
  /** The host does not know the phone, or has removed it, even while it was connected. */
  | { readonly kind: 'notLetIn' }
  /** The code the phone came with was used, or is too old. */
  | { readonly kind: 'codeSpent' }
  /** The host has as many connections as it takes. */
  | { readonly kind: 'hostFull' }
  | { readonly kind: 'signingFailed'; readonly reason: string }
  | { readonly kind: 'hostClosed' }
  | { readonly kind: 'lost'; readonly reason: string }
  | { readonly kind: 'failed'; readonly reason: string }

/** Where a host stands. Its sessions are live only when it is `online` and its list is `current`. */
export type HostState =
  /**
   * An attempt is under way: `reaching` the computer, then, there,
   * `asking` for the Floti host. `after` is what ended the last
   * connection or attempt, or null at the first.
   */
  | { readonly state: 'connecting'; readonly step: 'reaching' | 'asking'; readonly after: HostProblem | null }
  | { readonly state: 'online'; readonly welcome: Welcome }
  /**
   * Nothing is under way. With `retries`, the app tries again by itself;
   * without, only the user can fix it, and it waits for `retry()`.
   */
  | { readonly state: 'offline'; readonly problem: HostProblem; readonly retries: boolean }

/** What the last connection to a host left to show of it. */
export interface HostFacts {
  /** The SSH server's key, pinned, as `ssh-keygen -l` writes it. Null for a host by its own door. */
  readonly sshHostKey: string | null
  /** The Floti host's key, pinned. */
  readonly flotiHostKey: string
  /** The Floti host's version. */
  readonly version: string
  /** What its agents are called. Absent in what an older app kept. */
  readonly backends?: readonly { readonly id: BackendId; readonly name: string }[]
}

/** What a session is doing: `waiting` needs the user, and `pending` has handed back and waits on work of its own. */
export type SessionState = 'working' | 'waiting' | 'pending' | 'idle' | 'error' | 'crashed' | 'unknown'

/** One session on one host: a running one, or one that crashed. */
export interface HostSession {
  /** The host's id for it, the `hostSessionId` its channels take. */
  readonly id: number
  /** What stays the same through its restarts and resumes. Absent for a command, and from a host before protocol 4.31. */
  readonly thread?: string | undefined
  /** What the user, or who started it, called it. It stands beside `title`; by itself, a session is what `calledOf` says. */
  readonly name: string
  /** The name the user gave it, or null. */
  readonly label?: string | null | undefined
  /** What it is called without one. */
  readonly ownTitle?: string | undefined
  /** What it is doing, in its agent's words, or null. */
  readonly title: string | null
  readonly backend: BackendId
  readonly folder: string
  readonly branch: string | null
  /** The session that started it, or null. */
  readonly parentId: number | null
  readonly parentName: string | null
  /** It keeps running when the session that started it ends. */
  readonly outlives: boolean
  /** The command line it runs, for a command a session started; null for an agent. */
  readonly command: string | null
  readonly state: SessionState
  /** How far a `working` one's program says it is, 0 to 100. Absent where it does not say. */
  readonly progress?: number | undefined
  /** What a `working` one on a local model does before it answers; `progress` then says how far that is. */
  readonly doing?: SessionDoing | undefined
  /** When it came to `state`, epoch ms, or null where its agent does not say. */
  readonly since: number | null
  /** What a `waiting` session waits on, or an `error`'s message, in the agent's words. How a `crashed` one exited. */
  readonly detail: string | null
  /** The permission prompt a `waiting` session has open. Absent where the host does not know what it asks. */
  readonly prompt?: SessionPrompt | undefined
  /** How much of it the user's phones are told. Absent for a command, and where the host does not have it. */
  readonly notify?: SessionNotifyLevel | undefined
  /** The conversation it was started in, which it can be resumed by. Absent in a list an older app kept. */
  readonly conversationId?: string | null | undefined
  /** The agent it was started as, or null for none. Absent in a list an older app kept. */
  readonly agent?: string | null | undefined
}

/** A session that has ended, to be resumed. */
export interface Resumable {
  /** The host brings it back as this one was launched. Null where only its conversation is known. */
  readonly sessionId: number | null
  readonly conversationId: string
  /** The agent it was started as, null for none, or undefined where that is not known. */
  readonly agent: string | null | undefined
}

/** The session that one which had ended goes on in. */
export interface Resumed {
  readonly id: number
  /** What it came back without, each a sentence. */
  readonly warnings: readonly string[]
}

/** A host's running sessions. */
export interface HostSessions {
  /** Parents before their children, otherwise oldest first. */
  readonly list: readonly HostSession[]
  /** When the host last said so, epoch ms, or null when it never has. */
  readonly asOf: number | null
  /**
   * Those whose program exited by itself with a failure, until they are
   * resumed on any device or dismissed on this one. Absent for none.
   */
  readonly crashed?: readonly HostSession[] | undefined
  /** Those that crashed and were dismissed here, by id. Only in what is kept while the app is closed. */
  readonly dismissed?: readonly number[] | undefined
  /**
   * The connection there is has given this list. Otherwise it is as last
   * known: from an earlier connection, or since a list that could not be read.
   */
  readonly current?: boolean
}

/** One plain terminal of a host. */
export interface HostTerminal extends PlainTerminal {
  /** Its shell is gone. Only one that was opened here is still told of, until it is looked at again. */
  readonly exited: boolean
}

/** A host's plain terminals, whichever device opened them, oldest first and those that exited last. */
export interface HostTerminals {
  readonly list: readonly HostTerminal[]
  /** The connection there is has given this list. */
  readonly current: boolean
}

/** What a host keeps of what was opened beside its sessions and in its groups, whichever device did. */
export interface HostPanels {
  /** By whose they are, as `ownerKey` names it. A session that is not here was not told of. */
  readonly owners: ReadonlyMap<string, readonly KeptPanel[]>
  /** In the user's order. Null while it is not known to keep any, as a host before 4.31. */
  readonly groups: readonly KeptGroup[] | null
}

export type RequestChannel = keyof RequestChannels
export type EventChannel = keyof EventChannels
export type StreamChannel = keyof StreamChannels

export type RequestOf<C extends RequestChannel> = RequestChannels[C]['request']
export type ResponseOf<C extends RequestChannel> = RequestChannels[C]['response']
export type EventOf<C extends EventChannel> = EventChannels[C]['event']
export type SnapshotOf<C extends EventChannel> = EventChannels[C]['snapshot']
/** What a keyed channel is subscribed on, such as a session; null on any other. */
export type KeyOf<C extends EventChannel> = EventChannels[C] extends { key: infer K } ? K : null
export type StreamParamsOf<C extends StreamChannel> = StreamChannels[C]['open']

/** Reads one stream, across every connection the host has while it lasts. */
export interface StreamListener {
  /**
   * The stream begins, first and again after a reconnect. What was drawn from
   * the last one is dropped: a session's starts with its screen as it is.
   */
  opened(): void
  /** The next bytes. The host is held to the pace this settles at. */
  data(bytes: Uint8Array): void | Promise<void>
  /** The host ended it, as when its session ended. Nothing more comes. */
  ended(reason: string | null): void
}

export interface Subscription {
  unsubscribe(): void
}

export interface Stream {
  /** Sends `bytes` in order. False when the host is away and they go nowhere. */
  write(bytes: Uint8Array): boolean
  close(): void
}

export interface TerminalStream extends Stream {
  /** Resolves once it was closed and what was written has gone, or can go nowhere any more. */
  closed(): Promise<void>
}

/** Which of a host's terminals: the host numbers its sessions and its plain terminals apart. */
export interface TerminalId {
  readonly kind: 'session' | 'plain'
  readonly id: number
}

/** Told of a terminal the core reads by itself, across every connection the host has while it lasts. */
export interface TerminalListener {
  /** The stream begins, first and again after a reconnect. */
  opened(): void
  /** The screen the stream began with is there to see, in place of the last one. */
  shown(): void
  /** What the program asked of its keys is known from here on, whether or not its screen is there yet. */
  ready(): void
  /** The size the terminal has, before the first screen and each time it changes. */
  sized(size: { readonly cols: number; readonly rows: number }): void
  /** The host ended it, as when its session ended. Its screen stays, and nothing more comes. */
  ended(reason: string | null): void
  /** The phone needed its memory for other terminals. Its screen went, and nothing more comes. */
  letGo(): void
}

/**
 * One host: its one connection, kept up while the app is in front, and what is
 * read through it. A subscription or a stream made while it is offline begins
 * when it is online.
 */
export interface HostRuntime {
  readonly id: HostId
  /** Its name and where it is, which the user can change. */
  readonly host: Store<Host>
  readonly state: Store<HostState>
  /** Null until it has once been connected. */
  readonly facts: Store<HostFacts | null>
  readonly sessions: Store<HostSessions>
  readonly terminals: Store<HostTerminals>
  /** The panels and groups it keeps, as it last told of them. */
  readonly panels: Store<HostPanels>
  /** How the last connection went, or null until one was made or failed. */
  readonly tried: Store<Tried | null>
  /** How the last chat came that was waited for, or null while none was. */
  readonly chat: Store<ChatLoad | null>
  /** Whether the host is reached from anywhere, as it last said; null for one that did not. */
  readonly route: Store<RouteState | null>
  /** How far the phone's clock is ahead of the host's, in ms: what a time the host gives is moved by. */
  ahead(): number
  /** Whether a relay passes the connection on now. It changes without being told. */
  relayed(): boolean
  /** Told by the pages how far the chats the user opens have got, to be timed. */
  readonly opened: ChatsOpened
  /** A page of `sessionId`, live or past, is on show: what it follows comes before what other sessions' pages do. Answers how to say that it no longer is. */
  show(sessionId: number): () => void
  /** Tries now, whatever it is waiting for. */
  retry(): void
  /** Gives a session the name `name`, or its own title back for an empty one. Rejects with `RequestFailed`. */
  rename(sessionId: number, name: string): Promise<void>
  /** Chooses how much of a session the user's phones are told; null follows the host's default. Rejects with `RequestFailed`. */
  setNotify(sessionId: number, level: NotifyLevel | null): Promise<void>
  /** Resumes the conversation of a session that has ended. Answers the session it goes on in. Rejects with `RequestFailed`. */
  resume(session: Resumable, grid: { cols: number; rows: number }): Promise<Resumed>
  /** Puts a crashed session away, on this phone. */
  dismiss(sessionId: number): void
  /** A page shows a plain terminal, which is told of as exited from here on. Answers what the page says as it goes. */
  holdTerminal(terminal: PlainTerminal): () => void
  /** Ends a plain terminal's shell and all that runs in it. Rejects with `RequestFailed`. */
  closeTerminal(terminal: PlainTerminal): Promise<void>
  /** Asks once, on the connection there is. Never sent again by itself. Rejects with `RequestFailed`. */
  request<C extends RequestChannel>(channel: C, payload: RequestOf<C>): Promise<ResponseOf<C>>
  subscribe<C extends EventChannel>(channel: C, key: KeyOf<C>, listener: ChannelListener<C>): Subscription
  /** The host carries one `session:data` stream per session to this phone: a second takes the first's place. */
  openStream<C extends StreamChannel>(channel: C, params: StreamParamsOf<C>, listener: StreamListener): Stream
  /** Opens a stream whose bytes go into the core's terminal `terminal`, and never through here. */
  openTerminal<C extends StreamChannel>(
    terminal: TerminalId,
    channel: C,
    params: StreamParamsOf<C>,
    listener: TerminalListener
  ): TerminalStream
}

/** Why the phone's key was not added to a computer. */
export type KeyFailure =
  | { readonly kind: 'wrongPassword' }
  /** The computer lets nobody in by a password alone. */
  | { readonly kind: 'noPassword' }
  /** The login worked. `reason` is what that computer said. */
  | { readonly kind: 'notAdded'; readonly reason: string }

/** A host being added: connected to once before it is kept. */
export interface HostTrial {
  /** It does not try again by itself. Once it is online it is one of the hosts, and stays. */
  readonly runtime: HostRuntime
  /**
   * For a computer that refused the phone's key: logs in there once with
   * `password`, adds the key and connects with it. Answers why the key was not
   * added. Null is for all else, which the host's state says.
   */
  letIn(password: string): Promise<KeyFailure | null>
  /** Gives it up. Does nothing to a host that was kept. */
  cancel(): void
}

/** Every host the user added. */
export interface HostsRuntime {
  /** In the order they were added. */
  readonly hosts: Store<readonly HostRuntime[]>
  get(id: HostId): HostRuntime | undefined
  add(name: string, address: HostAddress): HostTrial
  /** Adds the host a code is of, by the name of its computer. */
  addByCode(code: HostCode): HostTrial
  /** The host with this Floti key, if the user has added it. */
  withKey(flotiHostKey: string): HostRuntime | undefined
  /** Connects a host added by a code anew, with another code of it. */
  renew(id: HostId, code: HostCode): void
  /** Gives a host another name, or another address where it has one. Its pinned keys stay. */
  change(id: HostId, name: string, address?: HostAddress): Promise<void>
  /** Forgets a host and its keys, and leaves its sessions running. */
  remove(id: HostId): Promise<void>
}
