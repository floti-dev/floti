/** What a program in the terminal asked of the keys it is typed. */
export interface Modes {
  /** Arrow keys in application mode. */
  readonly applicationArrows: boolean
  /** A mark before and after what is pasted. */
  readonly bracketedPaste: boolean
}

const ARROWS = { up: 'A', down: 'B', right: 'C', left: 'D', end: 'F', home: 'H' } as const
/** The function keys that are a letter, and those that are a number, as xterm has them. */
const LETTERS = { f1: 'P', f2: 'Q', f3: 'R', f4: 'S' } as const
const NUMBERS = {
  insert: 2,
  delete: 3,
  pageup: 5,
  pagedown: 6,
  f5: 15,
  f6: 17,
  f7: 18,
  f8: 19,
  f9: 20,
  f10: 21,
  f11: 23,
  f12: 24
} as const
const PLAIN = { enter: '\r', escape: '\x1b', tab: '\t', backspace: '\x7f' } as const

/** The keys that are no text. The phone's own side names them alike (`KeyCodes.kt`). */
export type NamedKey = keyof typeof ARROWS | keyof typeof LETTERS | keyof typeof NUMBERS | keyof typeof PLAIN

/** What is held with a key. */
export interface Held {
  readonly ctrl?: boolean
  readonly alt?: boolean
  readonly shift?: boolean
}

/** A named key, pressed `times` times, or text. */
export type Stroke = Held & ({ readonly key: NamedKey; readonly times?: number } | { readonly text: string })

const has = <T extends object>(table: T, key: PropertyKey): key is keyof T => Object.hasOwn(table, key)

export const isNamedKey = (key: string): key is NamedKey =>
  has(ARROWS, key) || has(LETTERS, key) || has(NUMBERS, key) || has(PLAIN, key)

/** What a stroke types, as xterm does. */
export function typedBy(stroke: Stroke, modes: Modes): string {
  if ('text' in stroke) return textWith(stroke.text, stroke)
  return keyWith(stroke.key, stroke, modes).repeat(stroke.times ?? 1)
}

function keyWith(key: NamedKey, held: Held, { applicationArrows }: Modes): string {
  const meta = held.alt ? '\x1b' : ''
  if (has(PLAIN, key)) {
    if (key === 'tab' && held.shift) return `${meta}\x1b[Z`
    if (key === 'backspace' && held.ctrl) return `${meta}\b`
    // A new line where Enter sends, as the desktop has it.
    if (key === 'enter' && held.shift) return '\x1b\r'
    return `${meta}${PLAIN[key]}`
  }
  const modifier = 1 + (held.shift ? 1 : 0) + (held.alt ? 2 : 0) + (held.ctrl ? 4 : 0)
  if (has(NUMBERS, key)) return `\x1b[${NUMBERS[key]}${modifier > 1 ? `;${modifier}` : ''}~`
  const letter = has(ARROWS, key) ? ARROWS[key] : LETTERS[key]
  if (modifier > 1) return `\x1b[1;${modifier}${letter}`
  return `\x1b${applicationArrows || has(LETTERS, key) ? 'O' : '['}${letter}`
}

/** One character with what is held. A word that came as one has no key of its own to hold anything with. */
function textWith(text: string, { ctrl, alt, shift }: Held): string {
  if (!isOne(text)) return text
  const letter = shift ? text.toUpperCase() : text
  return `${alt ? '\x1b' : ''}${ctrl ? controlOf(letter) : letter}`
}

/** Whether `text` is one character, which a modifier can be held with. */
export const isOne = (text: string) => [...text].length === 1

const DIGITS: Record<string, string> = {
  ' ': '\0',
  '2': '\0',
  '3': '\x1b',
  '4': '\x1c',
  '5': '\x1d',
  '6': '\x1e',
  '7': '\x1f',
  '/': '\x1f',
  '-': '\x1f',
  '8': '\x7f',
  '?': '\x7f'
}

function controlOf(letter: string): string {
  const code = letter.toUpperCase().charCodeAt(0)
  // From @ over the letters to _.
  return code >= 0x40 && code <= 0x5f ? String.fromCharCode(code & 0x1f) : (DIGITS[letter] ?? letter)
}

/** All control characters but Tab and Enter. */
const CONTROLS = /[^\P{Cc}\t\r]/gu

/** What pasting `text` types: lines end as Enter does, and nothing in it is a key or ends the paste early. */
export function pastedAs(text: string, { bracketedPaste }: Modes): string {
  const lines = text.replaceAll(/\r?\n/g, '\r').replaceAll(CONTROLS, '')
  return bracketedPaste ? `\x1b[200~${lines}\x1b[201~` : lines
}
