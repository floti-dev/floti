/** The most of a text shown before the rest is asked for. */
export interface Limit {
  readonly lines: number
  readonly characters: number
}

export interface Clip {
  readonly text: string
  /** What a button for the rest says, or null when this is all of it. */
  readonly more: string | null
}

/** The start of `text`, within `limit`. */
export function clip(text: string, { lines, characters }: Limit): Clip {
  let end = 0
  for (let line = 0; line < lines && end >= 0; line++) end = text.indexOf('\n', line === 0 ? 0 : end + 1)
  const whole = end < 0
  if ((whole ? text.length : end) > characters) {
    // Never between the two halves of one character.
    const half = /[\ud800-\udbff]/.test(text.charAt(characters - 1))
    return { text: `${text.slice(0, half ? characters - 1 : characters)}…`, more: 'Show all of it' }
  }
  if (whole) return { text, more: null }
  const left = text.slice(end + 1).split('\n').length
  return { text: text.slice(0, end), more: `Show ${left} more ${left === 1 ? 'line' : 'lines'}` }
}
