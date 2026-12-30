import { describe, expect, it } from 'vitest'
import { withWords, wordsForTerminal } from './spoken'

/** A draft with `|` where the cursor is, or `[` and `]` round what is chosen, after `words` were said. */
function said(draft: string, words: string): string {
  const start = draft.search(/[|[]/)
  const end = draft.includes('|') ? start : draft.indexOf(']') - 1
  const next = withWords(draft.replace(/[|[\]]/g, ''), { start, end }, words)
  return `${next.draft.slice(0, next.caret)}|${next.draft.slice(next.caret)}`
}

describe('words said into a draft', () => {
  it.each([
    ['|', 'Load them.', 'Load them.|'],
    ['The first one.|', 'Load them.', 'The first one. Load them.|'],
    ['The first one. |', 'Load them.', 'The first one. Load them.|'],
    ['See (|)', 'the first', 'See (the first|)'],
    ['Load|now', 'them', 'Load them| now'],
    ['Load |, now', 'them', 'Load them|, now'],
    ['Load [these] now', 'those', 'Load those| now'],
    ['Load|', '  ', 'Load|']
  ])('%s and “%s” is %s', (draft, words, after) => expect(said(draft, words)).toBe(after))
})

describe('words said into a terminal', () => {
  it('keep their lines only where the program takes them as a paste', () => {
    expect(wordsForTerminal('git status\nrm -r build', true)).toBe('git status\nrm -r build ')
    expect(wordsForTerminal('git status \r\n\n rm -r build\n', false)).toBe('git status rm -r build ')
  })

  it('are nothing when nothing was said', () => expect(wordsForTerminal(' \n', false)).toBe(''))
})
