/**
 * Whether somebody is using Floti on this computer: input to its window while
 * that is in front. The hosts tell the user's phones of sessions only while
 * Floti was last used on a phone, so a window left in front with nobody at it
 * has to say nothing.
 *
 * Input is a key, a press or a turn of the wheel. The pointer's moves are not:
 * Chromium makes one up when what is under a still pointer changes. What an
 * agent does in a page is not either; the browser leaves that out itself
 * (`browser.ts`).
 */

/** How often it is said that somebody still is. */
export const USED_EVERY_MS = 60_000

export interface LastUse {
  /** An input event of type `type` reached the window or a page in it. */
  input(type: string): void
  /** The window came to the front. */
  front(): void
}

const COUNTS: ReadonlySet<string> = new Set(['keyDown', 'rawKeyDown', 'mouseDown', 'mouseWheel'])

export function createLastUse(deps: {
  now: () => number
  /** Whether the window is in front. */
  inFront: () => boolean
  /** Somebody is using Floti: at most once in `USED_EVERY_MS`, and at once when the window came to the front. */
  used: () => void
}): LastUse {
  let said: number | null = null
  return {
    input(type) {
      if (!COUNTS.has(type) || !deps.inFront()) return
      const at = deps.now()
      if (said !== null && Math.abs(at - said) < USED_EVERY_MS) return
      said = at
      deps.used()
    },
    front() {
      said = null
    }
  }
}
