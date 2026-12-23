import type { Clock } from '../runtime/ports'
import { Cell } from '../runtime/store'
import type { HostState, Store } from '../runtime/types'

/** How long nothing has to be under way before a host reads as waiting, so that a short wait flashes nothing, in ms. */
const STILL = 1_000

/** Whether a host reads as being tried, or as one that Try again is for. */
export class Retrying {
  readonly #trying: Cell<boolean>
  readonly #clock: Clock
  #callOff: (() => void) | null = null

  constructor(state: HostState, clock: Clock) {
    this.#trying = new Cell(state.state !== 'offline')
    this.#clock = clock
  }

  get trying(): Store<boolean> {
    return this.#trying
  }

  follow(state: HostState): void {
    if (state.state !== 'offline') {
      this.stop()
      this.#trying.set(true)
    } else if (this.#trying.get()) this.#callOff ??= this.#rest()
  }

  /** The user asked for a try. It is seen, even one that fails at once or has no network to go over. */
  pressed(): void {
    this.stop()
    this.#trying.set(true)
    this.#callOff = this.#rest()
  }

  stop(): void {
    this.#callOff?.()
    this.#callOff = null
  }

  #rest(): () => void {
    return this.#clock.after(STILL, () => {
      this.#callOff = null
      this.#trying.set(false)
    })
  }
}
