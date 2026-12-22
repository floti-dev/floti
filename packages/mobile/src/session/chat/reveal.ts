import type { Clock } from '../../runtime/ports'
import { Cell } from '../../runtime/store'
import type { Store } from '../../runtime/types'

/** The slowest a unit is shown, and the longest everything that waits may take, in ms. */
export const UNIT_MS = 36
export const WHOLE_MS = 1_500
/** How often more is shown. */
const STEP_MS = 32

/** A block that arrived, and how much of it there is to show: none for one shown whole. */
export interface Arrival {
  readonly id: string
  readonly units: number
}

export interface Revealing {
  readonly id: string
  /** How many of its units are shown. */
  readonly units: number
}

/**
 * Shows what arrives as if it were typed: one block after another, at a pace
 * that has all of what waits shown within `WHOLE_MS` of the last arrival.
 */
export class Reveal {
  readonly #clock: Clock
  readonly #moved: () => void
  readonly #now = new Cell<Revealing | null>(null)
  #queue: Arrival[] = []
  /** Units shown of the first, with the part of the next one the time was enough for. */
  #shown = 0
  #pace = UNIT_MS
  #at = 0
  #stop: (() => void) | null = null

  /** `moved` is told when another block is the one being shown, or none is. */
  constructor(clock: Clock, moved: () => void) {
    this.#clock = clock
    this.#moved = moved
  }

  /** The block being shown now, or null when everything is. */
  get now(): Store<Revealing | null> {
    return this.#now
  }

  /** How many blocks wait behind the one being shown. */
  get waiting(): number {
    return Math.max(0, this.#queue.length - 1)
  }

  add(arrivals: readonly Arrival[]): void {
    if (this.#queue.length === 0) this.#at = this.#clock.now()
    this.#queue.push(...arrivals)
    const left = this.#queue.reduce((sum, { units }) => sum + units, -this.#shown)
    this.#pace = Math.min(UNIT_MS, WHOLE_MS / Math.max(1, left))
    this.#step()
  }

  /** Everything is shown. */
  finish(): void {
    this.#stop?.()
    this.#stop = null
    if (this.#queue.length === 0) return
    this.#queue = []
    this.#shown = 0
    this.#now.set(null)
    this.#moved()
  }

  #step(): void {
    this.#stop?.()
    this.#stop = null
    const now = this.#clock.now()
    this.#shown += (now - this.#at) / this.#pace
    this.#at = now
    let moved = false
    for (let first = this.#queue[0]; first && this.#shown >= first.units; first = this.#queue[0]) {
      this.#shown -= first.units
      this.#queue.shift()
      moved = true
    }
    const first = this.#queue[0]
    if (!first) this.#shown = 0
    // The first word is there at once.
    const units = Math.floor(this.#shown) + 1
    const held = this.#now.get()
    if (!first) this.#now.set(null)
    else if (held?.id !== first.id || held.units !== units) this.#now.set({ id: first.id, units })
    if (first) this.#stop = this.#clock.after(STEP_MS, () => this.#step())
    if (moved || held?.id !== first?.id) this.#moved()
  }
}
