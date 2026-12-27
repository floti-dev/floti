import type { Clock } from '../../runtime/ports'
import { Cell } from '../../runtime/store'
import {
  type HostRuntime,
  RequestFailed,
  type Store,
  type TerminalId,
  type TerminalListener,
  type TerminalStream
} from '../../runtime/types'
import { follow, giveSize, takeSize } from './calls'
import { type Grid, type Held, same } from './size'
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
  /** Whether the terminal has had it since. */
  seen: boolean
  /** Another computer's size stands over it, and it returns as that is given back. */
  covered: boolean
}

/** How long what was typed has to go out on leaving, in ms: a program that reads none of it takes it never. */
export const DRAINS_MS = 5_000

const encoder = new TextEncoder()

/** What something types into a program of these modes. */
type Typed = (modes: Modes) => string

/** What was typed, and the connection it was typed for. */
interface Pressed {
  readonly on: object | null
  /** Null for nothing, and undefined while it is still on its way here, which holds back what was typed after it. */
  typed: Typed | null | undefined
}

/** How many are followed beside the one that is looked at: the last that were. */
export const FOLLOWED_BESIDE = 3

/** Those that are looked at or followed, the last looked at last. The app leaves them together. */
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
 * One terminal in the core, a session's or a plain one: when it is followed, and at what size.
 * What its program writes goes to the core by itself.
 *
 * It is followed from the first look on, until the app goes to the background
 * or a few others were looked at since, so that it is there at once when it is
 * come back to. It has the phone's size while the user looks at it. Someone who
 * types at another computer takes that back, until the user types here or looks
 * again.
 */
export class LiveTerminal {
  readonly #host: TerminalHost
  readonly #id: TerminalId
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
  /** The size the session has, or null until the stream said. */
  #grid: Grid | null = null
  /** Whether keys went by this stream, whose size the session keeps until it is closed. */
  #typed = false
  #keys: Pressed[] = []
  /** The host ended it: it is not followed again before the app comes back to the front. */
  #over = false
  /** Whether this stream has said what the program asked of its keys. */
  #ready = false
  /** The size waits for the connection to be sure of itself again. */
  #unlaid = false
  /** The size is being given back by a new stream, which nothing goes ahead of. */
  #giving = false
  /** Left with the app in the background, or for others. */
  #away = false

  constructor(host: TerminalHost, id: TerminalId, clock: Clock, core: CoreTerminal) {
    this.#host = host
    this.#id = id
    this.#clock = clock
    this.#core = core
    // By then whatever connection there is has begun its streams.
    host.state.subscribe(() => queueMicrotask(() => this.#layLate()))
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
      this.#away = false
      // Others may have needed its memory while nothing followed it.
      if (!this.#core.isHeld()) this.#held.set(null)
      this.#fits.set(this.#canFit)
      this.#begin()
      return
    }
    this.#keys = []
    this.#giveBack()
  }

  /** What fits on the phone, which changes with the view and its text. */
  roomFor(grid: Grid): void {
    // What says that the host is away takes some of the room, and goes as it is back.
    if (same(grid, this.#room) || (this.#room && !this.#connection())) return
    this.#room = grid
    if (this.#showing && this.#fits.get()) this.#lay()
  }

  type(stroke: Stroke): void {
    this.#send((modes) => typedBy(stroke, modes))
  }

  /** Types `text` as it is, once it is here and before all that is typed after this. */
  typeLater(text: Promise<string>): void {
    this.#send(text.then((text) => (text === '' ? null : () => text)))
  }

  /** Pastes `text`. One that is still on its way has its place in the order from now on. */
  paste(text: string | Promise<string>): void {
    const typed = (text: string): Typed | null => (text === '' ? null : (modes) => pastedAs(text, modes))
    this.#send(typeof text === 'string' ? typed(text) : text.then(typed))
  }

  /** Scrolls a full-screen program. It is nobody typing: the session keeps its size, and what cannot go now is dropped. */
  wheel(wheel: Wheel): void {
    const modes = this.#core.modes()
    const bytes = wheeledBy(wheel, modes)
    if (!this.#showing || !this.#ready || bytes.length === 0) return
    // The host takes any report but this one for keys.
    if (this.#stream?.write(bytes) && modes.wheel !== 'sgr') this.#typed = true
  }

  /** Types it. The session is laid out for the phone first, as whoever typed last has its size. */
  #send(typed: Typed | null | Promise<Typed | null>): void {
    if (!this.#showing || this.#over || typed === null) return
    const pressed: Pressed = { on: this.#connection(), typed: undefined }
    this.#keys.push(pressed)
    if (typeof typed === 'function') pressed.typed = typed
    else {
      const came = (typed: Typed | null) => {
        pressed.typed = typed
        this.#flush()
      }
      typed.then(came, () => came(null))
    }
    if (!this.#canFit) {
      this.#flush()
      return
    }
    this.#fits.set(true)
    if (this.#asked?.standing === 'lost') this.#asked = null
    this.#lay()
  }

  /** Follows it no more. Its screen stays. */
  leave(): void {
    this.#away = true
    this.#over = false
    this.#keys = []
    this.#giveBack()
  }

  /** The app is in front again, and it may have been looked at when it went. */
  back(): void {
    this.#away = false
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
    if (!grid || this.#giving) return
    this.#unlaid = !on
    if (!on) {
      // Those that cannot go now are not kept for a prompt they were not meant for.
      this.#keys = []
      if (!this.#stream) this.#listen()
      return
    }
    const before = this.#asked
    if (before?.on === on && !before.covered && same(grid, before.grid)) {
      if (before.standing !== 'asking') this.#laid()
      return
    }
    const asked: Asked = { grid, on, standing: 'asking', seen: same(grid, this.#grid), covered: false }
    this.#asked = asked
    // Without a stream it waits for the answer: it would begin with a screen of the size before.
    void takeSize(this.#host, this.#id, grid).then(
      () => {
        asked.standing = 'taken'
        if (this.#asked === asked) this.#laid()
        this.#hear()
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
        if (!this.#stream) this.#listen()
        this.#flush()
      }
    )
  }

  /** Lays it out where the connection was not sure of itself when that was due, and turned out to be good. */
  #layLate(): void {
    if (this.#unlaid && this.#connection() && this.#showing && this.#fits.get()) this.#lay()
  }

  #laid(): void {
    if (!this.#stream) this.#listen()
    this.#flush()
  }

  /**
   * Types what waits, once the program has the phone's size and has said how it
   * takes its keys. A key goes out on the connection it was pressed for or not
   * at all: a prompt on the next may be another.
   */
  #flush(): void {
    const now = this.#connection()
    if (!this.#stream || !this.#ready) return
    if (this.#canFit && (this.#asked?.standing !== 'taken' || this.#asked.covered)) return
    for (let next = this.#keys[0]; next?.typed !== undefined; next = this.#keys[0]) {
      this.#keys.shift()
      if (!next.typed || next.on === null || next.on !== now) continue
      if (this.#stream.write(encoder.encode(next.typed(this.#core.modes())))) this.#typed = true
    }
  }

  /**
   * Gives the session its own size back. The host does that for a client that
   * typed once its stream is closed, so it begins again, after all that was
   * typed has gone: the host drops the rest of a stream as the next one opens.
   */
  #giveBack(): void {
    const asked = this.#asked
    this.#asked = null
    this.#unlaid = false
    const stream = this.#stream
    if (!this.#typed || !stream) {
      if (this.#away) this.#stop()
      void this.#give(asked)
      return
    }
    this.#giving = true
    this.#stop()
    const { promise, resolve } = Promise.withResolvers<void>()
    const callOff = this.#clock.after(DRAINS_MS, resolve)
    stream.closed().then(resolve, resolve)
    void promise
      .then(() => {
        callOff()
        return this.#give(asked)
      })
      .then(() => {
        this.#giving = false
        if (this.#away) return
        if (this.#showing) this.#begin()
        else if (this.#connection()) this.#listen()
      })
  }

  /** Gives back what was asked for, whatever stands over it. */
  async #give(asked: Asked | null): Promise<void> {
    const now = this.#connection()
    // The host took it back with the connection. One that is not sure of itself may still be the same.
    if (!asked || (now && asked.on !== now)) return
    await giveSize(this.#host, this.#id).catch(() => {})
  }

  /** Follows the session. The screen there is stays until the next is whole. */
  #listen(): void {
    if (this.#over || this.#giving) return
    this.#stop()
    const listener = this.#newListener()
    this.#listener = listener
    // Not to watch only: the first key then goes by this stream.
    const stream = follow(this.#host, this.#id, listener)
    if (this.#listener !== listener) {
      stream.close()
      return
    }
    this.#stream = stream
    this.#count()
    this.#flush()
  }

  #stop(): void {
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
    this.#ready = false
    this.#count()
  }

  #count(): void {
    if (this.#showing) followed.delete(this)
    if (!this.#showing && !this.#stream) {
      followed.delete(this)
      return
    }
    followed.add(this)
    const beside = [...followed].filter((each) => !each.#showing)
    for (const each of beside.slice(0, -FOLLOWED_BESIDE)) each.leave()
  }

  #newListener(): TerminalListener {
    let openings = 0
    const listener: TerminalListener = {
      opened: () => {
        openings++
        this.#grid = null
        this.#typed = false
        this.#ready = false
        // On a new connection it waits to be looked at.
        if (openings > 1 && !this.#showing) {
          this.#stop()
          return
        }
        const on = this.#connection()
        if (!this.#showing || !this.#fits.get() || this.#asked?.on === on) return
        this.#unlaid = !on
        if (!on) return
        this.#stop()
        this.#lay()
      },
      shown: () => {
        if (this.#listener !== listener) return
        this.#ended.set(false)
        this.#held.set({ until: null })
      },
      ready: () => {
        if (this.#listener !== listener) return
        this.#ready = true
        this.#flush()
      },
      sized: (grid) => {
        if (this.#listener !== listener) return
        this.#grid = grid
        this.#hear()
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

  /** Learns from the size there is whether someone typed elsewhere since the session was laid out for the phone. */
  #hear(): void {
    const asked = this.#asked
    if (!asked || !this.#grid) return
    if (same(asked.grid, this.#grid)) {
      asked.seen = true
      if (!asked.covered) return
      asked.covered = false
      this.#fits.set(this.#showing)
    } else if (asked.seen && asked.standing === 'taken') {
      asked.covered = true
      this.#fits.set(false)
    }
  }
}

const terminals = new WeakMap<object, Record<TerminalId['kind'], Map<number, LiveTerminal>>>()

/** The one there is of `id`, which outlives its page. */
export function terminalOf(host: HostRuntime, id: TerminalId, clock: Clock, core: CoreTerminal): LiveTerminal {
  let ofHost = terminals.get(host)
  if (!ofHost) terminals.set(host, (ofHost = { session: new Map(), plain: new Map() }))
  const ofKind = ofHost[id.kind]
  let terminal = ofKind.get(id.id)
  if (!terminal) ofKind.set(id.id, (terminal = new LiveTerminal(host, id, clock, core)))
  return terminal
}

/** Lets go of the one there is of `id`, whose number the host gave to another. */
export function forgetTerminal(host: HostRuntime, id: TerminalId): void {
  const ofKind = terminals.get(host)?.[id.kind]
  ofKind?.get(id.id)?.leave()
  ofKind?.delete(id.id)
}
