import { expect, it } from 'vitest'
import { piecesOf } from './marked'

it('cuts a draft where its marks begin and end, and leaves nothing out', () => {
  const draft = 'Load it, and set the cache.'
  const pieces = piecesOf(draft, [
    { start: 0, end: 4 },
    { start: 13, end: 26 }
  ])
  expect(pieces.map(({ text }) => text)).toEqual(['Load', ' it, and ', 'set the cache', '.'])
  expect(pieces.filter(({ isMarked }) => isMarked).map(({ text }) => text)).toEqual(['Load', 'set the cache'])
  expect(piecesOf(draft, [])).toEqual([{ start: 0, text: draft, isMarked: false }])
})
