import type { Clock } from '../../runtime/ports'
import { Cell } from '../../runtime/store'
import { type HostRuntime, RequestFailed, type Store, type Stream, type StreamListener } from '../../runtime/types'
import type { ToPage } from './messages'

/** A host that cannot say a session's size gets the size the desktop draws it at. */
const UNSAID = { cols: 120, rows: 32 }
/** How long after the session wrote its size is asked for again, in ms. */
export const RESIZED_MS = 1_500

export interface Grid {
  readonly cols: number
  readonly rows: number
}

/** A screen the page has. */
export interface Held {
  /** When it was last followed, epoch ms, or null while it is. */
  readonly until: number | null
}

/** The size a connection was asked to lay the session out at. It ends with the connection. */
interface Asked {
  readonly grid: Grid
  readonly on: object
  /** `lost`: no answer came. */
  standing: 'asking' | 'taken' | 'lost'
}

/**
 * One session's screen on its way to the terminal's page: its size, then its
 * bytes, at the pace the page draws them. It watches, so the session takes no
 * keys and no size from it, until the user fits it to the phone or presses a
 * key. The session then has the phone's size until this is closed, or until
 * someone types at another computer.
 */
export class Screen {
  readonly #host: Pick<HostRuntime, 'request' | 'openStream' | 'state'>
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
  readonly #fits = new Cell(false)
  readonly #canFit = new Cell(true)
  /** The largest screen that fits, or null until the page has said. */
  #room: Grid | null = null
  /** The size the host was last asked for here, until it is given back. */
  #asked: Asked | null = null
  #showing = false
  /** Whether its stream carries keys. */
  #typing = false
  #keys: Uint8Array[] = []
  /** Counts the openings, so that what an earlier one waited for is let go. */
  #opening = 0

  constructor(
    host: Pick<HostRuntime, 'request' | 'openStream' | 'state'>,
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

  /** Whether the session is to be laid out for the phone. Off once someone types elsewhere. */
  get fits(): Store<boolean> {
    return this.#fits
  }

  /** Whether the host can do that. */
  get canFit(): Store<boolean> {
    return this.#canFit
  }

  /** Follows the session. What the page shows stays until there is something newer. */
  open(): void {
    this.#showing = true
    this.#begin()
  }

  /** Leaves the session, with the size it would have without the phone. */
  close(): void {
    this.#showing = false
    this.#typing = false
    this.#keys = []
    this.#opening++
    this.#stop()
    void this.#give()
  }

  /** Lays the session out for the phone, or gives its size back. */
  fit(on: boolean): void {
    if (on === this.#fits.get() || (on && !this.#canFit.get())) return
    this.#fits.set(on)
    if (!on) this.#typing = false
    if (this.#showing) this.#begin()
  }

  /** What fits on the phone, which changes with the room the page has. */
  roomFor(grid: Grid): void {
    if (same(grid, this.#room)) return
    this.#room = grid
    if (this.#showing && this.#fits.get()) this.#begin()
  }

  /** Types `keys`. The session is laid out for the phone first, as whoever typed last has its size. */
  press(keys: Uint8Array): void {
    if (!this.#showing) return
    if (this.#typing && this.#stream && this.#hasItsSize()) {
      this.#stream.write(keys)
      return
    }
    this.#keys.push(keys)
    this.#typing = true
    // It is being laid out, and they go once it is.
    if (this.#fits.get() && !this.#stream) return
    if (this.#canFit.get()) this.#fits.set(true)
    if (this.#asked?.standing === 'lost') this.#asked = null
    this.#begin()
  }

  /** The connection there is, as what is asked on it ends with it. Null while there is none. */
  #connection(): object | null {
    const state = this.#host.state.get()
    return state.state === 'online' ? state.welcome : null
  }

  /** Whether the session has the size to type at: the phone's, or its own on a host that cannot change it. */
  #hasItsSize(): boolean {
    if (!this.#fits.get()) return !this.#canFit.get() && this.#connection() !== null
    return this.#asked?.standing === 'taken' && this.#asked.on === this.#connection()
  }

  /** Opens its stream, once this connection has given the session the size it is to have. */
  #begin(): void {
    this.#stop()
    const opening = ++this.#opening
    const fits = this.#fits.get()
    if (fits && !this.#room) return
    const sizing = fits ? this.#take() : this.#give()
    if (!sizing) this.#listen()
    else {
      void sizing.then(() => {
        // Another connection may have come meanwhile, which is asked too.
        if (opening === this.#opening) this.#begin()
      })
    }
  }

  /** Null when there is nothing to ask: a connection is asked for a size once. */
  #take(): Promise<void> | null {
    const [grid, on] = [this.#room, this.#connection()]
    if (!grid || !on) return null
    const before = this.#asked
    if (before && before.on === on && before.standing !== 'asking' && same(grid, before.grid)) return null
    const asked: Asked = { grid, on, standing: 'asking' }
    this.#asked = asked
    return this.#host.request('session:takeSize', { hostSessionId: this.#session, ...grid }).then(
      () => {
        asked.standing = 'taken'
      },
      (error: unknown) => {
        asked.standing = 'lost'
        if (this.#asked !== asked || (error instanceof RequestFailed && error.kind === 'offline')) return
        this.#asked = null
        this.#canFit.set(false)
        this.#fits.set(false)
      }
    )
  }

  /** Null when there is nothing to give back. */
  #give(): Promise<void> | null {
    const asked = this.#asked
    this.#asked = null
    // The host took it back with the connection.
    if (!asked || asked.on !== this.#connection()) return null
    return this.#host.request('session:giveSize', { hostSessionId: this.#session }).then(
      () => {},
      () => {}
    )
  }

  #listen(): void {
    const listener = this.#listener()
    this.#current = listener
    const params = this.#typing ? { id: this.#session } : { id: this.#session, watch: true }
    const stream = this.#host.openStream('session:data', params, listener)
    this.#stream = stream
    // Those that cannot go now are not kept for a prompt they were not meant for.
    const keys = this.#keys.splice(0)
    if (this.#hasItsSize()) for (const each of keys) stream.write(each)
  }

  #stop(): void {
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
        // It waited for this connection, or was read on the one before.
        if (this.#fits.get() && this.#asked?.on !== this.#connection()) {
          this.#begin()
          return
        }
        const mine = ++turn
        begun = false
        sized = this.#askGrid().then((grid) => {
          if (isOver(mine)) return
          if (this.#wasTakenBack(grid)) this.#begin()
          else this.#grid = grid ?? this.#asked?.grid ?? this.#grid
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
        if (this.#wasTakenBack(grid) || !same(grid, this.#grid)) this.#begin()
      })
    })
  }

  /** Whether the session has another size than it was given here: someone typed elsewhere. */
  #wasTakenBack(grid: Grid | null): boolean {
    const asked = this.#asked
    if (asked?.standing !== 'taken' || asked.on !== this.#connection() || !grid || same(grid, asked.grid)) return false
    this.#asked = null
    this.#typing = false
    this.#fits.set(false)
    return true
  }

  #askGrid(): Promise<Grid | null> {
    return this.#host.request('session:size', { id: this.#session }).catch(() => null)
  }
}

const same = (a: Grid, b: Grid | null) => a.cols === b?.cols && a.rows === b.rows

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
