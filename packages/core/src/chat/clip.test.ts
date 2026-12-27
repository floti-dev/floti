import { expect, it } from 'vitest'
import { clip } from './clip'

it('shows the start of a long text, and says what is left', () => {
  const limit = { lines: 2, characters: 10 }
  expect(clip('', limit)).toEqual({ text: '', more: null })
  expect(clip('a\nb', limit)).toEqual({ text: 'a\nb', more: null })
  expect(clip('a\nb\nc', limit)).toEqual({ text: 'a\nb', more: 'Show 1 more line' })
  expect(clip('a\nb\nc\nd', limit)).toEqual({ text: 'a\nb', more: 'Show 2 more lines' })
  expect(clip('abcdefghijk', limit)).toEqual({ text: 'abcdefghij…', more: 'Show all of it' })
  expect(clip('abcdefghi😀k', limit)).toEqual({ text: 'abcdefghi…', more: 'Show all of it' })
})
