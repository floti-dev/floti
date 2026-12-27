import { expect, it } from 'vitest'
import { chatFile, wholePath } from './chatFile'

it('says a path whole, from the session’s folder on where it is not, in the spelling of its computer', () => {
  const cases: Array<[path: string, folder: string, whole: string]> = [
    ['src/a.ts', 'C:\\Work\\app', 'C:\\Work\\app\\src\\a.ts'],
    ['./src/../b.ts', 'C:\\Work\\app\\', 'C:\\Work\\app\\b.ts'],
    ['C:/Work/app/a.ts', 'C:\\Work\\app', 'C:\\Work\\app\\a.ts'],
    ['/etc/a', 'D:\\Work', 'D:\\etc\\a'],
    ['a.ts', '\\\\nas\\work', '\\\\nas\\work\\a.ts'],
    ['../b.ts', '/work/app', '/work/b.ts'],
    ['/work/odd\\name.ts', '/work', '/work/odd\\name.ts']
  ]
  for (const [path, folder, whole] of cases) expect(wholePath(path, folder), path).toBe(whole)
})

it('reads a file from the session’s folder, or else from the deepest one known that holds it', async () => {
  const scopes = () => Promise.resolve([{ path: '/work' }, { path: '/work/lib' }, { path: '/work/li' }])
  const none = () => Promise.reject(new Error('gone'))
  expect(await chatFile('src/a.ts', '/work/app', none)).toEqual({ root: '/work/app', path: '/work/app/src/a.ts' })
  expect(await chatFile('../lib/a.ts', '/work/app', scopes)).toEqual({ root: '/work/lib', path: '/work/lib/a.ts' })
  // Its panel says why it is not shown.
  expect(await chatFile('/etc/a', '/work/app', scopes)).toEqual({ root: '/work/app', path: '/etc/a' })
  expect(await chatFile('/etc/a', '/work/app', none)).toEqual({ root: '/work/app', path: '/etc/a' })
})
