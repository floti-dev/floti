import { Cell } from '../../runtime/store'
import type { Store } from '../../runtime/types'

export interface OpeningView {
  /** Whether the user has it open, from the moment it is pressed. */
  readonly open: boolean
  /** Whether what is under the line is there: it stays until it has closed. */
  readonly there: boolean
  /** Counts what was put there, so each is new and says its height. */
  readonly body: number
}

export interface OpeningPorts {
  /** Moves it to open (1) or shut (0), or puts it there at once. A new move takes the place of the last. */
  readonly move: (to: 0 | 1, atOnce: boolean) => void
  /** Told true when it leaves its rest, and false when it is at rest again: in turns, always. */
  readonly moving: (on: boolean) => void
}

/** Where a line that opens is between shut and open, however it is pressed. */
export class Opening {
  readonly #ports: OpeningPorts
  readonly #view: Cell<OpeningView>
  /** `measuring`: what is under it is there, and its height is not known yet. */
  #phase: 'shut' | 'measuring' | 'opening' | 'open' | 'closing'
  #atOnce = false

  constructor(open: boolean, ports: OpeningPorts) {
    this.#ports = ports
    this.#phase = open ? 'open' : 'shut'
    this.#view = new Cell<OpeningView>({ open, there: open, body: 0 })
  }

  get view(): Store<OpeningView> {
    return this.#view
  }

  /** The line was pressed. `atOnce`: for a user who asked for less motion. */
  press(atOnce: boolean): void {
    const { body } = this.#view.get()
    const rested = this.#phase === 'open' || this.#phase === 'shut'
    if (rested) this.#ports.moving(true)
    this.#atOnce = atOnce
    switch (this.#phase) {
      case 'shut':
        this.#phase = 'measuring'
        this.#view.set({ open: true, there: true, body: body + 1 })
        return
      case 'closing':
        this.#view.set({ open: true, there: true, body })
        this.#go(1)
        return
      case 'measuring':
        // It never began to open.
        this.#rest(0)
        return
      default:
        this.#view.set({ open: false, there: true, body })
        this.#go(0)
    }
  }

  /** What is under it said its height, as it does whenever that changes. */
  measured(): void {
    if (this.#phase === 'measuring') this.#go(1)
  }

  /** A move came to its end. One that another took the place of may still say so, and is not heard. */
  arrived(at: 0 | 1): void {
    if (this.#phase === (at === 1 ? 'opening' : 'closing')) this.#rest(at)
  }

  /** What is under it has its whole height, which is how one opened at once has arrived. */
  grown(): void {
    if (this.#atOnce) this.arrived(1)
  }

  /** The line is no longer drawn. */
  gone(): void {
    if (this.#phase === 'open' || this.#phase === 'shut') return
    this.#phase = this.#view.get().open ? 'open' : 'shut'
    this.#ports.moving(false)
  }

  #go(to: 0 | 1): void {
    this.#phase = to === 1 ? 'opening' : 'closing'
    this.#ports.move(to, this.#atOnce)
    // An open one has its height only once it is laid out.
    if (this.#atOnce && to === 0) this.#rest(0)
  }

  #rest(at: 0 | 1): void {
    this.#phase = at === 1 ? 'open' : 'shut'
    const { body } = this.#view.get()
    this.#view.set({ open: at === 1, there: at === 1, body })
    this.#ports.moving(false)
  }
}
