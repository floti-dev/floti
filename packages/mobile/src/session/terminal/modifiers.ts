import type { Clock } from '../../runtime/ports'
import { Cell } from '../../runtime/store'
import type { Store } from '../../runtime/types'
import type { Held } from './strokes'

export type Modifier = 'ctrl' | 'alt' | 'shift'

/** `once`: for the next key. `locked`: until it is tapped again. */
export type Standing = 'off' | 'once' | 'locked'

export type Standings = Readonly<Record<Modifier, Standing>>

const NONE: Standings = { ctrl: 'off', alt: 'off', shift: 'off' }

/** Two taps this close lock a modifier, in ms. */
export const LOCKS_MS = 400

/** Ctrl, Alt and Shift on the key bar, which stay down for the key that follows. */
export class Modifiers {
  readonly #clock: Pick<Clock, 'now'>
  readonly #standings = new Cell(NONE)
  #tapped: { which: Modifier; at: number } | null = null

  constructor(clock: Pick<Clock, 'now'>) {
    this.#clock = clock
  }

  get standings(): Store<Standings> {
    return this.#standings
  }

  tap(which: Modifier): void {
    const now = this.#clock.now()
    const again = this.#tapped?.which === which && now - this.#tapped.at <= LOCKS_MS
    const before = this.#standings.get()[which]
    const next = before === 'off' ? 'once' : before === 'once' && again ? 'locked' : 'off'
    this.#tapped = next === 'once' ? { which, at: now } : null
    this.#set({ ...this.#standings.get(), [which]: next })
  }

  /** What is down for the key that is typed now, which lets go of those that are down for one. */
  take(): Held {
    const now = this.#standings.get()
    if (now === NONE) return {}
    const kept = (standing: Standing): Standing => (standing === 'once' ? 'off' : standing)
    this.#set({ ctrl: kept(now.ctrl), alt: kept(now.alt), shift: kept(now.shift) })
    this.#tapped = null
    return { ctrl: now.ctrl !== 'off', alt: now.alt !== 'off', shift: now.shift !== 'off' }
  }

  /** Lets go of all but those of `there`, which can be let go of by hand. */
  keep(there: readonly Modifier[]): void {
    const now = this.#standings.get()
    const kept = (which: Modifier): Standing => (there.includes(which) ? now[which] : 'off')
    this.#set({ ctrl: kept('ctrl'), alt: kept('alt'), shift: kept('shift') })
  }

  #set({ ctrl, alt, shift }: Standings): void {
    const isNone = ctrl === 'off' && alt === 'off' && shift === 'off'
    this.#standings.set(isNone ? NONE : { ctrl, alt, shift })
  }
}
