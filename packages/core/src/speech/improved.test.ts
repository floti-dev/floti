import { describe, expect, it } from 'vitest'
import { changesOf, erasing, isTyped, saidDrafts, type Stretch } from './improved'

const marked = (text: string, stretches: readonly Stretch[]): string =>
  stretches.toReversed().reduce((now, { start, end }) => `${now.slice(0, start)}[${now.slice(start, end)}]${now.slice(end)}`, text)

/** Both texts with what differs in brackets. */
function changed(original: string, improved: string): [string, string] {
  const changes = changesOf(original, improved)
  return [marked(original, changes.original), marked(improved, changes.improved)]
}

describe('what differs between the text as said and the improved one', () => {
  it.each([
    [
      'So load the reviews after the page is shown, and like leave the cache alone for now, no wait, set it to one minute. And then like measure it again.',
      'Load the reviews after the page is shown, and set the cache to one minute. Then measure it again.',
      '[So load] the reviews after the page is shown, and [like leave the cache alone for now, no wait, set it] to one minute. [And then like] measure it again.',
      '[Load] the reviews after the page is shown, and [set the cache] to one minute. [Then] measure it again.'
    ],
    // Words that only went are seen in the improved text by the next one, or by the last where none follows.
    ['Load the um cache.', 'Load the cache.', 'Load the [um] cache.', 'Load the [cache].'],
    ['Load them again um', 'Load them again', 'Load them again [um]', 'Load them [again]'],
    // Two changes with a word between them are one, unless a sentence ends there.
    ['at tree or for', 'at three or four', 'at [tree or for]', 'at [three or four]'],
    ['Send it. for me', 'Sent it. four me', '[Send] it. [for] me', '[Sent] it. [four] me'],
    ['the same', 'the same', 'the same', 'the same']
  ])('%s', (original, improved, first, second) => expect(changed(original, improved)).toEqual([first, second]))

  it('is all of it where the two are too long to compare', () => {
    const long = (word: string): string => Array.from({ length: 3100 }, (_, at) => `${word}${String(at)}`).join(' ')
    expect(changesOf(long('a'), long('b')).improved).toEqual([{ start: 0, end: long('b').length }])
  })
})

describe('the two texts in a draft', () => {
  it('stand at the cursor, each with its own marks', () => {
    const drafts = saidDrafts('Now  please', { start: 4, end: 4 }, 'um load it ', 'load it')
    expect(drafts?.improved).toEqual({ draft: 'Now load it please', caret: 11, marks: [{ start: 4, end: 8 }] })
    expect(drafts?.original).toEqual({ draft: 'Now um load it please', caret: 14, marks: [{ start: 4, end: 6 }] })
  })

  it('are none where nothing was improved', () => expect(saidDrafts('', { start: 0, end: 0 }, 'Load it. ', 'Load it.')).toBeNull())
})

describe('words that are taken out of a terminal again', () => {
  it('go with a press for each letter', () => expect(erasing('Don’t é ')).toBe('\x7f'.repeat(8)))

  it.each([['two\nlines'], ['a '.repeat(251)], ['e\u0301'], ['👍'], ['']])('cannot be counted in %j', (typed) => expect(erasing(typed)).toBeNull())

  it.each([
    ['a', true],
    ['\r', true],
    ['\x1b[A', true],
    ['\x1b[200~x\x1b[201~', true],
    ['\x1b[<0;4;5M', true],
    ['\x1b[<64;4;5M', false],
    ['\x1b[<35;4;5M\x1b[<35;5;5M', false],
    ['\x1b[<0;4;5m', false],
    ['\x1b[I', false],
    ['\x1b[?1;2c', false],
    ['\x1b[12;40R', false]
  ])('are followed by typing: %j is %s', (data, typed) => expect(isTyped(data)).toBe(typed))
})
