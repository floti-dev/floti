import type { JSX, RefObject } from 'react'
import { useState } from 'react'
import { IconButton } from './IconButton'
import { CaretIcon, CloseIcon, SearchIcon } from './icons'

/**
 * Find, and go to line, in one strip.
 *
 * One control rather than two, because they are the same gesture - "take me to
 * a place in this file" - and two floating boxes fighting for the same corner
 * is worse than one that knows which question it was opened with.
 *
 * A terminal's find bar is this one too, without the lines.
 */
export function FindBar({
  mode,
  query,
  at,
  count,
  lines = 0,
  enter = 1,
  inputRef,
  onQueryChange,
  onStep,
  onGoToLine,
  onClose
}: {
  mode: 'find' | 'line'
  query: string
  at: number
  count: number
  /** How many lines there are to go to; only `line` reads it. */
  lines?: number
  /** The way Enter goes, Shift+Enter the other: up (-1) where the newest text is at the bottom. */
  enter?: 1 | -1
  inputRef: RefObject<HTMLInputElement | null>
  onQueryChange: (query: string) => void
  onStep: (delta: number) => void
  onGoToLine?: (line: number) => void
  onClose: () => void
}): JSX.Element {
  const [line, setLine] = useState('')
  const keyOf = (step: 1 | -1): string => (step === enter ? 'Enter' : 'Shift+Enter')

  return (
    <div
      data-editor-find-bar={mode}
      className="popup floti-editor-find"
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          event.preventDefault()
          onClose()
          return
        }
        if (event.key !== 'Enter') return
        event.preventDefault()
        if (mode === 'line') {
          const parsed = Number.parseInt(line, 10)
          if (Number.isFinite(parsed)) onGoToLine?.(parsed)
          return
        }
        onStep(event.shiftKey ? -enter : enter)
      }}
    >
      {mode === 'find' ? (
        <>
          <SearchIcon width={14} height={14} className="shrink-0 text-fg-muted" />
          <input
            ref={inputRef}
            data-editor-find
            value={query}
            placeholder="Find"
            spellCheck={false}
            onChange={(event) => onQueryChange(event.target.value)}
          />
          <span
            data-editor-find-count={count}
            className="shrink-0 text-meta text-fg-subtle tabular-nums"
          >
            {query === '' ? '' : count === 0 ? 'No results' : `${String(at + 1)} of ${String(count)}`}
          </span>
          <IconButton
            size="xs"
            data-editor-find-prev
            label="Previous match"
            title={`Previous match (${keyOf(-1)})`}
            onClick={() => onStep(-1)}
          >
            <CaretIcon width={12} height={12} className="-rotate-90" />
          </IconButton>
          <IconButton
            size="xs"
            data-editor-find-next
            label="Next match"
            title={`Next match (${keyOf(1)})`}
            onClick={() => onStep(1)}
          >
            <CaretIcon width={12} height={12} className="rotate-90" />
          </IconButton>
        </>
      ) : (
        <>
          <span className="shrink-0 text-meta text-fg-muted">Go to line</span>
          <input
            ref={inputRef}
            data-editor-goto
            value={line}
            inputMode="numeric"
            placeholder={`1-${String(lines)}`}
            onChange={(event) => setLine(event.target.value.replace(/[^0-9]/g, ''))}
          />
        </>
      )}
      <IconButton size="xs" data-editor-find-close label="Close" title="Close (Escape)" onClick={onClose}>
        <CloseIcon width={12} height={12} />
      </IconButton>
    </div>
  )
}
