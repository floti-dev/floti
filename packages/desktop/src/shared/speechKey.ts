/**
 * The key that is held to talk, between main, which hears it in whatever has
 * the keyboard, and the window, which listens.
 */

/** Main to the window. */
export interface SpeechKeyTold {
  /**
   * The key went `down` or `up`. `other`: another key or the mouse was pressed
   * while it was down, so it was held for that. `left`: its window lost the
   * keyboard while it was down. `escape`: Escape was pressed while there is
   * something to throw away. `hidden`: the window was minimized or hidden, and
   * shows no more that Floti listens. `away`: the computer goes to sleep or
   * was locked, whichever window it is.
   */
  did: 'down' | 'up' | 'other' | 'left' | 'escape' | 'hidden' | 'away'
  /** The panel window it is about, by its name. Absent for Floti's. */
  window?: string
}

/** The window to main. */
export interface SpeechKeyNow {
  /** The windows where a press of the key is Floti's, by their names, null for Floti's own. */
  takesKey: readonly (string | null)[]
  /** Floti listens or writes, which Escape throws away. */
  isOn: boolean
}
