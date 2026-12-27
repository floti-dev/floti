import { expect, it } from 'vitest'
import { chatFile } from './chatFile'

it('reads a file from the session’s folder, or else from the deepest one known that holds it, or else from its own', async () => {
  const scopes = () => Promise.resolve([{ path: '/work' }, { path: '/work/lib' }, { path: '/work/li' }])
  const none = () => Promise.reject(new Error('gone'))
  expect(await chatFile('src/a.ts', '/work/app', none)).toEqual({ root: '/work/app', path: '/work/app/src/a.ts' })
  expect(await chatFile('../lib/a.ts', '/work/app', scopes)).toEqual({ root: '/work/lib', path: '/work/lib/a.ts' })
  expect(await chatFile('/etc/a', '/work/app', scopes)).toEqual({ root: '/etc', path: '/etc/a' })
  expect(await chatFile('/etc/a', '/work/app', none)).toEqual({ root: '/etc', path: '/etc/a' })
})
