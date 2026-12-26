import type { Clock } from '../../runtime/ports'

export type Direction = 'up' | 'down' | 'left' | 'right'

/** How far from where it was put the finger gives an arrow, and how near to there it gives none, in dp. */
const LEAVES = 14
const RETURNS = 6
/** How much further along another axis the finger is before the arrow turns: a wobble near a diagonal does not. */
const TURNS = 1.4
/** How long after the first arrow they repeat, in ms, and how often then, from a finger that is near to one this far. */
const DELAY_MS = 300
const FAR = 70
/** Down a list each step is looked at, and along a line it is not. */
const PACES = { vertical: [130, 60], horizontal: [90, 35] } as const

/**
 * One key for the four arrows: hold it and slide. A flick is one arrow, one
 * that is held repeats, faster the further it is, and a tap is none.
 */
export class Stick {
  readonly #clock: Clock
  readonly #step: (direction: Direction) => void
  #direction: Direction | null = null
  #distance = 0
  #callOff: (() => void) | null = null

  constructor(clock: Clock, step: (direction: Direction) => void) {
    this.#clock = clock
    this.#step = step
  }

  /** The finger is `dx` right of and `dy` under where it was put, in dp. */
  move(dx: number, dy: number): void {
    this.#distance = Math.hypot(dx, dy)
    if (this.#distance < (this.#direction ? RETURNS : LEAVES)) {
      this.end()
      return
    }
    // Near the middle a finger's direction is chance.
    if (this.#direction && this.#distance < LEAVES) return
    const next = turned(this.#direction, dx, dy)
    if (next === this.#direction) return
    this.end()
    this.#direction = next
    this.#step(next)
    this.#callOff = this.#clock.after(DELAY_MS, () => this.#again(next))
  }

  /** The finger is gone, or back in the middle. */
  end(): void {
    this.#callOff?.()
    this.#callOff = null
    this.#direction = null
  }

  #again(direction: Direction): void {
    this.#step(direction)
    const [slow, fast] = PACES[isVertical(direction) ? 'vertical' : 'horizontal']
    const far = Math.min(1, Math.max(0, (this.#distance - LEAVES) / (FAR - LEAVES)))
    this.#callOff = this.#clock.after(slow + (fast - slow) * far, () => this.#again(direction))
  }
}

const isVertical = (direction: Direction) => direction === 'up' || direction === 'down'

function turned(before: Direction | null, dx: number, dy: number): Direction {
  const [across, down] = [Math.abs(dx), Math.abs(dy)]
  const lead = before === null ? 1 : TURNS
  const vertical = before !== null && isVertical(before) ? down * lead >= across : down > across * lead
  if (vertical) return dy < 0 ? 'up' : 'down'
  return dx < 0 ? 'left' : 'right'
}
