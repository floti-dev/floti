/**
 * The key that Floti takes for its panels, as the `panelKey` setting holds it:
 * the modifiers in a fixed order and then the physical key by its DOM `code`,
 * such as `Ctrl+Space` or `Ctrl+Shift+KeyB`. By `code`, because an input
 * method or another layout changes what the same key is called.
 */

export const DEFAULT_PANEL_KEY = 'Ctrl+Space'
/** On a Mac, where Ctrl+Space goes to the next input source. */
export const MAC_PANEL_KEY = 'Ctrl+Shift+Space'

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

const MODIFIER_CODE = /^(?:Control|Shift|Alt|Meta|OS)(?:Left|Right)?$|^(?:CapsLock|NumLock|ScrollLock|Fn|FnLock)$/
const FUNCTION_KEY = /^F(?:[1-9]|1\d|2[0-4])$/
const ARROW = /^Arrow(?:Left|Right|Up|Down)$/
/** What every terminal needs, and Floti's own way through the panels: copy, end of input, suspend, paste and Tab. */
const NEEDED = /^(?:Ctrl|Meta)\+(?:Shift\+)?(?:Key[CDVZ]|Tab)$/
const CHORD = /^(Ctrl\+)?(Alt\+)?(Shift\+)?(Meta\+)?([A-Z][A-Za-z0-9]{0,30})$/

/** Whether the press is of a modifier or a lock alone. */
export const isModifierPress = ({ code }: Pick<KeyPress, 'code'>): boolean => MODIFIER_CODE.test(code)

/**
 * Whether `value` is a key that can be taken for the panels: one with Ctrl,
 * Alt or Meta held, or a function key, and none that terminals need. Escape
 * leaves the panels' keys and an arrow is one of them, so neither starts them.
 */
export function isPanelKey(value: string): boolean {
  const match = CHORD.exec(value)
  if (match === null) return false
  const [, control, alt, , meta, code] = match
  if (code === undefined || code === 'Escape' || ARROW.test(code) || NEEDED.test(value) || isModifierPress({ code })) return false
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
