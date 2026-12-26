import type { JSX, RefObject } from 'react'
import { useState } from 'react'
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
      className="floti-editor-find"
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
          <SearchIcon width={11} height={11} className="shrink-0 text-fg-subtle" />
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
            className="shrink-0 tabular-nums text-[10.5px] text-fg-subtle"
          >
            {query === '' ? '' : count === 0 ? 'No results' : `${String(at + 1)} of ${String(count)}`}
          </span>
          <button
            type="button"
            data-editor-find-prev
            aria-label="Previous match"
            title={`Previous match (${keyOf(-1)})`}
            onClick={() => onStep(-1)}
            className="grid size-5 place-items-center rounded text-fg-subtle transition-colors hover:bg-hover hover:text-fg"
          >
            <CaretIcon width={11} height={11} className="-rotate-90" />
          </button>
          <button
            type="button"
            data-editor-find-next
            aria-label="Next match"
            title={`Next match (${keyOf(1)})`}
            onClick={() => onStep(1)}
            className="grid size-5 place-items-center rounded text-fg-subtle transition-colors hover:bg-hover hover:text-fg"
          >
            <CaretIcon width={11} height={11} className="rotate-90" />
          </button>
        </>
      ) : (
        <>
          <span className="shrink-0 text-[10.5px] text-fg-subtle">Go to line</span>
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
      <button
        type="button"
        data-editor-find-close
        aria-label="Close"
        title="Close (Escape)"
        onClick={onClose}
        className="grid size-5 place-items-center rounded text-fg-subtle transition-colors hover:bg-hover hover:text-fg"
      >
        <CloseIcon width={11} height={11} />
      </button>
    </div>
  )
}
