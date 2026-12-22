import type { Clock } from '../runtime/ports'

/** The phone's own clock. */
export const clock: Clock = {
  now: () => Date.now(),
  after(ms, ring) {
    const timer = setTimeout(ring, ms)
    return () => clearTimeout(timer)
  }
}
