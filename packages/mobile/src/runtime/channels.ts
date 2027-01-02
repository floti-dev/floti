import type { ConversationSnapshot } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Openings } from './openings'
import type { Link, LinkReader, LinkStream, LinkTerminalStream } from './ports'
import {
  type ChannelListener,
  type EventChannel,
  RequestFailed,
  type Stream,
  type StreamListener,
  type Subscription,
  type TerminalId,
  type TerminalListener,
  type TerminalStream
} from './types'

/** Followed for as long as the app is open, and used by no page of a session. */
const LAST: ReadonlySet<string> = new Set(['plugins:changed', 'artifacts:list', 'shares:state', 'pterm:list'])

/** What is large enough for the rest to wait until it has come. */
const LARGE = 'session:conversation'

interface Following {
  readonly channel: string
  readonly key: unknown
  readonly listener: ChannelListener<EventChannel>
  /** Whether it was followed on an earlier link, and whether it was ever given a state. */
  begun: boolean
  stated: boolean
  /** Asked for on this link, and whether that was answered. */
  asked: 'no' | 'yes' | 'answered'
  readonly since: Since
  stop: (() => void) | null
}

/** From when a chat is waited for: when, and how much had come by then. */
interface Since {
  at: number
  bytes: number
}

/** How long a chat took to come once it was wanted, and what came meanwhile. */
export interface ChatLoad {
  readonly ms: number
  readonly bytes: number
}

interface Reading {
  readonly listener: Pick<StreamListener, 'opened' | 'ended'>
  /** Opens it on a link. `current` is whether what comes by it is still wanted. */
  readonly open: (link: Link, current: () => boolean, ended: LinkReader['ended']) => LinkStream
  /** Opened on this link. */
  asked: boolean
  stream: LinkStream | null
}

/**
 * What is followed and read on a host, begun again on each link it gets. A slow
 * link carries one thing after another, so what is waited for goes first:
 *
 * 1. What is followed as `first`, which the session list is made of.
 * 2. Once `listing()` says that all of that was asked for, the chat on show. The
 *    host has more work with a chat than with the list, so the list stays ahead.
 * 3. Once `listed()` says that the list has come, what else the page on show
 *    follows. One that is no session's may use anything that is no session's.
 * 4. What is read into the terminals.
 * 5. What the other sessions' pages follow, once the chat on show has come.
 * 6. What a session's page on show does not use, once no chat is on its way.
 */
export class Channels {
  readonly #following = new Set<Following>()
  readonly #reading = new Set<Reading>()
  #link: Link | null = null
  /** Whether the session list was asked for on this link, and has come. */
  #list: 'no' | 'asked' | 'come' = 'no'
  /** The session whose page is on show, or null where that is none. */
  #shown: number | null = null
  /** Stands for who said so last. */
  #showing: object | null = null

  constructor(
    private readonly now: () => number = () => 0,
    /** Told of each chat that was waited for. */
    private readonly loaded: (load: ChatLoad) => void = () => {},
    /** What times the chats the user opens. */
    private readonly openings: Openings | null = null,
    /** Told each time something may have come or begun. */
    private readonly moved: () => void = () => {}
  ) {}

  /** Whether the session list has come and no chat is on its way. */
  isQuiet(): boolean {
    return this.#list === 'come' && ![...this.#following].some((each) => each.channel === LARGE && each.asked !== 'answered')
  }

  /** Moves everything to `link`, where it begins as `listing()` and `listed()` are called, or, on null, leaves it to wait for the next. */
  carryOver(link: Link | null): void {
    this.#link = link
    this.#list = 'no'
    for (const each of this.#following) {
      each.stop = null
      each.asked = 'no'
      // The next link counts from nothing.
      each.since.bytes = 0
    }
    for (const each of this.#reading) {
      each.asked = false
      each.stream = null
    }
    this.openings?.carryOver(link)
  }

  /** The session list is asked for: the chat on show goes beside it. */
  listing(): void {
    if (!this.#link || this.#list !== 'no') return
    this.#list = 'asked'
    this.#advance()
  }

  /** The session list has come: the rest begins. */
  listed(): void {
    if (!this.#link || this.#list === 'come') return
    this.#list = 'come'
    this.#advance()
  }

  /** The page of `session` is on show. Answers how to say that it no longer is, which says nothing once another is. */
  show(session: number): () => void {
    const showing = {}
    this.#showing = showing
    this.#show(session)
    return () => {
      if (this.#showing === showing) this.#show(null)
    }
  }

  #show(session: number | null): void {
    if (this.#shown === session) return
    this.#shown = session
    let chat: 'no' | 'asked' | 'here' = 'no'
    for (const each of this.#following) {
      if (sessionOf(each) !== session) continue
      if (each.channel === LARGE && (each.stated || each.asked === 'yes')) chat = each.stated ? 'here' : 'asked'
      if (each.asked === 'answered') continue
      each.since.at = this.now()
      each.since.bytes = this.#link?.received() ?? 0
    }
    this.openings?.show(session, chat)
    this.#advance()
  }

  /** Follows a channel. With `first`, it is asked for before the session list has come. */
  follow(channel: string, key: unknown, listener: ChannelListener<EventChannel>, first = false): Subscription {
    const since = { at: this.now(), bytes: this.#link?.received() ?? 0 }
    const following: Following = { channel, key, listener, begun: false, stated: false, asked: 'no', since, stop: null }
    this.#following.add(following)
    if (first && this.#link) this.#follow(following, this.#link)
    this.#advance()
    return {
      unsubscribe: () => {
        if (!this.#following.delete(following)) return
        following.stop?.()
        if (channel === LARGE) this.openings?.gone(sessionOf(following))
        this.#advance()
      }
    }
  }

  /** Begins what has its turn. */
  #advance(): void {
    this.#beginNext()
    this.moved()
  }

  #beginNext(): void {
    const link = this.#link
    if (!link || this.#list === 'no') return
    const isBeside = (each: Following) => {
      const session = sessionOf(each)
      return session !== null && session !== this.#shown
    }
    const comes = (from: (each: Following) => boolean) =>
      [...this.#following].some((each) => each.channel === LARGE && each.asked !== 'answered' && from(each))
    const begin = (which: (each: Following) => boolean) => {
      for (const each of [...this.#following]) {
        if (this.#link === link && this.#following.has(each) && each.asked === 'no' && which(each)) this.#follow(each, link)
      }
    }
    if (this.#list === 'asked') return begin((each) => each.channel === LARGE && !isBeside(each))
    begin((each) => !isBeside(each) && (this.#shown === null || !LAST.has(each.channel)))
    for (const each of [...this.#reading]) {
      if (this.#link === link && this.#reading.has(each) && !each.asked) this.#read(each, link)
    }
    if (comes((each) => !isBeside(each))) return
    begin(isBeside)
    if (!comes(() => true)) begin(() => true)
  }

  /** The host answered what `following` asked for. */
  #answered(following: Following): void {
    if (following.asked === 'answered') return
    following.asked = 'answered'
    if (following.channel === LARGE) this.#advance()
  }

  read(channel: string, params: unknown, listener: StreamListener): Stream {
    const reading: Reading = {
      listener,
      open: (link, current, ended) => {
        const data = (bytes: Uint8Array) => (current() ? listener.data(bytes) : undefined)
        return link.openStream(channel, params, { data, ended })
      },
      asked: false,
      stream: null
    }
    return this.#begin(reading)
  }

  /** Has the core read a stream into its terminal `terminal`. */
  readTerminal(terminal: TerminalId, channel: string, params: unknown, listener: TerminalListener): TerminalStream {
    let last: LinkTerminalStream | null = null
    const reading: Reading = {
      listener,
      open: (link, current, ended) =>
        (last = link.openTerminal(terminal, channel, params, {
          shown: () => {
            if (current()) listener.shown()
          },
          ready: () => {
            if (current()) listener.ready()
          },
          sized: (size) => {
            if (current()) listener.sized(size)
          },
          letGo: () => {
            if (!current()) return
            this.#finish(reading)
            listener.letGo()
          },
          ended
        })),
      asked: false,
      stream: null
    }
    return { ...this.#begin(reading), closed: async () => last?.closed() }
  }

  #begin(reading: Reading): Stream {
    this.#reading.add(reading)
    if (this.#link && this.#list === 'come') this.#read(reading, this.#link)
    return {
      write: (bytes) => reading.stream?.write(bytes) ?? false,
      close: () => {
        if (this.#reading.delete(reading)) reading.stream?.close()
      }
    }
  }

  #follow(following: Following, link: Link): void {
    const { listener } = following
    // What was on its way from a link that is gone, or to a listener that is.
    const current = () => this.#link === link && this.#following.has(following)
    const refuse = (reason: string) => {
      this.#following.delete(following)
      if (following.channel === LARGE) this.openings?.refused(sessionOf(following))
      listener.refused?.(reason)
      this.#answered(following)
    }
    following.asked = 'yes'
    if (following.begun && !following.stated) listener.missed?.()
    following.begun = true
    if (!current()) return
    if (following.channel === LARGE) this.openings?.asked(sessionOf(following))
    try {
      const stop = link.subscribe(following.channel, following.key, {
        snapshot: (state, came) => {
          if (!current()) return
          this.#measure(following, link)
          if (following.channel === LARGE) this.openings?.came(sessionOf(following), state as ConversationSnapshot, came)
          following.stated = true
          listener.snapshot?.(state as never)
          this.#answered(following)
        },
        event: (event) => {
          if (current()) listener.event(event as never)
        },
        missed: () => {
          if (current()) listener.missed?.()
        },
        ended: (refusal) => {
          if (current() && refusal !== null) refuse(refusal)
        }
      })
      if (current()) following.stop = stop
      else stop()
    } catch (error) {
      if (current() && !wentOffline(error)) refuse(reasonOf(error))
    }
  }

  /** Tells how long the chat on show took, the first time it comes. */
  #measure({ channel, stated, since, ...following }: Following, link: Link): void {
    if (channel !== LARGE || stated || (this.#shown !== null && sessionOf(following) !== this.#shown)) return
    this.loaded({ ms: this.now() - since.at, bytes: link.received() - since.bytes })
  }

  #read(reading: Reading, link: Link): void {
    const { listener } = reading
    const current = () => this.#link === link && this.#reading.has(reading)
    const end = (reason: string | null) => {
      this.#finish(reading)
      listener.ended(reason)
    }
    reading.asked = true
    listener.opened()
    if (!current()) return
    try {
      const stream = reading.open(link, current, (ended) => {
        if (current() && ended.by === 'host') end(ended.reason)
      })
      if (current()) reading.stream = stream
      else stream.close()
    } catch (error) {
      if (current() && !wentOffline(error)) end(reasonOf(error))
    }
  }

  /** It is over by itself. Whoever still has it holds nothing of the core's by it. */
  #finish(reading: Reading): void {
    this.#reading.delete(reading)
    reading.stream = null
  }
}

/** The session whose topic it follows, or null for what is no one session's. */
function sessionOf({ key }: Pick<Following, 'key'>): number | null {
  const { hostSessionId } = (key ?? {}) as { hostSessionId?: number }
  return hostSessionId ?? null
}

/** The link ended first: its end is told, and the next one begins it again. */
function wentOffline(error: unknown): boolean {
  return error instanceof RequestFailed && error.kind === 'offline'
}

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}
