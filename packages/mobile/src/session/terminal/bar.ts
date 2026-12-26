import type { IconName } from '../../components/glyphs'
import type { Modifier } from './modifiers'
import type { Stroke } from './strokes'

/** A key of the bar: what it is called on it and by a screen reader, and what it does. */
export interface BarKey {
  readonly id: string
  readonly label: string
  /** Drawn in the label's place. */
  readonly icon?: IconName
  readonly name: string
  readonly does: Stroke | { readonly holds: Modifier } | 'paste' | 'arrange' | 'message'
  /** Whether holding it goes on. */
  readonly repeats?: boolean
}

const text = (id: string, name: string): BarKey => ({ id, label: id, name, does: { text: id } })
const control = (letter: string): BarKey => ({
  id: `^${letter}`,
  label: `^${letter}`,
  name: `Control ${letter}`,
  does: { text: letter.toLowerCase(), ctrl: true }
})
const arrow = (key: 'up' | 'down' | 'left' | 'right', label: string, name: string): BarKey => ({
  id: key,
  label,
  icon: key,
  name,
  does: { key },
  repeats: true
})

/** Those that answer a prompt, which are always there. */
export const ANSWERS: readonly BarKey[] = [
  text('1', '1'),
  text('2', '2'),
  text('3', '3'),
  text('y', 'Y'),
  text('n', 'N'),
  { id: 'escape', label: 'esc', name: 'Escape', does: { key: 'escape' } },
  { id: 'enter', label: '⏎', icon: 'enter', name: 'Enter', does: { key: 'enter' } }
]

/** Those the user arranges, as they come. */
const FIRST: readonly BarKey[] = [
  { id: 'tab', label: 'tab', name: 'Tab', does: { key: 'tab' } },
  { id: 'ctrl', label: 'ctrl', name: 'Control', does: { holds: 'ctrl' } },
  arrow('up', '↑', 'Up'),
  arrow('down', '↓', 'Down'),
  control('C'),
  { id: 'paste', label: 'paste', icon: 'paste', name: 'Paste', does: 'paste' },
  { id: 'backtab', label: 'shift tab', icon: 'backtab', name: 'Shift Tab', does: { key: 'tab', shift: true } },
  { id: 'alt', label: 'alt', name: 'Alt', does: { holds: 'alt' } },
  { id: 'shift', label: 'shift', name: 'Shift', does: { holds: 'shift' } },
  arrow('left', '←', 'Left'),
  arrow('right', '→', 'Right'),
  text('/', 'Slash'),
  text('-', 'Dash'),
  text('|', 'Bar'),
  text('~', 'Tilde'),
  text('@', 'At'),
  text('!', 'Exclamation mark')
]

const MORE: readonly BarKey[] = [
  text('#', 'Hash'),
  text('$', 'Dollar'),
  text('&', 'And'),
  text('*', 'Star'),
  text('_', 'Underscore'),
  text(':', 'Colon'),
  text(';', 'Semicolon'),
  text('.', 'Dot'),
  text('"', 'Quote'),
  text("'", 'Apostrophe'),
  text('`', 'Backtick'),
  text('\\', 'Backslash'),
  text('=', 'Equals'),
  text('<', 'Less than'),
  text('>', 'Greater than'),
  text('(', 'Open parenthesis'),
  text(')', 'Close parenthesis'),
  text('[', 'Open bracket'),
  text(']', 'Close bracket'),
  text('{', 'Open brace'),
  text('}', 'Close brace'),
  ...[...'DRZLOTBAEUW'].map(control),
  { id: 'home', label: 'home', name: 'Home', does: { key: 'home' } },
  { id: 'end', label: 'end', name: 'End', does: { key: 'end' } },
  { id: 'pageup', label: 'pgup', name: 'Page up', does: { key: 'pageup' }, repeats: true },
  { id: 'pagedown', label: 'pgdn', name: 'Page down', does: { key: 'pagedown' }, repeats: true },
  { id: 'backspace', label: '⌫', icon: 'erase', name: 'Backspace', does: { key: 'backspace' }, repeats: true },
  { id: 'delete', label: 'del', name: 'Delete', does: { key: 'delete' }, repeats: true },
  ...([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] as const).map(
    (n): BarKey => ({ id: `f${n}`, label: `f${n}`, name: `F${n}`, does: { key: `f${n}` } })
  )
]

const ALL = new Map([...FIRST, ...MORE].map((key) => [key.id, key]))

/** The ids of the keys on the bar, in their order. */
export type Arrangement = readonly string[]

export const AS_IT_COMES: Arrangement = FIRST.map(({ id }) => id)

/** The keys of `arrangement`. One this version does not have is left out. */
export const keysOf = (arrangement: Arrangement): BarKey[] =>
  arrangement.flatMap((id) => ALL.get(id) ?? [])

/** The modifiers `arrangement` has a key for. */
export const heldBy = (arrangement: Arrangement): Modifier[] =>
  keysOf(arrangement).flatMap(({ does }) => (typeof does === 'object' && 'holds' in does ? does.holds : []))

/** Those that can be added to it. */
export const othersThan = (arrangement: Arrangement): BarKey[] =>
  [...ALL.values()].filter(({ id }) => !arrangement.includes(id))

/** `keys` as many at a time as are in sight at once. */
export const pagesOf = (keys: readonly BarKey[], most: number): readonly (readonly BarKey[])[] =>
  Array.from({ length: Math.ceil(keys.length / most) }, (_, page) => keys.slice(page * most, (page + 1) * most))

/** `id` one place earlier, or later. */
export function moved(arrangement: Arrangement, id: string, by: -1 | 1): Arrangement {
  const at = arrangement.indexOf(id)
  const other = arrangement[at + by]
  if (at < 0 || other === undefined) return arrangement
  return arrangement.map((each) => (each === id ? other : each === other ? id : each))
}
