/** A clock stepped by hand, for the tests of what waits on one. */
import type { Clock } from './host'

export const START = 1_000_000

/** Lets everything already settled be told. */
export async function settle(): Promise<void> {
  for (let turn = 0; turn < 30; turn++) await Promise.resolve()
}

export class FakeClock implements Clock {
  #now = START
  #timers = new Set<{ at: number; ring: () => void }>()

  now(): number {
    return this.#now
  }

  after(ms: number, ring: () => void): () => void {
    const timer = { at: this.#now + ms, ring }
    this.#timers.add(timer)
    return () => {
      this.#timers.delete(timer)
    }
  }

  get waiting(): number {
    return this.#timers.size
  }

  /** Steps `ms` on, ringing each timer at its time. */
  async step(ms: number): Promise<void> {
    const end = this.#now + ms
    for (;;) {
      const [next] = [...this.#timers].filter(({ at }) => at <= end).sort((a, b) => a.at - b.at)
      if (!next) break
      this.#timers.delete(next)
      this.#now = next.at
      next.ring()
      await settle()
    }
    this.#now = end
    await settle()
  }
}
