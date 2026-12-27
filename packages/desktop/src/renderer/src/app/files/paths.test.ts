import { expect, it } from 'vitest'
import { fileKey, joinRoot, relativeTo } from './paths'

it('turns a path in a project into the platform’s and back', () => {
  expect(joinRoot('C:\\a\\', 'src/b.ts')).toBe('C:\\a\\src\\b.ts')
  expect(relativeTo('C:\\a', 'C:\\a\\src\\b.ts')).toBe('src/b.ts')
  expect(joinRoot('/home/a', 'src/b.ts')).toBe('/home/a/src/b.ts')
})

it('tells the same path on two hosts apart, and not one folder said two ways', () => {
  expect(fileKey('/srv/app', 'box')).not.toBe(fileKey('/srv/app'))
  expect(fileKey('C:\\A\\')).toBe(fileKey('c:\\a'))
})
