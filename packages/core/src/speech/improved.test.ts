import { describe, expect, it } from 'vitest'
import { marksOf } from './improved'

/** The improved text with what differs from `original` in brackets. */
const changed = (original: string, improved: string): string =>
  marksOf(original, improved, improved.length)
    .toReversed()
    .reduce((now, { start, end }) => `${now.slice(0, start)}[${now.slice(start, end)}]${now.slice(end)}`, improved)

describe('what differs between the text as said and the improved one', () => {
  it.each([
    [
      'So load the reviews after the page is shown, and like leave the cache alone for now, no wait, set it to one minute. And then like measure it again.',
      'Load the reviews after the page is shown, and set the cache to one minute. Then measure it again.',
      '[Load] the reviews after the page is shown, and [set the cache] to one minute. [Then] measure it again.'
    ],
    // Words that only went are seen by the next one, or by the last where none follows.
    ['Load the um cache.', 'Load the cache.', 'Load the [cache].'],
    ['Load them again um', 'Load them again', 'Load them [again]'],
    // Two changes with a word between them are one, unless a sentence ends there.
    ['at tree or for', 'at three or four', 'at [three or four]'],
    ['Send it. for me', 'Sent it. four me', '[Sent] it. [four] me'],
    ['the same', 'the same', 'the same']
  ])('%s', (original, improved, marked) => expect(changed(original, improved)).toBe(marked))

  it('is all of it where the two are too long to compare', () => {
    const long = (word: string): string => Array.from({ length: 3100 }, (_, at) => `${word}${String(at)}`).join(' ')
    expect(marksOf(long('a'), long('b'), long('b').length)).toEqual([{ start: 0, end: long('b').length }])
  })

  it('is marked where the text ends in the draft, however it was spaced', () => {
    expect(marksOf('um load it ', ' load it', 11)).toEqual([{ start: 4, end: 8 }])
    expect(marksOf('Load it. ', 'Load it.', 8)).toEqual([])
    expect(marksOf('', 'Load it.', 8)).toEqual([])
  })
})
