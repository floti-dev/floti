import type { JSX, ReactNode } from 'react'
import { useEffect, useMemo, useRef, useState } from 'react'
import type { EditorHighlight, FileChangeState, FileView as FileViewData } from '@floti/core'
import { changedLineSet } from '@floti/core/types'
import { cn } from '../lib/cn'
import { languageName } from '../lib/languages'
import { FOOT_BUTTON, PANE_FOOT } from '../lib/paneFoot'
import { showInFileManager } from '../lib/platform'
import { formatBytes } from '../lib/time'
import { Button } from './Button'
import { CodeEditor, type CodeEditorHandle, type EditorLineMarks, type EditorStatus } from './CodeEditor'
import { CodeIcon, DocIcon, FolderIcon, WarnIcon, WrapIcon } from './icons'

/**
 * A file, read beside the session changing it.
 *
 * Read-only on purpose: this is the place to watch a file change, and VS Code
 * is one click away to change it. The code sits on the pane itself, with the
 * lines that differ from the last commit on the tint of an added line, and a
 * status line along the bottom saying where the caret is and what the file is.
 */

export interface FileViewProps {
  /** The file as last read, or null while the first read is in flight. */
  view: FileViewData | null
  /** The read itself failed: Floti does not open the file, or its host could not be asked. */
  error: string | null
  wrap: boolean
  onWrapChange: (wrap: boolean) => void
  /** Tokenises for the editor's underlay. Must be stable across renders. */
  onHighlight: ((path: string, source: string) => Promise<EditorHighlight>) | null
  onCaretChange?: ((caret: { line: number; column: number }) => void) | undefined
  /** Shows a path in this PC's file manager; absent for a host on another computer, whose paths are not here. */
  onReveal?: ((path: string) => void) | undefined
  /** Null where VS Code is not installed. */
  onOpenInEditor: (() => void) | null
  /**
   * A place to open on - a line Ctrl+P's text search matched, with the words
   * it matched selected, or a line a session's agent opened it at. Applied
   * once per object, when the file is there to apply it to; a new object is a
   * new jump. It takes the keyboard unless `focus` is false.
   */
  reveal?: { line: number; term: string | null; focus?: boolean } | null | undefined
}

/** Where `reveal` lands in `content`: the term on its line, or the line's start. */
export function revealRange(content: string, line: number, term: string | null): { start: number; end: number } {
  const lines = content.split('\n')
  const index = Math.min(Math.max(line, 1), lines.length) - 1
  let start = 0
  for (let i = 0; i < index; i += 1) start += (lines[i]?.length ?? 0) + 1
  const text = lines[index] ?? ''
  const at = term === null || term === '' ? -1 : text.toLowerCase().indexOf(term.toLowerCase())
  return at < 0 ? { start, end: start } : { start: start + at, end: start + at + (term?.length ?? 0) }
}

/** Marks from how the file stands against the last commit; none for a file wholly new. */
function marksOf(changes: FileChangeState | undefined): EditorLineMarks | null {
  if (changes?.kind !== 'tracked') return null
  if (changes.lines.changedCount === 0 && changes.lines.removedCount === 0) return null
  return { changed: changedLineSet(changes.lines), removedAfter: new Set(changes.lines.removedAfter) }
}

export function FileView({
  view,
  error,
  wrap,
  onWrapChange,
  onHighlight,
  onCaretChange,
  onReveal,
  onOpenInEditor,
  reveal = null
}: FileViewProps): JSX.Element {
  const [caret, setCaret] = useState({ line: 1, column: 1 })
  const editorRef = useRef<CodeEditorHandle | null>(null)
  const revealed = useRef<object | null>(null)
  const [status, setStatus] = useState<EditorStatus | null>(null)
  // Recomputed only when the changes do, so the editor's gutter is not handed a
  // fresh object on every caret move.
  const changes = view?.changes
  const marks = useMemo(() => marksOf(changes), [changes])

  useEffect(() => {
    onCaretChange?.(caret)
  }, [caret, onCaretChange])

  const readable = view !== null && view.error === null && view.exists && !view.binary && !view.tooLarge
  useEffect(() => {
    if (reveal === null || !readable || revealed.current === reveal) return
    revealed.current = reveal
    const { start, end } = revealRange(view.content, reveal.line, reveal.term)
    editorRef.current?.select(start, end, reveal.focus !== false)
  }, [reveal, readable, view])

  if (error !== null) {
    return (
      <Notice icon={<WarnIcon width={18} height={18} className="text-danger" />} title="This file could not be read">
        {error}
      </Notice>
    )
  }
  if (view === null) {
    return <p className="px-5 py-4 text-secondary text-fg-subtle">Reading&hellip;</p>
  }
  if (view.error !== null) {
    return (
      <Notice icon={<WarnIcon width={18} height={18} className="text-warn" />} title="Floti will not show this">
        {view.error}
      </Notice>
    )
  }

  const handOff = (
    <div className="mt-4 flex items-center justify-center gap-2">
      {onOpenInEditor !== null && view.exists && (
        <Button size="sm" icon={<CodeIcon width={16} height={16} />} onClick={onOpenInEditor}>
          Open in VS Code
        </Button>
      )}
      {onReveal !== undefined && (
        <Button size="sm" icon={<FolderIcon width={16} height={16} />} onClick={() => onReveal(view.path)}>
          {showInFileManager()}
        </Button>
      )}
    </div>
  )

  if (!view.exists) return <FileMissing>{handOff}</FileMissing>
  if (view.binary) {
    return (
      <Notice icon={<DocIcon width={18} height={18} className="text-fg-subtle" />} title="Not a text file">
        {formatBytes(view.size)} of binary content.
        {handOff}
      </Notice>
    )
  }
  if (view.tooLarge) {
    return (
      <Notice icon={<DocIcon width={18} height={18} className="text-fg-subtle" />} title="Too large to read here">
        {formatBytes(view.size)}
        {handOff}
      </Notice>
    )
  }

  return (
    <div data-file-view-pane={view.relPath} className="@container flex h-full min-h-0 flex-col">
      <div className="relative min-h-0 flex-1 pt-1">
        {/* Over the editor, which stays: what is written next is followed there. */}
        {view.content === '' && (
          <p role="status" className="pointer-events-none absolute inset-x-0 top-20 z-10 text-center text-secondary text-fg-muted">
            This file is empty
          </p>
        )}
        <CodeEditor
          surface="file"
          path={view.path}
          value={view.content}
          onChange={noEdit}
          readOnly
          bare
          marks={marks}
          wrap={wrap}
          onHighlight={onHighlight}
          onCaretChange={setCaret}
          onStatusChange={setStatus}
          ariaLabel={`Contents of ${view.relPath}`}
          ref={editorRef}
        />
      </div>
      <footer className={cn(PANE_FOOT, 'gap-3.5 whitespace-nowrap')}>
        <span data-file-caret>
          Ln {caret.line}, Col {caret.column}
        </span>
        <span className="hidden @[360px]:inline">{languageName(status?.language ?? 'plaintext')}</span>
        {view.eol !== null && <span className="hidden @[360px]:inline" title="Line endings">{view.eol === 'mixed' ? 'Mixed line endings' : view.eol}</span>}
        <span className="flex-1" />
        <button
          type="button"
          aria-pressed={wrap}
          onClick={() => onWrapChange(!wrap)}
          title={wrap ? 'Turn off line wrapping' : 'Wrap long lines'}
          className={FOOT_BUTTON}
        >
          <WrapIcon width={12} height={12} />
          Wrap
        </button>
        <span className="hidden @[360px]:inline">Read only</span>
      </footer>
    </div>
  )
}

/** The editor is read-only, so there is nothing to do with a change. */
const noEdit = (): void => undefined

/** A file that is not on disk. */
export function FileMissing({ children }: { children?: ReactNode }): JSX.Element {
  return (
    <Notice icon={<DocIcon width={18} height={18} className="text-fg-subtle" />} title="File moved or deleted">
      {children}
    </Notice>
  )
}

function Notice({ icon, title, children }: { icon: ReactNode; title: string; children: ReactNode }): JSX.Element {
  return (
    <div role="status" className="flex h-full items-start justify-center px-6 pt-20">
      <div className="max-w-[440px] text-center">
        <div className="flex justify-center">{icon}</div>
        <p className="mt-2.5 text-strong text-fg">{title}</p>
        <div className="mt-1 text-secondary text-fg-muted">{children}</div>
      </div>
    </div>
  )
}
