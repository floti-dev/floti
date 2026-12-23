import { expect, test } from 'vitest'
import { buildNumberAt, teamIdOf } from './release.mjs'

test('a build number grows with the time, in parts of plain numbers', () => {
  const times = ['2026-12-09T23:59:00Z', '2026-12-10T00:00:00Z', '2026-12-10T09:05:00Z', '2026-12-10T10:00:00Z', '2027-01-01T00:07:00Z']
  const numbers = times.map((time) => buildNumberAt(new Date(time)))
  expect(numbers).toEqual(['20261209.2359', '20261210.0', '20261210.905', '20261210.1000', '20270101.7'])
})

test('a team is ten letters and digits', () => {
  expect(teamIdOf(' ab12cd34ef\n')).toBe('AB12CD34EF')
  expect(teamIdOf('Somebody Inc.')).toBeNull()
  expect(teamIdOf('')).toBeNull()
})
