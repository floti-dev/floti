import type { JSX } from 'react'
import { changedAt, countsSpoken, DIFF_LINES, linesOf, pathOf, type DiffLine, type LineCounts } from '@floti/core/chat'
import type { FileEdit } from '@floti/core/chat'
import { cn } from '../../lib/cn'
import { useChatWorld } from './context'
import { More, useWhole } from './More'

/** How many lines were added and removed. */
export function Counts({ added, removed }: LineCounts): JSX.Element {
  return (
    <span role="img" aria-label={countsSpoken({ added, removed })} className="flex shrink-0 gap-1 text-meta tabular-nums">
      {added > 0 && <span className="text-success">+{added}</span>}
      {removed > 0 && <span className="text-danger">−{removed}</span>}
    </span>
  )
}

/** A file's name or path that opens it. It stands over the press of a line that it is in. */
export function FileLink({ path, line = null, className, children }: { path: string; line?: number | null; className?: string; children: string }): JSX.Element {
  const { actions } = useChatWorld()
  return (
    <button
      type="button"
      title={path}
      aria-label={`Open ${children}`}
      data-opens-panel=""
      onClick={() => actions.onOpenFile(path, line)}
      className={cn('relative min-w-0 text-left underline-offset-2 hover:text-fg hover:underline focus-visible:text-fg', className)}
    >
      {children}
    </button>
  )
}

/** Each file that was changed, with its diff. */
export function Files({ id, edits }: { id: string; edits: readonly FileEdit[] }): JSX.Element[] {
  const { folder } = useChatWorld()
  return edits.map((edit, index) => (
    // One call can change a file twice.
    <div key={index}>
      <div className="flex items-center justify-between gap-2.5 px-3 pt-2 pb-0.5">
        <FileLink path={edit.movedTo ?? edit.path} line={changedAt(edit)} className="font-mono text-code break-all text-fg select-text">
          {pathOf(edit, folder)}
        </FileLink>
        <Counts added={edit.added} removed={edit.removed} />
      </div>
      <Diff id={`${id} ${String(index)}`} edit={edit} />
    </div>
  ))
}

/** One file's changed lines. A long one wraps, so nothing scrolls sideways. */
export function Diff({ id, edit }: { id: string; edit: FileEdit }): JSX.Element {
  const lines = linesOf(edit)
  const left = Math.max(0, lines.length - DIFF_LINES)
  const { whole, more } = useWhole(`diff ${id}`, left === 0 ? null : `Show ${String(left)} more ${left === 1 ? 'line' : 'lines'}`)
  const digits = String(lines.reduce((most, { number }) => Math.max(most, number ?? 0), 0)).length
  const numbered = lines.some(({ number }) => number !== null)
  return (
    <div className="pt-1 pb-1.5 font-mono text-code">
      {(whole ? lines : lines.slice(0, DIFF_LINES)).map((line, index) => (
        <Line key={index} line={line} digits={numbered ? digits : 0} />
      ))}
      {more !== null && <More {...more} className="mt-1 ml-1 font-sans" />}
      {more === null && edit.truncated && <p className="px-3 pt-1.5 font-sans text-meta text-fg-muted">Diff cut. The whole change is on the computer.</p>}
    </div>
  )
}

const SIGNS = { added: '+', removed: '−', same: '' } as const

function Line({ line: { kind, number, text }, digits }: { line: DiffLine; digits: number }): JSX.Element {
  if (kind === 'place') return <p className="px-3 py-0.5 text-meta text-fg-muted">{text}</p>
  return (
    <div className={cn('flex pr-2.5', digits === 0 && 'pl-1.5', kind === 'added' && 'bg-diff-added', kind === 'removed' && 'bg-diff-removed')}>
      {digits > 0 && (
        <span className="shrink-0 pr-1 text-right text-fg-muted tabular-nums select-none" style={{ width: `calc(${String(Math.max(3, digits))}ch + 14px)` }}>
          {number}
        </span>
      )}
      <span className={cn('w-4 shrink-0 text-center select-none', kind === 'added' ? 'text-success' : 'text-danger')}>{SIGNS[kind]}</span>
      <span className={cn('min-w-0 flex-1 break-words whitespace-pre-wrap select-text', kind === 'same' ? 'text-fg-muted' : 'text-fg')}>{text}</span>
    </div>
  )
}
