import { expect, test } from 'vitest'
import { hostLevels, levelsOf } from './levels'

test('the default is marked among the levels to choose from', () => {
  expect(levelsOf('needsMe', false).map(({ value, detail }) => [value, detail])).toEqual([
    ['every', undefined],
    ['needsMe', 'Default'],
    ['off', undefined]
  ])
})

test('a host that sends no level has none, and one from before the other setting tells nothing from a computer', () => {
  expect(hostLevels({})).toBeNull()
  expect(hostLevels({ notifyDefault: 'off' })).toEqual({ level: 'off', fromComputer: false })
  expect(hostLevels({ notifyDefault: 'every', notifyFromComputer: true })).toEqual({ level: 'every', fromComputer: true })
})
