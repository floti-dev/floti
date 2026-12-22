import type { Clock } from '../../runtime/ports'
import { Cell } from '../../runtime/store'
import type { HostRuntime, Store, Stream, StreamListener } from '../../runtime/types'
import type { ToPage } from './messages'

/** A host that cannot say a session's size gets the size the desktop draws it at. */
const UNSAID = { cols: 120, rows: 32 }
/** How long after the session wrote its size is asked for again, in ms. */
export const RESIZED_MS = 1_500

/** A screen the page has. */
export interface Held {
  /** When it was last followed, epoch ms, or null while it is. */
  readonly until: number | null
}

type Grid = { readonly cols: number; readonly rows: number }

/**
 * One session's screen on its way to the terminal's page: its size, then its
 * bytes, at the pace the page draws them. It watches, so the session takes no
 * keys and no size from it.
 */
export class Screen {
  readonly #host: Pick<HostRuntime, 'request' | 'openStream'>
  readonly #session: number
  readonly #clock: Clock
  readonly #post: (message: ToPage) => void
  readonly #ended = new Cell(false)
  readonly #held = new Cell<Held | null>(null)
  #stream: Stream | null = null
  #grid: Grid = UNSAID
  #sent = 0
  readonly #drawing = new Map<number, () => void>()
  #checking: (() => void) | null = null

  constructor(
    host: Pick<HostRuntime, 'request' | 'openStream'>,
    session: number,
    clock: Clock,
    post: (message: ToPage) => void
  ) {
    this.#host = host
    this.#session = session
    this.#clock = clock
    this.#post = post
  }

  /** Whether the host ended the stream, as when the session ended. */
  get ended(): Store<boolean> {
    return this.#ended
  }

  /** The screen the page shows, which may be of a while ago, or null when it has none. */
  get held(): Store<Held | null> {
    return this.#held
  }

  /** Follows the session. What the page shows stays until there is something newer. */
  open(): void {
    this.close()
    const listener = this.#listener()
    this.#current = listener
    this.#stream = this.#host.openStream('session:data', { id: this.#session, watch: true }, listener)
  }

  close(): void {
    this.#checking?.()
    this.#checking = null
    const stream = this.#stream
    this.#stream = null
    this.#current = null
    stream?.close()
    this.#letGo()
    if (this.#held.get()?.until === null) this.#held.set({ until: this.#clock.now() })
  }

  /** The page went, and its screen with it. */
  lost(): void {
    this.close()
    this.#held.set(null)
  }

  /** The page drew the bytes it was sent as `id`. */
  drawn(id: number): void {
    this.#drawing.get(id)?.()
    this.#drawing.delete(id)
  }

  #listener(): StreamListener {
    let sized: Promise<void> = Promise.resolve()
    let turn = 0
    let begun = false
    const isOver = (mine: number) => mine !== turn || this.#current !== listener
    const listener: StreamListener = {
      opened: () => {
        this.#letGo()
        const mine = ++turn
        begun = false
        sized = this.#askGrid().then((grid) => {
          if (grid && !isOver(mine)) this.#grid = grid
        })
      },
      data: async (bytes) => {
        const mine = turn
        await sized
        if (isOver(mine)) return
        // Only now: a session that ended begins a stream too, and says nothing in it.
        if (!begun) {
          begun = true
          this.#post({ type: 'begin', ...this.#grid })
          this.#ended.set(false)
          this.#held.set({ until: null })
        }
        this.#watchSize()
        await this.#draw(bytes)
      },
      ended: async () => {
        const mine = turn
        // After the bytes that came before it.
        await sized
        if (!isOver(mine)) this.#ended.set(true)
      }
    }
    return listener
  }

  /** The one being read, from before its stream is there. */
  #current: StreamListener | null = null

  #draw(bytes: Uint8Array): Promise<void> {
    const id = ++this.#sent
    return new Promise((drawn) => {
      this.#drawing.set(id, drawn)
      this.#post({ type: 'data', id, bytes: base64(bytes) })
    })
  }

  /** Nothing waits for a page that will not answer. */
  #letGo(): void {
    for (const drawn of this.#drawing.values()) drawn()
    this.#drawing.clear()
  }

  /** The host tells nobody that a session was resized, but one that was draws itself again. */
  #watchSize(): void {
    if (this.#checking) return
    this.#checking = this.#clock.after(RESIZED_MS, () => {
      this.#checking = null
      const stream = this.#stream
      void this.#askGrid().then((grid) => {
        if (!grid || !stream || this.#stream !== stream) return
        if (grid.cols !== this.#grid.cols || grid.rows !== this.#grid.rows) this.open()
      })
    })
  }

  #askGrid(): Promise<Grid | null> {
    return this.#host.request('session:size', { id: this.#session }).catch(() => null)
  }
}

const DIGITS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'

export function base64(bytes: Uint8Array): string {
  let text = ''
  for (let at = 0; at < bytes.length; at += 3) {
    const [a = 0, b, c] = [bytes[at], bytes[at + 1], bytes[at + 2]]
    const all = (a << 16) | ((b ?? 0) << 8) | (c ?? 0)
    text += DIGITS.charAt(all >> 18) + DIGITS.charAt((all >> 12) & 63)
    text += b === undefined ? '=' : DIGITS.charAt((all >> 6) & 63)
    text += c === undefined ? '=' : DIGITS.charAt(all & 63)
  }
  return text
}
