/** What main and the window say about a right click on text (`main/textMenu.ts`). */

/** The commands Chromium does itself in a field, so that its undo has them. */
export type TextCommand = 'cut' | 'copy' | 'paste' | 'selectAll'

/** A right click on text that nothing in the page answered. */
export interface TextMenuAsk {
  /** The panel's window it was in, by its name. Absent in the window that hears it. */
  window?: string
  /** The misspelled word under the pointer, or null. */
  misspelled: string | null
  /** What it may have been meant to be, the likeliest first. */
  suggestions: string[]
  /** The commands that apply there. */
  commands: TextCommand[]
}

/** What was chosen: a command, a word to put in place of the misspelled one, or a word to know from now on. */
export type TextMenuAct = { do: TextCommand } | { do: 'replace' | 'learn'; word: string }
