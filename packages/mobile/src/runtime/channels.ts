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

interface Following {
  readonly channel: string
  readonly key: unknown
  readonly listener: ChannelListener<EventChannel>
  /** Whether it was followed on an earlier link, and whether it was ever given a state. */
  begun: boolean
  stated: boolean
  stop: (() => void) | null
}

interface Reading {
  readonly listener: Pick<StreamListener, 'opened' | 'ended'>
  /** Opens it on a link. `current` is whether what comes by it is still wanted. */
  readonly open: (link: Link, current: () => boolean, ended: LinkReader['ended']) => LinkStream
  stream: LinkStream | null
}

/** What is followed and read on a host, begun again on each link it gets. */
export class Channels {
  readonly #following = new Set<Following>()
  readonly #reading = new Set<Reading>()
  #link: Link | null = null

  /** Begins everything on `link`, or, on null, leaves it to wait for the next. */
  carryOver(link: Link | null): void {
    this.#link = link
    for (const each of this.#following) each.stop = null
    for (const each of this.#reading) each.stream = null
    if (!link) return
    for (const each of [...this.#following]) this.#follow(each, link)
    for (const each of [...this.#reading]) this.#read(each, link)
  }

  follow(channel: string, key: unknown, listener: ChannelListener<EventChannel>): Subscription {
    const following: Following = { channel, key, listener, begun: false, stated: false, stop: null }
    this.#following.add(following)
    if (this.#link) this.#follow(following, this.#link)
    return {
      unsubscribe: () => {
        if (this.#following.delete(following)) following.stop?.()
      }
    }
  }

  read(channel: string, params: unknown, listener: StreamListener): Stream {
    const reading: Reading = {
      listener,
      open: (link, current, ended) => {
        const data = (bytes: Uint8Array) => (current() ? listener.data(bytes) : undefined)
        return link.openStream(channel, params, { data, ended })
      },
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
      stream: null
    }
    return { ...this.#begin(reading), closed: async () => last?.closed() }
  }

  #begin(reading: Reading): Stream {
    this.#reading.add(reading)
    if (this.#link) this.#read(reading, this.#link)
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
      listener.refused?.(reason)
    }
    if (following.begun && !following.stated) listener.missed?.()
    following.begun = true
    if (!current()) return
    try {
      const stop = link.subscribe(following.channel, following.key, {
        snapshot: (state) => {
          if (!current()) return
          following.stated = true
          listener.snapshot?.(state as never)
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

  #read(reading: Reading, link: Link): void {
    const { listener } = reading
    const current = () => this.#link === link && this.#reading.has(reading)
    const end = (reason: string | null) => {
      this.#finish(reading)
      listener.ended(reason)
    }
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

/** The link ended first: its end is told, and the next one begins it again. */
function wentOffline(error: unknown): boolean {
  return error instanceof RequestFailed && error.kind === 'offline'
}

function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}
