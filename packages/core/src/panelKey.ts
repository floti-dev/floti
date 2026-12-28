/**
 * The key that Floti takes for its panels, as the `panelKey` setting holds it:
 * the modifiers in a fixed order and then the physical key by its DOM `code`,
 * such as `Ctrl+Space` or `Ctrl+Shift+KeyB`. By `code`, because an input
 * method or another layout changes what the same key is called.
 */

export const DEFAULT_PANEL_KEY = 'Ctrl+Space'
/** On a Mac, where Ctrl+Space goes to the next input source. */
export const MAC_PANEL_KEY = 'Ctrl+Shift+Space'

/** The keys that go to the next session and the one before it, unless `nextSessionKey` and `previousSessionKey` have others. */
export const DEFAULT_NEXT_SESSION_KEY = 'Ctrl+Shift+ArrowDown'
export const DEFAULT_PREVIOUS_SESSION_KEY = 'Ctrl+Shift+ArrowUp'

/** The key the setting stands for: null is the standard one of the OS the window runs on. */
export const panelKeyIn = (setting: string | null, mac: boolean): string => setting ?? (mac ? MAC_PANEL_KEY : DEFAULT_PANEL_KEY)

/** A key press, as Electron and the DOM both can say it. */
export interface KeyPress {
  key: string
  code: string
  control: boolean
  shift: boolean
  alt: boolean
  meta: boolean
}

const MODIFIER_CODE = /^(?:Control|Shift|Alt|AltGraph|Meta|OS)(?:Left|Right)?$|^(?:CapsLock|NumLock|ScrollLock|Fn|FnLock)$/
const FUNCTION_KEY = /^F(?:[1-9]|1\d|2[0-4])$/
const ARROW = /^Arrow(?:Left|Right|Up|Down)$/
/** What every terminal needs, and Floti's own way through the panels: copy, end of input, suspend, paste and Tab. */
const NEEDED = /^(?:Ctrl|Meta)\+(?:Shift\+)?(?:Key[CDVZ]|Tab)$/
const CHORD = /^(Ctrl\+)?(Alt\+)?(Shift\+)?(Meta\+)?([A-Z][A-Za-z0-9]{0,30})$/

/** Keys that type a sign, by what they type on a US keyboard. */
const SIGNS: Readonly<Record<string, string>> = {
  ' ': 'Space',
  '`': 'Backquote',
  '-': 'Minus',
  '=': 'Equal',
  '[': 'BracketLeft',
  ']': 'BracketRight',
  '\\': 'Backslash',
  ';': 'Semicolon',
  "'": 'Quote',
  ',': 'Comma',
  '.': 'Period',
  '/': 'Slash'
}

/**
 * The physical key of a press. A program that passes the keyboard's keys on
 * by itself (dictation, a macro tool) can leave out which key it was, and
 * Chromium then has an empty `code`: it is told from what the key says. Empty
 * where that says nothing either.
 */
export function placeOf({ code, key }: Pick<KeyPress, 'code' | 'key'>): string {
  if (code !== '') return code
  if (/^[a-z]$/i.test(key)) return `Key${key.toUpperCase()}`
  if (/^\d$/.test(key)) return `Digit${key}`
  if (key.length === 1) return SIGNS[key] ?? ''
  return key === 'Unidentified' || key === 'Process' || key === 'Dead' ? '' : key
}

/** Whether the press is of a modifier or a lock alone. */
export const isModifierPress = ({ code }: Pick<KeyPress, 'code'>): boolean => MODIFIER_CODE.test(code)

/**
 * Whether `value` is a key that can be taken for the panels: one with Ctrl,
 * Alt or Meta held, or a function key, and none that terminals need. Escape
 * leaves the panels' keys and an arrow is one of them, so neither starts them.
 */
export const isPanelKey = (value: string): boolean => isSessionKey(value) && !ARROW.test(value.split('+').at(-1) ?? '')

/** Whether `value` is a key that can go to the next session or the one before it: one that can be the panels', or an arrow with Ctrl, Alt or Meta held. */
export function isSessionKey(value: string): boolean {
  const match = CHORD.exec(value)
  if (match === null) return false
  const [, control, alt, , meta, code] = match
  if (code === undefined || code === 'Escape' || NEEDED.test(value) || isModifierPress({ code })) return false
  return control !== undefined || alt !== undefined || meta !== undefined || FUNCTION_KEY.test(code)
}

/** The press as the setting writes it. */
export const panelKeyOf = ({ code, control, alt, shift, meta }: KeyPress): string =>
  `${control ? 'Ctrl+' : ''}${alt ? 'Alt+' : ''}${shift ? 'Shift+' : ''}${meta ? 'Meta+' : ''}${code}`

const KEY_NAMES: Readonly<Record<string, string>> = {
  ArrowLeft: '←',
  ArrowRight: '→',
  ArrowUp: '↑',
  ArrowDown: '↓',
  Backquote: '`',
  Minus: '-',
  Equal: '=',
  BracketLeft: '[',
  BracketRight: ']',
  Backslash: '\\',
  Semicolon: ';',
  Quote: "'",
  Comma: ',',
  Period: '.',
  Slash: '/'
}

/** The key as people read it: `Ctrl+Shift+B`, or `⌃⇧B` on a Mac. */
export function panelKeyLabel(value: string, mac: boolean): string {
  const parts = value.split('+')
  const code = parts.pop() ?? ''
  const name = KEY_NAMES[code] ?? code.replace(/^(?:Key|Digit)(?=.$)/, '')
  if (!mac) return [...parts, name].join('+')
  const glyphs: Readonly<Record<string, string>> = { Ctrl: '⌃', Alt: '⌥', Shift: '⇧', Meta: '⌘' }
  return `${parts.map((part) => glyphs[part] ?? part).join('')}${name}`
}
