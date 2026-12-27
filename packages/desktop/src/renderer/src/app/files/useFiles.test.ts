import { act, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { FileView } from '@floti/core'
import { bridge } from '../bridge.testkit'
import { joinRoot, relativeTo } from './paths'
import { useFiles, type FilesOptions } from './useFiles'

/**
 * The window's side of `files:*`. What the hook asked its host for is recorded,
 * so a test can say what was watched, and that a change was read again.
 */
vi.mock('../bridge', () => import('../bridge.testkit'))

const A = 'C:\\a'
const B = 'C:\\b'

const view = (root: string, path: string, content: string): FileView => ({
  root,
  path,
  relPath: relativeTo(root, path),
  exists: true,
  size: content.length,
  mtimeMs: 0,
  binary: false,
  tooLarge: false,
  content,
  eol: 'LF',
  changes: { kind: 'tracked', lines: { changed: [], removedAfter: [], changedCount: 0, removedCount: 0 } },
  error: null
})

const NONE: FilesOptions['shown'] = []
const HOSTS = ['local']
const options = (more: Partial<FilesOptions>): FilesOptions => ({ front: null, shown: NONE, trees: NONE, hosts: HOSTS, ...more })

/** Answers the read at `index`, which must have been asked. */
const settle = <T>(reads: Array<(value: T) => void>, index: number, value: T): void => {
  const answer = reads[index]
  if (answer === undefined) throw new Error(`read ${index} was never asked`)
  answer(value)
}

/** Every promise callback already queued has run: a task runs only once the microtasks before it have. */
const drained = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0))

beforeEach(() => {
  bridge.answer('files:editor', () => ({ name: 'Visual Studio Code' }))
  bridge.answer('content:scopes', () => [
    { kind: 'project', path: A, label: 'a' },
    { kind: 'project', path: B, label: 'b' }
  ])
  bridge.answer('files:watch', () => undefined)
})

afterEach(() => {
  bridge.reset()
})

describe('useFiles: the project Ctrl+P is on', () => {
  it('is the one last in front, and the first Floti knows before any was', async () => {
    const { result, rerender } = renderHook((more: Partial<FilesOptions>) => useFiles(options(more)), { initialProps: {} })
    await waitFor(() => expect(result.current.searched).toEqual({ root: A, host: 'local' }))
    rerender({ front: { root: '/srv/app', host: 'box' } })
    expect(result.current.searched).toEqual({ root: '/srv/app', host: 'box' })
    rerender({ front: null })
    expect(result.current.searched).toEqual({ root: '/srv/app', host: 'box' })
  })

  it('keeps the folders of a host that cannot be read now, and asks again when they may have changed', async () => {
    const { result, rerender } = renderHook((more: Partial<FilesOptions>) => useFiles(options(more)), { initialProps: { revision: 0 } })
    await waitFor(() => expect(result.current.scopes.get('local')).toHaveLength(2))
    bridge.answer('content:scopes', () => {
      throw new Error('The local host is not running.')
    })
    rerender({ revision: 1 })
    await waitFor(() => expect(bridge.invoked('content:scopes')).toHaveLength(2))
    await act(drained)
    expect(result.current.scopes.get('local')).toHaveLength(2)
  })
})

describe('useFiles: what is watched', () => {
  it('is the project of each file and tree on show, on its host, and nothing once they are gone', async () => {
    const { rerender } = renderHook((more: Partial<FilesOptions>) => useFiles(options(more)), {
      initialProps: { trees: [{ root: A }, { root: B }, { root: 'c:\\a' }] } as Partial<FilesOptions>
    })
    expect(bridge.invoked('files:watch').at(-1)?.roots).toHaveLength(2)
    rerender({ trees: [] })
    expect(bridge.invoked('files:watch').at(-1)).toEqual({ roots: [] })
  })
})

describe('useFiles: files on show', () => {
  it('reads a file when its panel is shown, again when it changes or the repository moves, and watches its project', async () => {
    const path = joinRoot(A, 'src/a.ts')
    let content = 'one\n'
    bridge.answer('files:read', ({ root, path: at }) => view(root, at, content))
    const { result } = renderHook((props: FilesOptions) => useFiles(props), { initialProps: options({ shown: [{ root: A, path }] }) })
    await waitFor(() => expect(result.current.open.get(path.toLowerCase())?.view?.content).toBe('one\n'))
    await waitFor(() => expect(bridge.invoked('files:watch').at(-1)).toEqual({ roots: [A] }))

    content = 'two\n'
    act(() => bridge.emit('files:changed', { root: A, paths: ['src/a.ts'] }))
    await waitFor(() => expect(result.current.open.get(path.toLowerCase())?.view?.content).toBe('two\n'))

    content = 'three\n'
    act(() => bridge.emit('files:changed', { root: A, paths: ['.git'] }))
    await waitFor(() => expect(result.current.open.get(path.toLowerCase())?.view?.content).toBe('three\n'))

    const reads = bridge.invoked('files:read').length
    act(() => bridge.emit('files:changed', { root: A, paths: ['src/other.ts'] }))
    expect(bridge.invoked('files:read')).toHaveLength(reads)
  })

  it('follows a file in the folder its host reads it from', async () => {
    const path = 'C:\\Downloads\\a.txt'
    let content = 'one\n'
    bridge.answer('files:read', () => ({ ...view('C:\\Downloads', path, content), relPath: path }))
    const { result } = renderHook((props: FilesOptions) => useFiles(props), { initialProps: options({ shown: [{ root: A, path }] }) })
    await waitFor(() => expect(bridge.invoked('files:watch').at(-1)).toEqual({ roots: ['C:\\Downloads'] }))
    content = 'two\n'
    act(() => bridge.emit('files:changed', { root: 'C:\\Downloads', paths: ['a.txt'] }))
    await waitFor(() => expect(result.current.open.get(path.toLowerCase())?.view?.content).toBe('two\n'))
  })

  it('reads a file that keeps changing one read at a time, draws each, and ends on the last change', async () => {
    const path = joinRoot(A, 'src/a.ts')
    const reads: Array<(view: FileView) => void> = []
    bridge.answer('files:read', () => new Promise<FileView>((resolve) => reads.push(resolve)))
    const { result } = renderHook((props: FilesOptions) => useFiles(props), { initialProps: options({ shown: [{ root: A, path }] }) })
    await waitFor(() => expect(reads).toHaveLength(1))
    const changes = (): void => act(() => bridge.emit('files:changed', { root: A, paths: ['src/a.ts'] }))
    changes()
    changes()
    await act(drained)
    expect(reads).toHaveLength(1)

    act(() => settle(reads, 0, view(A, path, 'one\n')))
    await waitFor(() => expect(result.current.open.get(path.toLowerCase())?.view?.content).toBe('one\n'))
    await waitFor(() => expect(reads).toHaveLength(2))
    act(() => settle(reads, 1, view(A, path, 'two\n')))
    await waitFor(() => expect(result.current.open.get(path.toLowerCase())?.view?.content).toBe('two\n'))
    await act(drained)
    expect(reads).toHaveLength(2)
  })

  it('keeps what it had and says why when a read fails', async () => {
    const path = joinRoot(A, 'src/a.ts')
    bridge.answer('files:read', () => {
      throw new Error(`Error invoking remote method 'files:read': Error: ${A} is not a folder Floti knows`)
    })
    const { result } = renderHook((props: FilesOptions) => useFiles(props), { initialProps: options({ shown: [{ root: A, path }] }) })
    await waitFor(() => expect(result.current.open.get(path.toLowerCase())?.error).toBe(`${A} is not a folder Floti knows`))
  })
})

describe('useFiles: Ctrl+P', () => {
  it('lists a project once per opening and remembers what was opened there', async () => {
    bridge.answer('files:list', ({ root }) => ({ root, files: ['a.ts', 'b.ts'], source: 'git', truncated: false, error: null }))
    const { result } = renderHook(() => useFiles(options({})))
    act(() => result.current.loadListing({ root: A }))
    await waitFor(() => expect(result.current.listingOf({ root: A })?.files).toEqual(['a.ts', 'b.ts']))

    act(() => {
      result.current.noteOpened({ root: A, path: joinRoot(A, 'a.ts') })
      result.current.noteOpened({ root: A, path: joinRoot(A, 'b.ts') })
      result.current.noteOpened({ root: A, path: joinRoot(A, 'A.ts') })
    })
    expect(result.current.recentIn({ root: A })).toEqual(['A.ts', 'b.ts'])
    expect(result.current.recentIn({ root: B })).toEqual([])
  })

  it('keeps the list through a change under the project, and lists again at the next opening', async () => {
    const lists = [['a.ts'], ['a.ts', 'new.ts']]
    let asked = 0
    bridge.answer('files:list', ({ root }) => ({
      root,
      files: lists[Math.min(asked++, lists.length - 1)]!,
      source: 'walk',
      truncated: false,
      error: null
    }))
    const { result } = renderHook(() => useFiles(options({})))
    act(() => result.current.loadListing({ root: A }))
    await waitFor(() => expect(result.current.listingOf({ root: A })?.files).toEqual(['a.ts']))

    // A busy folder changes every second or two. The list on screen is still
    // the answer it was - a change must not put the dialog back to "Listing"
    // with nothing asking main again.
    act(() => bridge.emit('files:changed', { root: A, paths: ['new.ts'] }))
    act(() => bridge.emit('files:changed', { root: A, paths: null }))
    expect(result.current.listingOf({ root: A })?.files).toEqual(['a.ts'])

    // The next opening shows the last list at once and replaces it when main answers.
    act(() => result.current.loadListing({ root: A }))
    expect(result.current.listingOf({ root: A })?.files).toEqual(['a.ts'])
    await waitFor(() => expect(result.current.listingOf({ root: A })?.files).toEqual(['a.ts', 'new.ts']))
    expect(bridge.invoked('files:list')).toHaveLength(2)
  })
})
