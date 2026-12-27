import { expect, it } from 'vitest'
import { folderHolding, parentOf, pathIn } from './files'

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
