import type { Clock } from '../../runtime/ports'
import { Cell } from '../../runtime/store'
import {
  type HostRuntime,
  RequestFailed,
  type Store,
  type TerminalListener,
  type TerminalStream
} from '../../runtime/types'
import { type Grid, type Held, RESIZED_MS, same, UNSAID } from './size'
import { pastedAs, type Stroke, typedBy } from './strokes'
import { type Modes, type Wheel, wheeledBy } from './wheel'

type TerminalHost = Pick<HostRuntime, 'request' | 'openTerminal' | 'state'>

/** What the core says of the terminal it keeps. */
export interface CoreTerminal {
  /** Whether it has a screen. */
  isHeld(): boolean
  /** What its program asked of its keys and of the wheel. */
  modes(): Modes
}

/** The size a connection was asked to lay the session out at. It ends with the connection. */
interface Asked {
  readonly grid: Grid
  readonly on: object
  /** `lost`: no answer came. */
  standing: 'asking' | 'taken' | 'lost'
}

const encoder = new TextEncoder()

/** What was typed, and the connection it was typed for. */
interface Pressed {
  readonly bytes: Uint8Array
  readonly on: object | null
}

/** Those that are looked at or followed, which the app leaves together. */
const followed = new Set<LiveTerminal>()
let left: LiveTerminal[] = []

/** The app went to the background: nothing is followed from there. */
export function leaveTerminals(): void {
  left = [...followed]
  for (const each of left) each.leave()
}

/** The app is in front again. */
export function returnToTerminals(): void {
  for (const each of left.splice(0)) each.back()
}

/**
 * One session's terminal in the core: when it is followed, and at what size.
 * What the session writes goes to the core by itself.
 *
 * It is followed from the first look on, until the app goes to the background,
 * so that it is there at once when it is come back to. The session has the
 * phone's size while the user looks at it. Someone who types at another
 * computer takes that back, until the user types here or looks again.
 */
export class LiveTerminal {
  readonly #host: TerminalHost
  readonly #session: number
  readonly #clock: Clock
  readonly #core: CoreTerminal
  readonly #ended = new Cell(false)
  readonly #held = new Cell<Held | null>(null)
  readonly #fits = new Cell(false)
  /** Whether the host can lay it out for the phone. */
  #canFit = true
  #showing = false
  /** The largest screen that fits, or null until the view has said. */
  #room: Grid | null = null
  /** The size the host was last asked for here, until it is given back. */
  #asked: Asked | null = null
  #stream: TerminalStream | null = null
  /** Whose news is heard: the stream's there is, or that is being opened. */
  #listener: TerminalListener | null = null
  /** The size the core draws it at, or null until the stream was told. */
  #grid: Grid | null = null
  /** Whether keys went by this stream, whose size the session keeps until it is closed. */
  #typed = false
  #keys: Pressed[] = []
  /** The host ended it: it is not followed again before the app comes back to the front. */
  #over = false
  #waiting: (() => void) | null = null
  /** Counts the times it was left, so that what was to follow is not done after. */
  #leavings = 0

  constructor(host: TerminalHost, session: number, clock: Clock, core: CoreTerminal) {
    this.#host = host
    this.#session = session
    this.#clock = clock
    this.#core = core
  }

  /** Whether the host ended the stream, as when the session ended. */
  get ended(): Store<boolean> {
    return this.#ended
  }

  /** The screen there is, which may be of a while ago, or null when there is none. */
  get held(): Store<Held | null> {
    return this.#held
  }

  /** Whether the session is laid out for the phone. Not once someone types elsewhere, or on a host that cannot. */
  get fits(): Store<boolean> {
    return this.#fits
  }

  /** The user looks at it, or away. */
  look(on: boolean): void {
    if (on === this.#showing) return
    this.#showing = on
    this.#count()
    if (on) {
      // Others may have needed its memory while nothing followed it.
      if (!this.#core.isHeld()) this.#held.set(null)
      this.#fits.set(this.#canFit)
      this.#begin()
      return
    }
    this.#keys = []
    if (this.#asked || this.#typed) this.#giveBack()
  }

  /** What fits on the phone, which changes with the view and its text. */
  roomFor(grid: Grid): void {
    if (same(grid, this.#room)) return
    this.#room = grid
    if (this.#showing && this.#fits.get()) this.#lay()
  }

  type(stroke: Stroke): void {
    this.#send(typedBy(stroke, this.#core.modes()))
  }

  paste(text: string): void {
    if (text !== '') this.#send(pastedAs(text, this.#core.modes()))
  }

  /** Scrolls a full-screen program. It is nobody typing: the session keeps its size, and what cannot go now is dropped. */
  wheel(wheel: Wheel): void {
    const bytes = wheeledBy(wheel, this.#core.modes())
    if (this.#showing && !this.#over && bytes.length > 0) this.#stream?.write(bytes)
  }

  /** Types `text`. The session is laid out for the phone first, as whoever typed last has its size. */
  #send(text: string): void {
    if (!this.#showing || this.#over) return
    this.#keys.push({ bytes: encoder.encode(text), on: this.#connection() })
    if (!this.#canFit) {
      this.#flush()
      return
    }
    this.#fits.set(true)
    if (this.#asked?.standing === 'lost') this.#asked = null
    this.#lay()
  }

  /** Follows it no more, with the app in the background. Its screen stays. */
  leave(): void {
    this.#leavings++
    this.#over = false
    this.#keys = []
    this.#stop()
    void this.#give()
  }

  /** The app is in front again, and it may have been looked at when it went. */
  back(): void {
    if (!this.#showing) return
    this.#fits.set(this.#canFit)
    this.#begin()
  }

  /** The connection there is, as what is asked on it ends with it. Null while there is none. */
  #connection(): object | null {
    const state = this.#host.state.get()
    return state.state === 'online' ? state.welcome : null
  }

  #begin(): void {
    if (this.#over) return
    if (this.#fits.get()) this.#lay()
    else if (!this.#stream) this.#listen()
  }

  /** Has the session laid out for the phone, once for each connection and size, and then types what waits for that. */
  #lay(): void {
    const [grid, on] = [this.#room, this.#connection()]
    if (!grid) return
    if (!on) {
      // Those that cannot go now are not kept for a prompt they were not meant for.
      this.#keys = []
      if (!this.#stream) this.#listen()
      return
    }
    const before = this.#asked
    if (before?.on === on && same(grid, before.grid)) {
      if (before.standing !== 'asking') this.#laid()
      return
    }
    const asked: Asked = { grid, on, standing: 'asking' }
    this.#asked = asked
    if (this.#stream && this.#grid) {
      // First, as the session draws itself for its new size before the answer is here.
      this.#grid = grid
      this.#stream.resize(grid)
    } else {
      // It would begin with a screen of the size before.
      this.#stop()
    }
    void this.#host.request('session:takeSize', { hostSessionId: this.#session, ...grid }).then(
      () => {
        asked.standing = 'taken'
        if (this.#asked === asked) this.#laid()
      },
      (error: unknown) => {
        asked.standing = 'lost'
        if (this.#asked !== asked) return
        if (error instanceof RequestFailed && error.kind === 'offline') {
          this.#keys = []
          if (!this.#stream) this.#listen()
          return
        }
        this.#asked = null
        this.#canFit = false
        this.#fits.set(false)
        this.#listen()
        this.#flush()
      }
    )
  }

  #laid(): void {
    if (!this.#stream) this.#listen()
    if (this.#asked?.standing === 'taken') this.#flush()
  }

  /** Types what waits. A key goes out on the connection it was pressed for or not at all: a prompt on the next may be another. */
  #flush(): void {
    const now = this.#connection()
    for (const { bytes, on } of this.#keys.splice(0)) {
      if (on !== null && on === now && this.#stream?.write(bytes)) this.#typed = true
    }
  }

  /** Gives the session its own size back. The host does that for a client that typed once its stream is closed, so it begins again. */
  #giveBack(): void {
    const leavings = this.#leavings
    this.#stop()
    void this.#give().then(() => {
      if (leavings !== this.#leavings || this.#stream) return
      if (this.#showing) this.#begin()
      else if (this.#connection()) this.#listen()
    })
  }

  async #give(): Promise<void> {
    const asked = this.#asked
    this.#asked = null
    // The host took it back with the connection.
    if (!asked || asked.on !== this.#connection()) return
    await this.#host.request('session:giveSize', { hostSessionId: this.#session }).catch(() => {})
  }

  /** Follows the session. The screen there is stays until the next is whole. */
  #listen(): void {
    if (this.#over) return
    this.#stop()
    const listener = this.#newListener()
    this.#listener = listener
    // Not to watch only: the first key then goes by this stream.
    const stream = this.#host.openTerminal(
      { kind: 'session', id: this.#session },
      'session:data',
      { id: this.#session },
      listener
    )
    if (this.#listener !== listener) {
      stream.close()
      return
    }
    this.#stream = stream
    this.#count()
  }

  #stop(): void {
    this.#waiting?.()
    const stream = this.#stream
    this.#forget()
    stream?.close()
    if (this.#held.get()?.until === null) this.#held.set({ until: this.#clock.now() })
  }

  #forget(): void {
    this.#stream = null
    this.#listener = null
    this.#grid = null
    this.#typed = false
    this.#count()
  }

  #count(): void {
    if (this.#showing || this.#stream) followed.add(this)
    else followed.delete(this)
  }

  #newListener(): TerminalListener {
    let openings = 0
    const isOver = (opening: number) => opening !== openings || this.#listener !== listener
    const listener: TerminalListener = {
      opened: () => {
        const opening = ++openings
        this.#grid = null
        this.#typed = false
        // On a new connection it waits to be looked at.
        if (opening > 1 && !this.#showing) {
          this.#stop()
          return
        }
        if (this.#showing && this.#fits.get() && this.#asked?.on !== this.#connection()) {
          this.#stop()
          this.#lay()
          return
        }
        void this.#askGrid().then((grid) => {
          if (isOver(opening)) return
          this.#wasTakenBack(grid)
          this.#grid = grid ?? this.#asked?.grid ?? UNSAID
          this.#stream?.resize(this.#grid)
        })
      },
      shown: () => {
        if (this.#listener !== listener) return
        this.#ended.set(false)
        this.#held.set({ until: null })
      },
      wrote: async () => {
        const opening = openings
        await this.#wait(RESIZED_MS)
        if (isOver(opening) || this.#ended.get()) return
        // The host tells nobody that a session was resized, but one that was draws itself again.
        const grid = await this.#askGrid()
        if (isOver(opening) || !grid || !this.#grid || this.#asked?.standing === 'asking') return
        if (this.#wasTakenBack(grid) || !same(grid, this.#grid)) this.#listen()
      },
      ended: () => {
        if (this.#listener !== listener) return
        this.#over = true
        this.#keys = []
        this.#ended.set(true)
        this.#forget()
      },
      letGo: () => {
        if (this.#listener !== listener) return
        this.#forget()
        this.#held.set(null)
        if (this.#showing) this.#begin()
      }
    }
    return listener
  }

  /** Resolves after `ms`, or once it is followed no more. */
  #wait(ms: number): Promise<void> {
    this.#waiting?.()
    return new Promise((resolve) => {
      const done = () => {
        this.#waiting = null
        resolve()
      }
      const callOff = this.#clock.after(ms, done)
      this.#waiting = () => {
        callOff()
        done()
      }
    })
  }

  /** Whether the session has another size than it was given here: someone typed elsewhere. */
  #wasTakenBack(grid: Grid | null): boolean {
    const asked = this.#asked
    if (asked?.standing !== 'taken' || asked.on !== this.#connection() || !grid || same(grid, asked.grid)) return false
    this.#asked = null
    this.#fits.set(false)
    return true
  }

  #askGrid(): Promise<Grid | null> {
    return this.#host.request('session:size', { id: this.#session }).catch(() => null)
  }
}

const terminals = new WeakMap<object, Map<number, LiveTerminal>>()

/** The one terminal of a session, which outlives its page. */
export function terminalOf(host: HostRuntime, session: number, clock: Clock, core: CoreTerminal): LiveTerminal {
  let ofHost = terminals.get(host)
  if (!ofHost) terminals.set(host, (ofHost = new Map()))
  let terminal = ofHost.get(session)
  if (!terminal) ofHost.set(session, (terminal = new LiveTerminal(host, session, clock, core)))
  return terminal
}
