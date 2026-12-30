/** Where in a draft the cursor is, or what is chosen there. */
export interface DraftPlace {
  readonly start: number
  readonly end: number
}

/** After these the next word follows with no space. */
const OPENS = /[\s([{“‘/@#-]$/u
/** These follow a word with no space. */
const FOLLOWS = /^[\s.,;:!?)\]}"'”’]/u

/**
 * A draft with spoken `words` where the cursor is, in place of what is chosen
 * there, set off from what stands beside them. `caret` is where they end.
 */
export function withWords(draft: string, { start, end }: DraftPlace, words: string): { readonly draft: string; readonly caret: number } {
  const said = words.trim()
  const before = draft.slice(0, start)
  const after = draft.slice(end)
  if (said === '') return { draft, caret: end }
  const lead = before === '' || OPENS.test(before) ? '' : ' '
  const trail = after === '' || FOLLOWS.test(after) ? '' : ' '
  const upTo = `${before}${lead}${said}`
  return { draft: `${upTo}${trail}${after}`, caret: upTo.length }
}

/**
 * Spoken `words` as they go into a terminal. A program that has not asked for
 * bracketed paste reads a line break as Enter, so there it is a space and
 * nothing is run by it. The space at the end is for what is said or typed next.
 */
export function wordsForTerminal(words: string, bracketedPaste: boolean): string {
  const said = words.trim()
  if (said === '') return ''
  return `${bracketedPaste ? said : said.replace(/\s*[\r\n\u0085\u2028\u2029]+\s*/g, ' ')} `
}
