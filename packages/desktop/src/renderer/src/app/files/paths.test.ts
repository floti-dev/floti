import { expect, it } from 'vitest'
import { fileKey, isWhole, joinRoot, parentOf, relativeTo } from './paths'

it('turns a path in a project into the platform’s and back', () => {
  expect(joinRoot('C:\\a\\', 'src/b.ts')).toBe('C:\\a\\src\\b.ts')
  expect(relativeTo('C:\\a', 'C:\\a\\src\\b.ts')).toBe('src/b.ts')
  expect(joinRoot('/home/a', 'src/b.ts')).toBe('/home/a/src/b.ts')
})

it('tells the same path on two hosts apart, and not one folder said two ways', () => {
  expect(fileKey('/srv/app', 'box')).not.toBe(fileKey('/srv/app'))
  expect(fileKey('C:\\A\\')).toBe(fileKey('c:\\a'))
})

it('names the folder a file stands in, and tells a whole path from part of one', () => {
  expect(['C:\\a\\b.ts', 'C:\\b.ts', '/etc/a', '/a', '\\\\nas\\work\\a'].map(parentOf)).toEqual(['C:\\a', 'C:\\', '/etc', '/', '\\\\nas\\work'])
  expect(['C:\\a', 'c:/a', '/etc/a', '\\\\nas\\a'].every(isWhole)).toBe(true)
  expect(['a.ts', 'src/a.ts', 'C:', 'http://a'].some(isWhole)).toBe(false)
})
