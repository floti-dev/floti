/** What the app knows of the user's touch when a page asks for something that needs one. */
export interface Touch {
  /** By the browser, of the wrapper's own window: the user acted in the page a moment ago. No page can say it for itself. */
  readonly active: boolean
  /** When the wrapper heard the page ask, epoch ms: however late the app hears of it, this is when `active` was true. */
  readonly at: number
  /** When the native view last saw a tap on it, epoch ms by the same clock, or 0. */
  readonly tapped: number
}

/** The browser's own word for "a moment ago" lasts this long, so what is past it is another act. */
const ACT_MS = 5000

/**
 * Lets one thing through for each thing the user did. The browser says for
 * five seconds that the user acted, and a page could ask many times in them:
 * one use takes the act, until a tap after it or those seconds are over.
 */
export class Taps {
  #usedAt: number | null = null

  take({ active, at, tapped }: Touch): boolean {
    if (!active) return false
    const used = this.#usedAt
    const tappedSince = used !== null && tapped > used && tapped <= at
    if (used !== null && !tappedSince && Math.abs(at - used) <= ACT_MS) return false
    this.#usedAt = at
    return true
  }
}

/** A sheet that has just come up takes no answer: the tap was meant for what it covers. */
export const SETTLES_MS = 500
