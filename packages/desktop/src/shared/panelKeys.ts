import { isModifierPress, type KeyPress, type PaneEdge } from '@floti/core/types'

/**
 * The keys that follow the panels' key, in one table. Main reads them, in
 * whatever has the keyboard, and the window does what they say.
 */

export type PanelCommand =
  | { do: 'go' | 'move' | 'size'; edge: PaneEdge }
  | { do: 'split'; edge: 'right' | 'bottom' }
  | { do: 'zoom' }
  /** Puts the panel in the strip along the bottom, or all the others. */
  | { do: 'minimize' | 'minimizeOthers' }
  | { do: 'float' }
  | { do: 'close' }
  /** Gives the panels their places back while one is zoomed. */
  | { do: 'restore' }
  /** Opens the switcher, whatever is on show. */
  | { do: 'switch' }
  /** Goes to the next group or session, or the one before. It follows no other key. */
  | { do: 'cycle'; step: 1 | -1 }

/** Main to the window: whether the next key is the panels', and what the one just pressed asks for. */
export interface PanelKeysState {
  on: boolean
  command: PanelCommand | null
  /** The panel window that is to act on it, by its name. Absent for Floti's. */
  window?: string
  /** The panel window it was pressed in, where Floti's acts on it. */
  from?: string
}

/** Which of Floti's keys a new one is asked for: the panels', one that goes to another session, or the one held to talk. */
export type KeyKind = 'panel' | 'session' | 'speech'

/** Main to the window, while a new key is asked for. */
export interface PanelKeyHeard {
  /** The modifiers that are down, as `panelKey` writes them: `Ctrl+Alt+`, or empty. */
  held: string
  /** The key just pressed, when it cannot be the one asked for. */
  refused: string | null
}

/** The window to main: whether the keys after the panels' key have a panel to act on there, and what keeps them from it while they have not. The switcher and the keys that go to the next session need none, and only an `overlay` keeps them. */
export interface PanelKeysUsable {
  isUsable: boolean
  why?: 'page' | 'overlay' | 'no-panel'
  /** A panel window, by its name. Absent for Floti's. */
  window?: string
}

const ARROWS: Readonly<Record<string, PaneEdge>> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ArrowUp: 'top',
  ArrowDown: 'bottom'
}

const LETTERS: Readonly<Record<string, PanelCommand>> = {
  v: { do: 'split', edge: 'right' },
  h: { do: 'split', edge: 'bottom' },
  z: { do: 'zoom' },
  m: { do: 'minimize' },
  f: { do: 'float' },
  x: { do: 'close' },
  s: { do: 'switch' }
}

const SHIFTED: Readonly<Record<string, PanelCommand>> = {
  m: { do: 'minimizeOthers' }
}

/** The letter on the key: what it types, or, where an input method or another script has it, its place on the keyboard. */
const letterOf = ({ key, code }: KeyPress): string =>
  /^[a-z]$/i.test(key) ? key.toLowerCase() : (/^Key([A-Z])$/.exec(code)?.[1]?.toLowerCase() ?? '')

/**
 * What a key asks for after the panels' key, or null for nothing. Ctrl still
 * held from that key changes nothing; Shift and Alt say what an arrow does, and
 * Shift what M does.
 */
export function panelCommand(press: KeyPress): PanelCommand | null {
  if (isModifierPress(press)) return null
  if (press.code === 'Escape') return { do: 'restore' }
  const edge = ARROWS[press.code]
  if (edge !== undefined) {
    if (press.shift && press.alt) return null
    return { do: press.shift ? 'move' : press.alt ? 'size' : 'go', edge }
  }
  return press.alt ? null : ((press.shift ? SHIFTED : LETTERS)[letterOf(press)] ?? null)
}

/** Whether more of the same may follow with no new press of the panels' key: moving and sizing take several. */
export const staysOn = (command: PanelCommand | null): boolean => command?.do === 'move' || command?.do === 'size'
