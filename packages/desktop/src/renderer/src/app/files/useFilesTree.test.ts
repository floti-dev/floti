import { act, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { ContentDirListing } from '@floti/core'
import { bridge, remoteBridge } from '../bridge.testkit'
import { openFolder } from './openFolders'
import { useFilesTree } from './useFilesTree'

vi.mock('../bridge', () => import('../bridge.testkit'))

const listing = (scopePath: string, relPath: string): ContentDirListing => ({ scopePath, relPath, entries: [], ignored: 0, ignoreSource: 'gitignore', error: null, tookMs: 0 })
const box = remoteBridge('box')

beforeEach(() => {
  for (const each of [bridge, box]) {
    each.answer('files:dir', ({ root, relPath }) => listing(root, relPath))
    each.answer('files:status', ({ root }) => ({ root, repo: root, files: {}, error: null }))
  }
})
afterEach(() => {
  bridge.reset()
  box.reset()
})

const open = async (root: string, host = 'local') => {
  const shown = renderHook(({ isReached }) => useFilesTree(root, host, isReached), { initialProps: { isReached: true } })
  await waitFor(() => expect(shown.result.current.dirs.has('')).toBe(true))
  await waitFor(() => expect(shown.result.current.status?.root).toBe(root))
  return shown
}

it('reads a folder when it is opened and not when it is closed, and has the same ones open when it is shown again', async () => {
  const { result, unmount } = await open('C:\\one')
  act(() => result.current.toggle('src'))
  expect([...result.current.loading]).toEqual(['src'])
  await waitFor(() => expect(result.current.dirs.has('src')).toBe(true))
  act(() => result.current.toggle('src'))
  act(() => result.current.toggle('src'))
  expect(bridge.invoked('files:dir').map(({ relPath }) => relPath)).toEqual(['', 'src', 'src'])
  unmount()
  const again = await open('C:\\one')
  expect([...again.result.current.expanded]).toEqual(['src'])
})

it('opens every folder down to one an agent shows, before the tree is there or while it is', async () => {
  openFolder('/srv/app', 'box', '/srv/app/src/deep')
  const { result } = await open('/srv/app', 'box')
  expect([...result.current.expanded]).toEqual(['src', 'src/deep'])
  act(() => openFolder('/srv/app', 'box', '/srv/app/lib'))
  await waitFor(() => expect(result.current.dirs.has('lib')).toBe(true))
  // The project itself has nothing more to open, and this computer was asked nothing.
  act(() => openFolder('/srv/app', 'box', '/srv/app'))
  expect([...result.current.expanded]).toEqual(['src', 'src/deep', 'lib'])
  expect(bridge.invocations).toEqual([])
})

it('reads again what a change touched: the status and the folder it was in', async () => {
  const { result } = await open('C:\\two')
  act(() => result.current.toggle('src'))
  await waitFor(() => expect(result.current.dirs.has('src')).toBe(true))
  bridge.clearRecords()
  act(() => bridge.emit('files:changed', { root: 'C:\\TWO', paths: ['src/a.ts'] }))
  expect(bridge.invoked('files:status')).toHaveLength(1)
  expect(bridge.invoked('files:dir')).toEqual([{ root: 'C:\\two', relPath: 'src' }])
  act(() => bridge.emit('files:changed', { root: 'C:\\other', paths: null }))
  expect(bridge.invoked('files:status')).toHaveLength(1)
  await waitFor(() => expect(result.current.loading.size).toBe(0))
})

it('keeps the answer to the last read of a folder, and says why one could not be read', async () => {
  const answers: Array<(value: ContentDirListing) => void> = []
  const { result } = await open('C:\\three')
  bridge.answer('files:dir', () => new Promise((resolve) => answers.push(resolve)))
  act(() => bridge.emit('files:changed', { root: 'C:\\three', paths: null }))
  act(() => bridge.emit('files:changed', { root: 'C:\\three', paths: null }))
  const [older, newer] = [listing('C:\\three', ''), listing('C:\\three', '')]
  await act(async () => answers[1]?.(newer))
  await act(async () => answers[0]?.(older))
  expect(result.current.dirs.get('')).toBe(newer)
  bridge.answer('files:dir', () => {
    throw new Error('It is gone.')
  })
  act(() => result.current.toggle('src'))
  await waitFor(() => expect(result.current.dirs.get('src')?.error).toBe('It is gone.'))
})

it('reads again once its computer is back, over what failed while it was away', async () => {
  box.answer('files:dir', () => {
    throw new Error('That host is not connected.')
  })
  const { result, rerender } = renderHook(({ isReached }) => useFilesTree('/srv/web', 'box', isReached), { initialProps: { isReached: false } })
  await waitFor(() => expect(result.current.dirs.get('')?.error).toBe('That host is not connected.'))
  box.answer('files:dir', ({ root, relPath }) => listing(root, relPath))
  rerender({ isReached: true })
  await waitFor(() => expect(result.current.dirs.get('')?.error).toBeNull())
  expect(box.invoked('files:status')).toHaveLength(2)
})
