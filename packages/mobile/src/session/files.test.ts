import { expect, it } from 'vitest'
import { folderHolding, isAmong, namesPlace, parentOf, pathIn } from './files'

it('finds the innermost folder a file is in', () => {
  expect(folderHolding(['/work', '/work/app', '/work/apple'], '/work/app/src/a.ts')).toBe('/work/app')
  expect(folderHolding(['/work/app'], '/work/apple/a.ts')).toBeNull()
  expect(folderHolding(['/Work'], '/work/a.ts')).toBeNull()
})

it('takes a Windows path in either case and with either slash', () => {
  const folder = 'C:\\Work\\App'
  expect(folderHolding([folder], 'c:/work/app/src/a.ts')).toBe(folder)
  expect(pathIn(folder, 'c:/work/app/src/A.ts')).toBe('src/A.ts')
  expect(parentOf('C:\\Work\\a.ts')).toBe('C:\\Work')
})

it('knows its own file among those that changed in its folder', () => {
  expect(isAmong(['b2.output', 'B1.output'], 'C:\\tasks\\b1.output')).toBe(true)
  expect(isAmong(['more/b1.output'], '/tasks/b1.output')).toBe(false)
  expect(isAmong(null, '/tasks/b1.output')).toBe(true)
})

it('has a line, a heading and its end as a place in a file', () => {
  expect([{ line: 3 }, { heading: 'Limits' }, { atEnd: true }].map(namesPlace)).toEqual([true, true, true])
  expect([{}, { line: undefined, heading: undefined }, { atEnd: undefined }].map(namesPlace)).toEqual([false, false, false])
})
