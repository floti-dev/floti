import type { IconName } from '../../components/glyphs'

/** The keys under the terminal, those that answer a prompt first. */
export const KEYS = [
  { id: '1', label: '1', name: '1' },
  { id: '2', label: '2', name: '2' },
  { id: '3', label: '3', name: '3' },
  { id: 'enter', label: '⏎', icon: 'enter', name: 'Enter' },
  { id: 'up', label: '↑', icon: 'up', name: 'Up' },
  { id: 'down', label: '↓', icon: 'down', name: 'Down' },
  { id: 'escape', label: 'esc', name: 'Escape' },
  { id: 'y', label: 'y', name: 'Y' },
  { id: 'n', label: 'n', name: 'N' },
  { id: 'tab', label: 'tab', name: 'Tab' },
  { id: 'backtab', label: 'shift tab', icon: 'backtab', name: 'Shift Tab' },
  { id: 'left', label: '←', icon: 'left', name: 'Left' },
  { id: 'right', label: '→', icon: 'right', name: 'Right' },
  { id: 'interrupt', label: '^C', name: 'Control C' }
] as const satisfies readonly { id: string; label: string; icon?: IconName; name: string }[]

export type KeyId = (typeof KEYS)[number]['id']

const ARROWS: Partial<Record<KeyId, string>> = { up: 'A', down: 'B', right: 'C', left: 'D' }
const OTHERS: Partial<Record<KeyId, string>> = {
  enter: '\r',
  escape: '\x1b',
  tab: '\t',
  backtab: '\x1b[Z',
  interrupt: '\x03'
}

/** What a key types. `application`: the program asked for its arrows in application mode. */
export function bytesOf(key: KeyId, application: boolean): Uint8Array {
  const arrow = ARROWS[key]
  const text = arrow === undefined ? (OTHERS[key] ?? key) : `\x1b${application ? 'O' : '['}${arrow}`
  return Uint8Array.from(text, (letter) => letter.charCodeAt(0))
}
