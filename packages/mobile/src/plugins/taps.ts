/** What the app knows of the user's touch when a page asks for something that needs one. */
export interface Touch {
  /** By the browser, of the wrapper's own window: the user acted in the page a moment ago. No page can say it for itself. */
  readonly active: boolean
  /** The native view's count of taps on it so far. */
  readonly taps: number
  /** When it was asked, in ms, by a clock that never goes back. */
  readonly at: number
}

/** The browser's own word for "a moment ago" lasts this long, so what is past it is another act. */
const ACT_MS = 5000

/**
 * Lets one thing through for each thing the user did. The browser says for
 * five seconds that the user acted, and a page could ask many times in them:
 * one use takes the act, until there is another tap or those seconds are over.
 */
export class Taps {
  #used: { readonly taps: number; readonly at: number } | null = null

  take({ active, taps, at }: Touch): boolean {
    if (!active) return false
    const used = this.#used
    if (used && taps <= used.taps && at - used.at <= ACT_MS) return false
    this.#used = { taps, at }
    return true
  }
}
