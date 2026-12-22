import type { Clock } from '../../runtime/ports'
import { Cell } from '../../runtime/store'
import { type HostRuntime, RequestFailed, type Store, type Stream, type StreamListener } from '../../runtime/types'
import { type Grid, giveSize, takeSize } from '../turns'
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

/**
 * One session's screen on its way to the terminal's page: its size, then its
 * bytes, at the pace the page draws them. It watches, so the session takes no
 * keys and no size from it, until the user fits it to the phone or presses a
 * key. The session then has the phone's size until this is closed, or until
 * someone types at another computer.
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
  readonly #fits = new Cell(false)
  readonly #canFit = new Cell(true)
  /** The largest screen that fits, or null until the page has said. */
  #room: Grid | null = null
  /** The size the host was asked for here and has not been given back. */
  #asked: Grid | null = null
  /** Whether the host has said yes to it. */
  #taken = false
  #showing = false
  /** Whether its stream carries keys. */
  #typing = false
  #keys: Uint8Array[] = []
  /** Counts the openings, so that what an earlier one waited for is let go. */
  #opening = 0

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
    const ready = this.#typing && (this.#fits.get() || !this.#canFit.get())
    if (ready && this.#stream) {
      this.#stream.write(keys)
      return
    }
    this.#keys.push(keys)
    if (ready) return
    this.#typing = true
    if (this.#canFit.get()) this.#fits.set(true)
    this.#begin()
  }

  /** Opens its stream, once the session has the size it is to have. */
  #begin(): void {
    this.#stop()
    const opening = ++this.#opening
    const fits = this.#fits.get()
    if (fits && !this.#room) return
    const sized = fits ? this.#take() : this.#give()
    if (!sized) this.#listen()
    else {
      void sized.then(() => {
        if (opening === this.#opening) this.#listen()
      })
    }
  }

  /** Null when the session has the phone's size already. */
  #take(): Promise<void> | null {
    const room = this.#room
    if (!room || (this.#taken && same(room, this.#asked))) return null
    this.#asked = room
    this.#taken = false
    return takeSize(this.#host, this.#session, room).then(
      () => {
        if (this.#asked === room) this.#taken = true
      },
      (error: unknown) => {
        if (this.#asked !== room) return
        this.#asked = null
        // Without a connection it is asked for again on the next.
        if (error instanceof RequestFailed && error.kind === 'offline') return
        this.#canFit.set(false)
        this.#fits.set(false)
      }
    )
  }

  /** Null when there is nothing to give back. */
  #give(): Promise<void> | null {
    if (!this.#asked) return null
    this.#letSizeGo()
    // A host that is away has it back already.
    return giveSize(this.#host, this.#session).then(
      () => {},
      () => {}
    )
  }

  #letSizeGo(): void {
    this.#asked = null
    this.#taken = false
  }

  #listen(): void {
    const at = { once: true }
    const listener = this.#listener(at)
    this.#current = listener
    const params = this.#typing ? { id: this.#session } : { id: this.#session, watch: true }
    const stream = this.#host.openStream('session:data', params, listener)
    at.once = false
    this.#stream = stream
    // One that cannot go now is not kept for a prompt it was not meant for.
    for (const keys of this.#keys.splice(0)) stream.write(keys)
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

  /** `at.once`: its stream opens on the connection the session's size was asked for on. */
  #listener(at: { readonly once: boolean }): StreamListener {
    let sized: Promise<void> = Promise.resolve()
    let turn = 0
    let begun = false
    const isOver = (mine: number) => mine !== turn || this.#current !== listener
    const listener: StreamListener = {
      opened: () => {
        this.#letGo()
        if (!at.once) {
          // The host gave the size back as the last connection ended.
          this.#letSizeGo()
          if (this.#fits.get()) {
            this.#begin()
            return
          }
        }
        const mine = ++turn
        begun = false
        sized = this.#askGrid().then((grid) => {
          if (isOver(mine)) return
          if (this.#wasTakenBack(grid)) this.#begin()
          else this.#grid = grid ?? this.#asked ?? this.#grid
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
    if (!this.#taken || !grid || same(grid, this.#asked)) return false
    this.#letSizeGo()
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
