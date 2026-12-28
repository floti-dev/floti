/**
 * What the chat is given: the host its session runs on, a clock and the user's
 * pictures. The phone and the desktop each make their own, so nothing in this
 * folder imports React, React Native or Electron. The phone takes these files
 * by their path.
 */
import type {
  EventChannels,
  RequestChannels,
  Welcome
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/** A value that changes, in the shape `useSyncExternalStore` takes. */
export interface Store<T> {
  /** The same object until it changes. */
  get(): T
  /** Calls `listener` at each change. Answers how to stop. */
  subscribe(listener: () => void): () => void
}

export interface Clock {
  /** Epoch ms. */
  now(): number
  /** Calls `ring` once, `ms` from now. Answers how to call it off. */
  after(ms: number, ring: () => void): () => void
}

/** Why a request got no answer to use. */
export class RequestFailed extends Error {
  constructor(
    /** `offline`: it was not sent, or its connection ended before the answer. `refused`: the host said no. */
    readonly kind: 'offline' | 'refused' | 'bad',
    /** The protocol's `ErrorCode` for a `refused` one. */
    readonly code: string | null,
    reason: string
  ) {
    super(reason)
    this.name = 'RequestFailed'
  }
}

/** Follows one channel, across every connection the host has while it lasts. */
export interface ChannelListener<C extends keyof EventChannels> {
  /**
   * The channel's whole state, in place of everything given before: first, and
   * again after a reconnect or a gap.
   */
  snapshot?(state: EventChannels[C]['snapshot']): void
  event(event: EventChannels[C]['event']): void
  /**
   * A channel that carries no state missed events, in a gap or while the host
   * was away: whatever is kept from them is asked for afresh.
   */
  missed?(): void
  /** The host does not serve it. Nothing more comes, on this connection or a later one. */
  refused?(reason: string): void
}

/** What a chat asks of its host. */
export type ChatRequest = 'session:enqueue' | 'session:cancelQueued' | 'session:sendNow' | 'session:picture'

/** A session's host, as its chat sees it. */
export interface ChatHost {
  /** Another object at each change, a new connection among them. */
  readonly state: Store<
    { readonly state: 'online'; readonly welcome: Pick<Welcome, 'protocol'> } | { readonly state: 'connecting' | 'offline' }
  >
  /**
   * Its running sessions, which are as they are now only while they are `current`. The agent of one is in a turn
   * while its `state` is `working` or `waiting`, and in none while it is `idle`, `pending` or `error`.
   */
  readonly sessions: Store<{ readonly list: readonly { readonly id: number; readonly state?: string | undefined }[]; readonly current?: boolean }>
  /** Asks once, on the connection there is. Rejects with `RequestFailed`. */
  request<C extends ChatRequest>(channel: C, payload: RequestChannels[C]['request']): Promise<RequestChannels[C]['response']>
  subscribe(
    channel: 'session:messages',
    key: EventChannels['session:messages']['key'],
    listener: ChannelListener<'session:messages'>
  ): { unsubscribe(): void }
  /** Answers how to ask, later, whether this is still the computer it is now, where the user can change its address. */
  here(): () => boolean
}

/** The most pictures one message has: what the host takes. */
export const MOST_PICTURES = 10

/** A decoded picture, whose memory is given back by `release`. */
export interface Drawn {
  readonly width: number
  readonly height: number
  release(): void
}

/** A picture the user adds to a message, held in memory until the session has it. */
export interface Attachment {
  readonly key: string
  /** To be shown, or null until there is one. */
  readonly thumb: Store<Drawn | null>
  /** What is sent of it, once it is made ready, or null when it could not be read. */
  readonly ready: Promise<Uint8Array | null>
  /**
   * Nothing of it is to be sent any more: `ready` is null at once, and its bytes
   * and what the camera wrote are let go. What is shown of it stays.
   */
  drop(): void
}
