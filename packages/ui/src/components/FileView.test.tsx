import { fireEvent, render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import type { FileView as FileViewData } from '@floti/core'
import { installLayoutStandIns } from './CodeEditor.testkit'
import { FileView, revealRange, type FileViewProps } from './FileView'
import { showInFileManager } from '../lib/platform'

installLayoutStandIns()

const VIEW: FileViewData = {
  root: 'C:\\p',
  path: 'C:\\p\\src\\a.ts',
  relPath: 'src/a.ts',
  exists: true,
  size: 30,
  mtimeMs: 0,
  binary: false,
  tooLarge: false,
  content: 'one\ntwo\nthree\nfour\n',
  eol: 'CRLF',
  changes: {
    kind: 'tracked',
    lines: { changed: [[2, 3]], removedAfter: [4], changedCount: 2, removedCount: 1 }
  },
  error: null
}

function renderView(overrides: Partial<FileViewProps> = {}) {
  const props: FileViewProps = {
    view: VIEW,
    error: null,
    wrap: false,
    onWrapChange: vi.fn(),
    onHighlight: null,
    onReveal: vi.fn(),
    onOpenInEditor: vi.fn(),
    ...overrides
  }
  const result = render(<FileView {...props} />)
  return { props, ...result }
}

describe('FileView', () => {
  it('says a file is empty, and follows what is written to it while its end is in view', () => {
    const height = vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(100)
    const scroll = vi.spyOn(Element.prototype, 'scrollHeight', 'get').mockReturnValue(100)
    const { props, rerender } = renderView({ view: { ...VIEW, content: '' } })
    const box = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Contents of src/a.ts' })
    expect(screen.getByText('This file is empty')).toBeTruthy()
    const grows = (content: string, to: number): void => {
      scroll.mockReturnValue(to)
      rerender(<FileView {...props} view={{ ...VIEW, content }} />)
    }
    grows('one\n', 500)
    expect(screen.queryByText('This file is empty')).toBeNull()
    expect(box.scrollTop).toBe(500)

    box.scrollTop = 40
    fireEvent.scroll(box)
    grows('one\ntwo\n', 900)
    expect(box.scrollTop).toBe(40)

    box.scrollTop = 800
    fireEvent.scroll(box)
    grows('another file\n', 1000)
    expect(box.scrollTop).toBe(800)
    height.mockRestore()
    scroll.mockRestore()
  })

  it('shows the file read-only, with the lines that differ from the last commit marked', () => {
    const { container } = renderView()
    const box = screen.getByRole('textbox', { name: 'Contents of src/a.ts' }) as HTMLTextAreaElement
    expect(box.value).toBe(VIEW.content)
    expect(box.readOnly).toBe(true)

    fireEvent.keyDown(box, { key: 'Tab' })
    fireEvent.change(box, { target: { value: 'typed over' } })
    expect(box.value).toBe(VIEW.content)

    const marked = [...container.querySelectorAll('[data-editor-changed="true"]')].map((n) => n.textContent)
    expect(marked).toEqual(['2', '3'])
    expect(container.querySelector('[data-editor-removed-after="4"]')).not.toBeNull()
  })

  it('says where the caret is, how the lines end, and that it is read only', () => {
    renderView()
    expect(screen.getByText('Ln 1, Col 1')).toBeTruthy()
    expect(screen.getByText('CRLF')).toBeTruthy()
    expect(screen.getByText('Read only')).toBeTruthy()
  })

  it('toggles wrapping from its footer', () => {
    const { props } = renderView()
    fireEvent.click(screen.getByRole('button', { name: 'Wrap' }))
    expect(props.onWrapChange).toHaveBeenCalledWith(true)
  })

  it('says a file is gone, binary or too large, and offers somewhere else to open it', () => {
    const { rerender, props } = renderView({ view: { ...VIEW, exists: false, content: '' } })
    expect(screen.getByText('File moved or deleted')).toBeTruthy()
    // A file that is not there cannot be opened in VS Code; Explorer still can show its folder.
    expect(screen.queryByRole('button', { name: 'Open in VS Code' })).toBeNull()
    fireEvent.click(screen.getByRole('button', { name: showInFileManager() }))
    expect(props.onReveal).toHaveBeenCalledWith(VIEW.path)

    rerender(<FileView {...props} view={{ ...VIEW, binary: true, content: '', size: 2048 }} />)
    expect(screen.getByText('Not a text file')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: 'Open in VS Code' }))
    expect(props.onOpenInEditor).toHaveBeenCalled()

    rerender(<FileView {...props} view={{ ...VIEW, tooLarge: true, content: '', size: 9 * 1024 * 1024 }} />)
    expect(screen.getByText('Too large to read here')).toBeTruthy()
  })

  it('says a read that failed, and is reading until the first answer', () => {
    const { rerender, props } = renderView({ view: null })
    expect(screen.getByText('Reading…')).toBeTruthy()
    rerender(<FileView {...props} view={null} error="C:\\x is not a folder Floti knows" />)
    expect(screen.getByText('This file could not be read')).toBeTruthy()
  })
})

describe('FileView: opened on a text match', () => {
  it('works out where a match lands: the words on their line, or the line itself', () => {
    const text = 'one\r\nTwo words\r\nthree\r\n'
    expect(revealRange(text, 2, 'words')).toEqual({ start: 9, end: 14 })
    expect(text.slice(9, 14)).toBe('words')
    // Matched without regard to case, as the search did.
    expect(revealRange(text, 2, 'two')).toEqual({ start: 5, end: 8 })
    // A line the term is not on, or no term at all, is the line's start.
    expect(revealRange(text, 3, 'words')).toEqual({ start: 16, end: 16 })
    expect(revealRange(text, 99, null)).toEqual({ start: 23, end: 23 })
  })

  it('selects the matched words once, when the file is there to select them in', () => {
    const reveal = { line: 3, term: 'thr' }
    const { rerender, props } = renderView({ view: null, reveal })
    rerender(<FileView {...props} view={VIEW} reveal={reveal} />)
    const box = screen.getByRole('textbox', { name: 'Contents of src/a.ts' }) as HTMLTextAreaElement
    expect([box.selectionStart, box.selectionEnd]).toEqual([8, 11])
    // The same jump is not made again when the file is re-read under it.
    box.setSelectionRange(0, 0)
    rerender(<FileView {...props} view={{ ...VIEW }} reveal={reveal} />)
    expect([box.selectionStart, box.selectionEnd]).toEqual([0, 0])
  })

  it('goes to a line without taking the keyboard when the reveal says not to', () => {
    const terminal = document.createElement('textarea')
    document.body.append(terminal)
    terminal.focus()
    const reveal = { line: 3, term: null, focus: false }
    const { rerender, props } = renderView({ view: null, reveal })
    rerender(<FileView {...props} view={VIEW} reveal={reveal} />)
    const box = screen.getByRole('textbox', { name: 'Contents of src/a.ts' }) as HTMLTextAreaElement
    expect([box.selectionStart, box.selectionEnd]).toEqual([8, 8])
    expect(document.activeElement).toBe(terminal)
    terminal.remove()
  })
})
