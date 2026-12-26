import type { HostConnection, HostStream } from './client'

/**
 * The terminal byte streams the desktop holds open on the host: one per
 * running session (`session:data`) and one per plain terminal (`pterm:data`).
 *
 * A stream is opened as soon as its session or terminal starts, so its output
 * reaches the window from the first byte. The host starts every stream with a
 * redraw of the terminal's screen as it is, written for an empty terminal, and
 * then streams. That is what a window that has just loaded needs, so when the
 * window starts loading every stream is closed (`suspend`), and once its
 * renderer is listening each is opened again (`resume`): the new page's empty
 * terminals are drawn from the redraw and then stream, and nothing the old page
 * was sent reaches the new one.
 *
 * That redraw is made for the size the terminal has on the host. A channel
 * whose `grid` can say it has that size told (`sized`) before any of the
 * redraw is delivered: output is held for the one request it takes, and
 * delivered all the same when the host cannot say.
 *
 * The host's bytes become the strings the window's channels carry through a
 * streaming UTF-8 decoder per stream, so a character split across two chunks
 * arrives whole. Nothing here reads what they say.
 */

export type TerminalChannel = 'session:data' | 'pterm:data'

/** A terminal's size in cells. */
export interface TerminalGrid {
  cols: number
  rows: number
}

export interface TerminalStreamsDeps {
  /** The connection streams are opened on, or null when there is none. */
  connection: () => HostConnection | null
  /** Output for the window, as the string its channel carries. */
  deliver: (channel: TerminalChannel, id: number, data: string) => void
  /** Asks the host the size `id`'s terminal has; null for a channel that has no way to ask. */
  grid?: (connection: HostConnection, channel: TerminalChannel, id: number) => Promise<TerminalGrid> | null
  /** The size `id`'s terminal has on the host, told once per stream and before its first output. */
  sized?: (channel: TerminalChannel, id: number, grid: TerminalGrid) => void
  /**
   * A stream closed by the host (its session or terminal has ended, or with a
   * reason when the host would not carry it, such as one it does not have), or
   * with its connection (`connectionEnded`).
   */
  closed?: (channel: TerminalChannel, id: number, reason: string | null, connectionEnded: boolean) => void
  log: (line: string) => void
}

export interface TerminalStreams {
  /** Starts carrying `id`'s terminal, opening its stream now unless suspended. */
  open(channel: TerminalChannel, id: number): void
  /** Stops carrying `id`'s terminal and closes its stream. */
  close(channel: TerminalChannel, id: number): void
  /** Input for `id`'s terminal, in order. Dropped while there is no stream. */
  write(channel: TerminalChannel, id: number, data: string): void
  /** Closes every stream and holds them closed: the window is loading. */
  suspend(): void
  /** Opens every stream again, each a new one: the window's renderer is listening. */
  resume(): void
  /** Closes every stream and forgets them all. */
  closeAll(): void
}

interface Carried {
  channel: TerminalChannel
  id: number
  stream: HostStream | null
}

const key = (channel: TerminalChannel, id: number): string => `${channel}:${String(id)}`

export function createTerminalStreams(deps: TerminalStreamsDeps): TerminalStreams {
  const carried = new Map<string, Carried>()
  const encoder = new TextEncoder()
  let suspended = false

  const start = (entry: Carried): void => {
    const connection = deps.connection()
    if (connection === null) return
    const decoder = new TextDecoder('utf-8')
    let stream: HostStream | null = null
    // Output that came before the host said the terminal's size; null once it may go straight on.
    const asked = deps.grid?.(connection, entry.channel, entry.id) ?? null
    let held: string[] | null = asked === null ? null : []
    const deliver = (text: string): void => {
      if (text === '') return
      if (held === null) deps.deliver(entry.channel, entry.id, text)
      else held.push(text)
    }
    const letGo = (): void => {
      const waiting = held ?? []
      held = null
      for (const text of waiting) deps.deliver(entry.channel, entry.id, text)
    }
    stream = connection.openStream(
      entry.channel,
      { id: entry.id },
      {
        data: (bytes) => {
          // A stream that has been replaced or closed says nothing more.
          if (entry.stream !== stream) return
          deliver(decoder.decode(bytes, { stream: true }))
        },
        close: (reason, connectionEnded) => {
          if (entry.stream !== stream) return
          entry.stream = null
          // Its terminal has ended: there is nothing to open again on a reload.
          if (carried.get(key(entry.channel, entry.id)) === entry) carried.delete(key(entry.channel, entry.id))
          letGo()
          deliver(decoder.decode())
          if (reason !== null) deps.log(`host: ${entry.channel} ${String(entry.id)} closed: ${reason}`)
          deps.closed?.(entry.channel, entry.id, reason, connectionEnded)
        }
      }
    )
    entry.stream = stream
    asked?.then(
      (grid) => {
        if (entry.stream !== stream) return
        deps.sized?.(entry.channel, entry.id, { cols: grid.cols, rows: grid.rows })
        letGo()
      },
      () => {
        if (entry.stream === stream) letGo()
      }
    )
  }

  const stop = (entry: Carried): void => {
    const stream = entry.stream
    entry.stream = null
    stream?.close()
  }

  return {
    open(channel, id) {
      const existing = carried.get(key(channel, id))
      if (existing !== undefined) return
      const entry: Carried = { channel, id, stream: null }
      carried.set(key(channel, id), entry)
      if (!suspended) start(entry)
    },

    close(channel, id) {
      const entry = carried.get(key(channel, id))
      if (entry === undefined) return
      carried.delete(key(channel, id))
      stop(entry)
    },

    write(channel, id, data) {
      carried.get(key(channel, id))?.stream?.write(encoder.encode(data))
    },

    suspend() {
      suspended = true
      for (const entry of carried.values()) stop(entry)
    },

    resume() {
      suspended = false
      for (const entry of carried.values()) {
        stop(entry)
        start(entry)
      }
    },

    closeAll() {
      for (const entry of carried.values()) stop(entry)
      carried.clear()
    }
  }
}
