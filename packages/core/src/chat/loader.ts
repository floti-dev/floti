import type { Most } from './box'
import { type Drawn, RequestFailed, type Store } from './host'
import { Limited } from './limited'
import { Cell } from './store'

/** Whether a picture's host is there: another object at each change, with what it said as it was joined. */
export interface HostStanding {
  readonly state: string
  readonly welcome?: unknown
}

/** One picture of a conversation: its block's, by its place there. */
export interface PictureAt {
  readonly sessionId: number
  readonly blockId: string
  readonly index: number
}

export type Shown<P extends Drawn = Drawn> =
  /** It is on its way, or will be once it is wanted and its host is there. */
  | { readonly state: 'waiting' }
  | { readonly state: 'shown'; readonly picture: P }
  /** It cannot be shown. `reason` is a sentence. */
  | { readonly state: 'refused'; readonly reason: string }

export interface LoaderPorts<P extends Drawn, At> {
  /** What a picture is known by: another for each. */
  readonly nameOf: (at: At) => string
  /** Asks the host for the piece from `offset` on. Rejects with `RequestFailed`. */
  readonly ask: (at: At, offset: number) => Promise<{ readonly totalBytes: number; readonly body: Uint8Array }>
  readonly state: Store<HostStanding>
  readonly decode: (bytes: Uint8Array, most: Most) => Promise<P>
}

/** How many are read from a host at a time. */
const AT_ONCE = 3
/** The most a host gives of one, which it is held to. */
const MOST_BYTES = 10 * 1024 * 1024
/** How much is kept of pictures nobody looks at: decoded, and as they came. */
const KEPT_DRAWN = 32 * 1024 * 1024
const KEPT_BYTES = 24 * 1024 * 1024

const UNREADABLE = 'The picture could not be shown.'
const WAITING = { state: 'waiting' } as const

interface Entry<P extends Drawn, At> {
  readonly key: string
  readonly at: At
  readonly most: Most
  readonly shown: Cell<Shown<P>>
  /** How many look at it. */
  wanted: number
  loading: boolean
  /** How the host stood as it was cut off. It is not asked again until that has changed. */
  cutOff: HostStanding | null
}

/**
 * Pictures of one host, such as its conversations': read when somebody looks, a
 * few at a time, and kept in memory alone, up to a limit.
 */
export class Loader<P extends Drawn, At = PictureAt> {
  readonly #ports: LoaderPorts<P, At>
  readonly #entries = new Map<string, Entry<P, At>>()
  /** Decoded, and nobody looks. */
  readonly #idle = new Limited<P>(KEPT_DRAWN, (picture, key) => {
    this.#entries.get(key)?.shown.set(WAITING)
    picture.release()
  })
  readonly #bytes = new Limited<Uint8Array>(KEPT_BYTES)
  #loading = 0
  /** What the host said as the connection there is, or the last one, was made. */
  #welcome: unknown

  constructor(ports: LoaderPorts<P, At>) {
    this.#ports = ports
    const welcomed = () => {
      const now = ports.state.get()
      return now.state === 'online' ? now.welcome : this.#welcome
    }
    this.#welcome = welcomed()
    ports.state.subscribe(() => {
      const welcome = welcomed()
      const reconnected = welcome !== this.#welcome
      this.#welcome = welcome
      // The host may have by now what it had not.
      for (const { shown } of reconnected ? this.#entries.values() : []) {
        if (shown.get().state === 'refused') shown.set(WAITING)
      }
      this.#pump()
    })
  }

  /** How it stands, whether anybody looks at it or not. */
  shown(at: At, most: Most): Store<Shown<P>> {
    return this.#entry(at, most).shown
  }

  /** Somebody looks at it, until they call what this answers. */
  want(at: At, most: Most): () => void {
    const entry = this.#entry(at, most)
    if (entry.wanted++ === 0) {
      this.#idle.take(entry.key)
      // The last to be looked at is the first to be read.
      this.#entries.delete(entry.key)
      this.#entries.set(entry.key, entry)
      this.#pump()
    }
    let looking = true
    return () => {
      if (!looking) return
      looking = false
      if (--entry.wanted === 0) this.#rest(entry)
    }
  }

  #entry(at: At, most: Most): Entry<P, At> {
    const key = JSON.stringify([this.#ports.nameOf(at), most.width, most.height, most.pixels])
    let entry = this.#entries.get(key)
    if (!entry) {
      entry = { key, at, most, shown: new Cell<Shown<P>>(WAITING), wanted: 0, loading: false, cutOff: null }
      this.#entries.set(key, entry)
    }
    return entry
  }

  /** Keeps one nobody looks at, for as long as there is room. */
  #rest({ key, shown }: Entry<P, At>): void {
    const now = shown.get()
    if (now.state === 'shown') this.#idle.put(key, now.picture, now.picture.width * now.picture.height * 4)
  }

  #pump(): void {
    const now = this.#ports.state.get()
    if (now.state !== 'online') return
    const waiting = [...this.#entries.values()].filter(
      ({ wanted, loading, shown, cutOff }) =>
        wanted > 0 && !loading && cutOff !== now && shown.get().state === 'waiting'
    )
    while (this.#loading < AT_ONCE) {
      const entry = waiting.pop()
      if (!entry) return
      void this.#load(entry)
    }
  }

  async #load(entry: Entry<P, At>): Promise<void> {
    const now = this.#ports.state.get()
    entry.loading = true
    this.#loading++
    try {
      const bytes = await this.#read(entry)
      if (!bytes) return
      const picture = await this.#ports.decode(bytes, entry.most)
      entry.shown.set({ state: 'shown', picture })
      if (entry.wanted === 0) this.#rest(entry)
    } catch (error) {
      const kind = error instanceof RequestFailed ? error.kind : null
      if (kind === 'offline') entry.cutOff = now
      else entry.shown.set({ state: 'refused', reason: kind === 'refused' ? (error as Error).message : UNREADABLE })
    } finally {
      entry.loading = false
      this.#loading--
      this.#pump()
    }
  }

  /** All its bytes, or null when nobody looks at it any more. */
  async #read(entry: Entry<P, At>): Promise<Uint8Array | null> {
    const { at } = entry
    const key = this.#ports.nameOf(at)
    const kept = this.#bytes.get(key)
    if (kept) return kept
    let read = new Uint8Array(0)
    for (;;) {
      const { totalBytes, body } = await this.#ports.ask(at, read.length)
      if (read.length === 0 && totalBytes <= MOST_BYTES) read = new Uint8Array(totalBytes).subarray(0, 0)
      const length = read.length + body.length
      // One that changed as it was read is not the picture it was.
      if (body.length === 0 || length > totalBytes || totalBytes !== read.buffer.byteLength) throw new Error('bad pieces')
      const whole = new Uint8Array(read.buffer, 0, length)
      whole.set(body, read.length)
      read = whole
      if (length === totalBytes) {
        this.#bytes.put(key, read, length)
        return read
      }
      if (entry.wanted === 0) return null
    }
  }
}
