import { act, renderHook, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ContentDocument, RenderedMarkdown } from '@floti/core'
import { bridge } from './bridge.testkit'
import { noteDocument, rendered } from './document.testkit'
import { useDocument, type DocumentOptions } from './useDocument'

/**
 * One note or artifact in a file tab, against a main process played by the
 * bridge testkit: what it read, what it wrote, and how a change on disk lands
 * depending on whether anything is typed over it.
 */
vi.mock('./bridge', () => import('./bridge.testkit'))

const ROOT = 'C:\\p'
const PATH = 'C:\\p\\notes\\a.md'

let onDisk: ContentDocument

beforeEach(() => {
  onDisk = noteDocument(PATH, 'notes/a.md', '# A\n', 'h1')
  bridge.answer('content:document', () => onDisk)
  bridge.answer('content:snapshots', () => [])
})

afterEach(() => bridge.reset())

/** Answers the read at `index`, which must have been asked. */
const settle = <T>(reads: Array<(value: T) => void>, index: number, value: T): void => {
  const answer = reads[index]
  if (answer === undefined) throw new Error(`read ${index} was never asked`)
  answer(value)
}

/** Every promise callback already queued has run: a task runs only once the microtasks before it have. */
const drained = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0))

const options = (over: Partial<DocumentOptions> = {}): DocumentOptions => ({
  scopePath: ROOT,
  path: PATH,
  kind: 'markdown',
  editing: false,
  parked: null,
  ...over
})

describe('useDocument', () => {
  it('reads the note in its scope, and writes it back against the hash it read', async () => {
    bridge.answer('content:write', () => ({ ok: true, unchanged: false, snapshotId: 1, file: onDisk.content }))
    const { result } = renderHook(() => useDocument(options()))
    await waitFor(() => expect(result.current.document?.content.hash).toBe('h1'))
    expect(bridge.invoked('content:document')).toEqual([{ scopePath: ROOT, path: PATH }])

    onDisk = noteDocument(PATH, 'notes/a.md', '# A\nmore\n', 'h2')
    act(() => result.current.save('# A\nmore\n'))
    expect(bridge.invoked('content:write')[0]).toMatchObject({ scopePath: ROOT, path: PATH, expectedHash: 'h1', reason: 'edit' })
    // The save is followed by a fresh read, so the next save is against the new hash.
    await waitFor(() => expect(result.current.document?.content.hash).toBe('h2'))
    expect(result.current.saving).toBe(false)
  })

  it('keeps the answer to the latest read of the file when a reload on a change lands before an older one', async () => {
    const { result } = renderHook(() => useDocument(options()))
    await waitFor(() => expect(result.current.document?.content.hash).toBe('h1'))
    const reads: Array<(document: ContentDocument) => void> = []
    bridge.answer('content:document', () => new Promise<ContentDocument>((resolve) => reads.push(resolve)))

    act(() => bridge.emit('files:changed', { root: ROOT, paths: ['notes/a.md'] }))
    act(() => bridge.emit('files:changed', { root: ROOT, paths: ['notes/a.md'] }))
    await waitFor(() => expect(reads).toHaveLength(2))
    act(() => settle(reads, 1, noteDocument(PATH, 'notes/a.md', '# A\nnewer\n', 'h3')))
    await waitFor(() => expect(result.current.document?.content.hash).toBe('h3'))
    await act(async () => {
      settle(reads, 0, noteDocument(PATH, 'notes/a.md', '# A\nolder\n', 'h2'))
      await drained()
    })
    expect(result.current.document?.content.hash).toBe('h3')
  })

  it('shows a note at once, and its links and colours when the host has them', async () => {
    const pending = (html: string): ContentDocument => {
      const note = noteDocument(PATH, 'notes/a.md', '[[b]]', 'h1', html)
      note.rendered!.links = [{ target: 'b', label: 'b', heading: null, resolved: null }]
      return note
    }
    const renders: Array<(rendered: RenderedMarkdown) => void> = []
    bridge.answer('content:render', () => new Promise<RenderedMarkdown>((resolve) => renders.push(resolve)))
    onDisk = pending('<p>b</p>')
    const { result } = renderHook(() => useDocument(options()))
    await waitFor(() => expect(result.current.document?.rendered?.html).toBe('<p>b</p>'))
    expect(bridge.invoked('content:render')).toEqual([{ scopePath: ROOT, path: PATH, source: '[[b]]' }])

    // The file changed before the first render came: that one is of the old text.
    onDisk = { ...pending('<p>b, newer</p>'), content: { ...onDisk.content, hash: 'h2' } }
    act(() => bridge.emit('files:changed', { root: ROOT, paths: ['notes/a.md'] }))
    await waitFor(() => expect(renders).toHaveLength(2))
    await act(async () => {
      settle(renders, 0, rendered('<p>old, linked</p>'))
      await drained()
    })
    expect(result.current.document?.rendered?.html).toBe('<p>b, newer</p>')
    act(() => settle(renders, 1, rendered('<p>newer, linked</p>')))
    await waitFor(() => expect(result.current.document?.rendered?.html).toBe('<p>newer, linked</p>'))
    expect(result.current.document?.content.hash).toBe('h2')
  })

  it('asks for no second render of a note with nothing to wait for', async () => {
    const coloured = rendered('<pre></pre>')
    coloured.counts = { ...coloured.counts, codeBlocks: 1, highlightedBlocks: 1 }
    onDisk = { ...onDisk, rendered: coloured }
    const { result } = renderHook(() => useDocument(options()))
    await waitFor(() => expect(result.current.document?.rendered).toBe(coloured))
    expect(bridge.invoked('content:render')).toEqual([])
  })

  it('says the save history could not be read rather than showing no versions', async () => {
    bridge.answer('content:snapshots', () => {
      throw new Error('The local host is not running.')
    })
    const { result } = renderHook(() => useDocument(options()))
    await waitFor(() => expect(result.current.snapshotsError).toMatch(/local host is not running/))
    expect(result.current.snapshots).toEqual([])
    // The note itself still reads: only the history is unknown.
    expect(result.current.document?.content.hash).toBe('h1')
    expect(result.current.error).toBeNull()
  })

  it('holds a write the file moved under as a conflict, and says what is on disk', async () => {
    bridge.answer('content:write', () => ({
      ok: false,
      unchanged: false,
      snapshotId: null,
      file: onDisk.content,
      conflict: { onDiskHash: 'h9', onDiskContent: 'theirs', mtimeMs: 0 }
    }))
    const { result } = renderHook(() => useDocument(options()))
    await waitFor(() => expect(result.current.document).not.toBeNull())
    act(() => result.current.save('mine'))
    await waitFor(() => expect(result.current.external).toEqual({ hash: 'h9', content: 'theirs', exists: true }))
  })

  it('follows a change on disk nobody is typing over, and holds one somebody is', async () => {
    const { result } = renderHook(() => useDocument(options()))
    await waitFor(() => expect(result.current.document?.content.hash).toBe('h1'))

    onDisk = noteDocument(PATH, 'notes/a.md', '# A, edited by the session\n', 'h2')
    act(() => bridge.emit('files:changed', { root: ROOT, paths: ['notes/a.md'] }))
    await waitFor(() => expect(result.current.document?.content.hash).toBe('h2'))
    expect(result.current.external).toBeNull()

    // A change to another file is not this one's.
    bridge.clearRecords()
    act(() => bridge.emit('files:changed', { root: ROOT, paths: ['notes/b.md'] }))
    expect(bridge.invoked('content:document')).toEqual([])

    act(() => result.current.setDirty(true))
    onDisk = noteDocument(PATH, 'notes/a.md', '# A, again\n', 'h3')
    act(() => bridge.emit('files:changed', { root: ROOT, paths: null }))
    await waitFor(() => expect(result.current.external?.hash).toBe('h3'))
    // What is on screen is still the version the draft was typed against.
    expect(result.current.document?.content.hash).toBe('h2')

    act(() => result.current.reload())
    await waitFor(() => expect(result.current.document?.content.hash).toBe('h3'))
    expect(result.current.external).toBeNull()
  })

  it('says a draft left behind was typed against a version the file has moved on from', async () => {
    const { result } = renderHook(() => useDocument(options({ parked: { content: 'draft', baseHash: 'h0' } })))
    await waitFor(() => expect(result.current.external).toEqual({ hash: 'h1', content: '# A\n', exists: true }))
  })

  it('renders the draft for the split preview once typing pauses, and only while editing', async () => {
    bridge.answer('content:render', ({ source }) => rendered(`<p>${source}</p>`))
    const { result, rerender } = renderHook((props: DocumentOptions) => useDocument(props), {
      initialProps: options()
    })
    await waitFor(() => expect(result.current.document).not.toBeNull())
    // Typing paused, stepped: the debounce runs out and nothing is rendered.
    vi.useFakeTimers()
    try {
      act(() => result.current.setDraft('typed'))
      act(() => vi.runAllTimers())
      expect(vi.getTimerCount()).toBe(0)
    } finally {
      vi.useRealTimers()
    }
    expect(bridge.invoked('content:render')).toEqual([])
    expect(result.current.preview).toBeNull()

    rerender(options({ editing: true }))
    await waitFor(() => expect(result.current.preview?.html).toBe('<p>typed</p>'))
    expect(result.current.previewPending).toBe(false)
    act(() => result.current.setDraft('typed more'))
    expect(result.current.previewPending).toBe(true)
  })

  it('mints an artifact a URL, and keeps only what that artifact logged', async () => {
    bridge.answer('content:artifact', () => ({
      url: 'floti-content://artifact/tok1/lesson.html',
      token: 'tok1'
    }))
    const { result } = renderHook(() => useDocument(options({ path: 'C:\\p\\lesson.html', kind: 'html' })))
    await waitFor(() => expect(result.current.artifactUrl).toBe('floti-content://artifact/tok1/lesson.html'))

    act(() => {
      bridge.emit('content:artifactConsole', { level: 'error', message: 'mine', source: 'floti-content://artifact/tok1/lesson.html', line: 1 })
      bridge.emit('content:artifactConsole', { level: 'error', message: 'theirs', source: 'floti-content://artifact/tok2/other.html', line: 1 })
    })
    expect(result.current.artifactConsole.map((entry) => entry.message)).toEqual(['mine'])
  })

  it('resolves a wikilink from inside an artifact through main, and answers null where nothing does', async () => {
    bridge.answer('content:wikilink', ({ target }) => ({ path: target === 'b' ? 'C:\\p\\notes\\b.md' : null }))
    const { result } = renderHook(() => useDocument(options()))
    await expect(result.current.resolveWikilink('b')).resolves.toBe('C:\\p\\notes\\b.md')
    await expect(result.current.resolveWikilink('nowhere')).resolves.toBeNull()
    expect(bridge.invoked('content:wikilink')[0]).toEqual({ scopePath: ROOT, target: 'b', from: PATH })
  })
})
