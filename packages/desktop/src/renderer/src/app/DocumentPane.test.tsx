import { fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ContentDocument } from '@floti/core'
import { bridge } from './bridge.testkit'
import { noteDocument } from './document.testkit'
import { DocumentPane, documentKind, documentModes, type DocumentMode, type DocumentPaneProps } from './DocumentPane'
import { drafts } from './drafts'

/**
 * A note's file panel: which of Preview, Source and Edit is on screen, and the
 * draft that outlives the panel going out of sight.
 */
vi.mock('./bridge', () => import('./bridge.testkit'))

const ROOT = 'C:\\p'
const PATH = 'C:\\p\\notes\\a.md'
const KEY = PATH.toLowerCase()

let onDisk: ContentDocument

// jsdom does no layout: the editor watches its size and the reading view
// scrolls to its top, and here both are no-ops - as `installLayoutStandIns`
// makes them for the ui package's own editor tests.
beforeAll(() => {
  Element.prototype.scrollTo ??= function scrollTo() {}
  globalThis.ResizeObserver ??= class {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  }
})

beforeEach(() => {
  onDisk = noteDocument(PATH, 'notes/a.md', '# A\n', 'h1', '<h1>A</h1>')
  bridge.answer('content:document', () => onDisk)
  bridge.answer('content:snapshots', () => [])
  bridge.answer('content:render', () => onDisk.rendered!)
})

afterEach(() => {
  bridge.reset()
  drafts.set(KEY, null)
})

function tab(mode: DocumentMode, over: Partial<DocumentPaneProps> = {}): DocumentPaneProps {
  return {
    scopePath: ROOT,
    path: PATH,
    kind: 'markdown',
    mode,
    source: <p>the plain file view</p>,
    highlight: null,
    draftKey: KEY,
    onDirtyChange: vi.fn(),
    onHighlight: vi.fn(() => Promise.resolve({ lines: [], language: 'markdown', highlighted: false, tooLarge: false, tookMs: 0 })),
    onOpenPath: vi.fn(),
    onBrokenLink: vi.fn(),
    onOpenExternal: vi.fn(),
    ...over
  }
}

const editor = (): HTMLTextAreaElement => screen.getByRole('textbox', { name: 'Edit notes/a.md' }) as HTMLTextAreaElement

describe('documentKind', () => {
  it('renders markdown and HTML, and leaves everything else to the file view', () => {
    expect(documentKind('C:\\p\\README.md')).toBe('markdown')
    expect(documentKind('C:\\p\\notes\\x.MARKDOWN')).toBe('markdown')
    expect(documentKind('C:\\p\\report.htm')).toBe('html')
    expect(documentKind('C:\\p\\app.ts')).toBeNull()
    expect(documentKind('C:\\p\\md')).toBeNull()
  })
})

describe('DocumentPane', () => {
  it('previews the note, and shows the file view for Source', async () => {
    const { rerender } = render(<DocumentPane {...tab('preview')} />)
    expect(await screen.findByRole('heading', { level: 1, name: 'A' })).toBeTruthy()
    rerender(<DocumentPane {...tab('source')} />)
    expect(screen.getByText('the plain file view')).toBeTruthy()
    expect(screen.queryByRole('heading', { level: 1, name: 'A' })).toBeNull()
  })

  it('reads a note a link leads to for its card, once the pointer has rested on it', async () => {
    const other = noteDocument('C:\\p\\notes\\b.md', 'notes/b.md', '# B\n', 'h2', '<p>What B says.</p>')
    onDisk = noteDocument(PATH, 'notes/a.md', '[b](b.md)\n', 'h1', '<a href="#" data-wikilink-path="C:\\p\\notes\\b.md">b</a>')
    const asked: string[] = []
    bridge.answer('content:document', ({ path }) => {
      asked.push(path)
      return path === PATH ? onDisk : other
    })
    const onOpenPath = vi.fn()
    render(<DocumentPane {...tab('preview', { onOpenPath })} />)
    const link = await screen.findByRole('link', { name: 'b' })
    expect(asked).not.toContain('C:\\p\\notes\\b.md')
    fireEvent.pointerOver(link)
    const card = await screen.findByRole('tooltip')
    expect(card.textContent).toBe(`${other.file.title}What B says.`)
    expect(onOpenPath).not.toHaveBeenCalled()
  })

  it('keeps a draft through the panel going out of sight, says it is unsaved, and forgets it once saved', async () => {
    const onDirtyChange = vi.fn()
    const first = render(<DocumentPane {...tab('edit', { onDirtyChange })} />)
    await waitFor(() => expect(editor().value).toBe('# A\n'))
    fireEvent.change(editor(), { target: { value: '# A\ndrafted\n' } })
    await waitFor(() => expect(onDirtyChange).toHaveBeenLastCalledWith(true))
    expect(drafts.get(KEY)).toEqual({ content: '# A\ndrafted\n', baseHash: 'h1' })

    // Another panel comes to the front: this one unmounts, and comes back with the draft.
    first.unmount()
    render(<DocumentPane {...tab('edit', { onDirtyChange })} />)
    await waitFor(() => expect(editor().value).toBe('# A\ndrafted\n'))
    expect(screen.getByText('Unsaved changes')).toBeTruthy()

    bridge.answer('content:write', ({ content }) => {
      onDisk = noteDocument(PATH, 'notes/a.md', content, 'h2')
      return { ok: true, unchanged: false, snapshotId: 1, file: onDisk.content }
    })
    fireEvent.click(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() => expect(onDirtyChange).toHaveBeenLastCalledWith(false))
    expect(drafts.get(KEY)).toBeNull()
  })

  it('forgets the draft when the edit is typed back to what is on disk', async () => {
    render(<DocumentPane {...tab('edit')} />)
    await waitFor(() => expect(editor().value).toBe('# A\n'))
    fireEvent.change(editor(), { target: { value: '# A!\n' } })
    await waitFor(() => expect(drafts.get(KEY)).not.toBeNull())
    fireEvent.change(editor(), { target: { value: '# A\n' } })
    await waitFor(() => expect(drafts.get(KEY)).toBeNull())
  })

  it('opens a wikilink from inside an artifact once main says where it points', async () => {
    const onOpenPath = vi.fn()
    bridge.answer('content:artifact', () => ({ url: 'floti-content://artifact/t/lesson.html', token: 't' }))
    bridge.answer('content:wikilink', () => ({ path: 'C:\\p\\notes\\b.md' }))
    onDisk = { ...noteDocument('C:\\p\\lesson.html', 'lesson.html', '<p>x</p>', 'h1'), rendered: null }
    onDisk.file.kind = 'html'
    render(<DocumentPane {...tab('preview', { path: 'C:\\p\\lesson.html', kind: 'html', onOpenPath })} />)
    const frame = (await screen.findByTitle(/^lesson/)) as HTMLIFrameElement
    // Posted again on every try: the frame can be on screen before the
    // document behind it has loaded, and a click that early resolves nothing.
    await waitFor(() => {
      window.dispatchEvent(
        new MessageEvent('message', { data: { floti: 'wikilink', target: 'b', heading: 'Why' }, source: frame.contentWindow })
      )
      expect(onOpenPath).toHaveBeenCalledWith('C:\\p\\notes\\b.md', { heading: 'Why', line: null, isFolder: false })
    })
  })
})

describe('documentModes', () => {
  const said = (of: Partial<Parameters<typeof documentModes>[0]>) => {
    const { options, chosen, title } = documentModes({ kind: 'markdown', mode: 'preview', onChange: vi.fn(), ...of })
    return [options.map(({ name }) => name).join(' '), chosen, title]
  }

  it('offers Edit for a note and not for an artifact', () => {
    expect(said({ mode: 'edit' })).toEqual(['Preview Source Edit', 'edit', undefined])
    expect(said({ kind: 'html', mode: 'source' })).toEqual(['Preview Source', 'source', undefined])
  })

  it('offers no Edit for a note the host says is read-only, says why, and shows Preview for Edit', () => {
    expect(said({ mode: 'edit', readOnly: 'Its own config.' })).toEqual(['Preview Source', 'preview', 'Its own config.'])
  })
})

describe('a read-only note', () => {
  it('opens in no editor when asked for Edit, and is shown as its preview', async () => {
    render(<DocumentPane {...tab('edit', { readOnly: "It is Claude Code's own config." })} />)
    expect(await screen.findByRole('heading', { level: 1, name: 'A' })).toBeTruthy()
    expect(screen.queryByRole('textbox', { name: 'Edit notes/a.md' })).toBeNull()
  })
})
