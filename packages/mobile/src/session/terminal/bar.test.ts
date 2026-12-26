import { expect, it } from 'vitest'
import { ANSWERS, AS_IT_COMES, keysOf, moved, othersThan, pagesOf } from './bar'

it('every key has an id of its own, on the bar or to be added', () => {
  const all = [...ANSWERS, ...keysOf(AS_IT_COMES), ...othersThan(AS_IT_COMES)].map(({ id }) => id)
  expect(new Set(all).size).toBe(all.length)
  expect(keysOf(AS_IT_COMES)).toHaveLength(AS_IT_COMES.length)
})

it('a key moves by one place and not past an end', () => {
  expect(moved(['a', 'b', 'c'], 'c', -1)).toEqual(['a', 'c', 'b'])
  expect(moved(['a', 'b', 'c'], 'c', 1)).toEqual(['a', 'b', 'c'])
})

it('a key of another version is left out', () => {
  expect(keysOf(['tab', 'gone', 'up']).map(({ id }) => id)).toEqual(['tab', 'up'])
})

it('the keys come in pages, the last as long as is left', () => {
  const keys = keysOf(AS_IT_COMES)
  const pages = pagesOf(keys, 6)
  expect(pages.map((page) => page.length)).toEqual([6, 6, 5])
  expect(pages.flat()).toEqual(keys)
})
