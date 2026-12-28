import { expect, it } from 'vitest'
import { GROUP_NAME_MAX } from '@floti/ui'
import { isNamedByFloti, nameOfTogether } from './naming'

it('calls a group what its sessions are called, cut to what a host takes', () => {
  expect(nameOfTogether(['Customer import', ' Return\nlabels '])).toBe('Customer import, Return labels')
  const long = nameOfTogether(['a'.repeat(50), 'b'.repeat(50)])
  expect([...long]).toHaveLength(GROUP_NAME_MAX)
  expect(long.endsWith('…')).toBe(true)
  expect(nameOfTogether(['', ' '])).toBe('Group')
})

it('knows the name it gave while the sessions are called the same, in the group or not', () => {
  expect(isNamedByFloti('a, b', ['a', 'b'], ['a', 'b', 'c'])).toBe(true)
  // A third came, or one of the two was changed for another.
  expect(isNamedByFloti('a, b', ['a', 'c'], ['a', 'b', 'c'])).toBe(true)
  // Three or more were put together, and some have left since.
  expect(isNamedByFloti('a, b, c', ['a', 'b'], ['a', 'b', 'c', 'd'])).toBe(true)
  expect(isNamedByFloti('a, a, a, b', ['a', 'b'], ['a', 'a', 'b', 'a'])).toBe(true)
  expect(isNamedByFloti('a, a, a', ['a', 'b'], ['a', 'a', 'b'])).toBe(false)
  const long = ['x'.repeat(30), 'y'.repeat(30), 'z'.repeat(30)]
  expect(isNamedByFloti(nameOfTogether(long), long.slice(0, 2), long)).toBe(true)
  expect(isNamedByFloti('Morning', ['a', 'b'], ['a', 'b'])).toBe(false)
  // One has another title since: the group is kept rather than lost.
  expect(isNamedByFloti('a, b', ['a', 'renamed'], ['a', 'renamed'])).toBe(false)
})
