import type { Clock } from '../../runtime/ports'
import { Cell } from '../../runtime/store'
import { type HostSession, RequestFailed, type Store } from '../../runtime/types'

/** How long after a stop the next is taken while the session still says it works, in ms. */
export const AGAIN_MS = 3_000

/** `held`: one was just asked for. `refused`: the host will not, as for a program with no key for it. */
export type StopStanding = 'ready' | 'held' | 'refused'

/** Whether Stop is there: while the agent works, and not while it asks something. */
export function offersStop(session: HostSession | null, live: boolean, standing: StopStanding): boolean {
  return live && session?.state === 'working' && standing !== 'refused'
}

/**
 * Stops a session's turns, one key for each: a second could mean something else
 * to its program, which may be done before the host says so.
 */
export class Stop {
  readonly #ask: () => Promise<{ interrupted: boolean }>
  readonly #clock: Clock
  readonly #standing = new Cell<StopStanding>('ready')
  #callOff: (() => void) | null = null
  /** Counts the turns, so that an answer about an earlier one holds nothing. */
  #turn = 0

  constructor(ask: () => Promise<{ interrupted: boolean }>, clock: Clock) {
    this.#ask = ask
    this.#clock = clock
  }

  get standing(): Store<StopStanding> {
    return this.#standing
  }

  press(): void {
    if (this.#standing.get() !== 'ready') return
    this.#standing.set('held')
    const turn = this.#turn
    this.#ask().then(
      ({ interrupted }) => {
        if (turn !== this.#turn) return
        if (interrupted) this.#callOff = this.#clock.after(AGAIN_MS, () => this.#ready())
        else this.#ready()
      },
      (error: unknown) => {
        if (error instanceof RequestFailed && error.kind === 'refused') this.#standing.set('refused')
        else if (turn === this.#turn) this.#ready()
      }
    )
  }

  /** The session does something else than it did. */
  turned(): void {
    this.#turn++
    this.#ready()
  }

  #ready(): void {
    this.#callOff?.()
    this.#callOff = null
    if (this.#standing.get() === 'held') this.#standing.set('ready')
  }
}
