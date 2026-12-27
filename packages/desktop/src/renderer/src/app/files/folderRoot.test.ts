import { expect, it } from 'vitest'
import { folderRoot } from './folderRoot'

it('finds the deepest known folder that is the one linked to or holds it', () => {
  const known = ['C:\\work', 'C:\\work\\app', 'C:\\work\\apple']
  expect(folderRoot('C:\\work\\app\\docs', known)).toBe('C:\\work\\app')
  expect(folderRoot('c:\\Work\\App', known)).toBe('C:\\work\\app')
  expect(folderRoot('C:\\work\\other', known)).toBe('C:\\work')
  expect(folderRoot('D:\\else', known)).toBeNull()
})
