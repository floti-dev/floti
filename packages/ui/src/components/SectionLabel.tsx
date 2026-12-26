import type { JSX, ReactNode } from 'react'
import { cn } from '../lib/cn'
import { CaretIcon } from './icons'

export interface SectionLabelProps {
  children: ReactNode
  /** How many are under it. */
  count?: number | undefined
  /** Makes the label the button that folds what is under it, with an arrow before it. */
  fold?: { folded: boolean; onToggle: () => void } | undefined
  /** At its right: the group's own actions. */
  trailing?: ReactNode | undefined
  className?: string | undefined
}

/** The name of a group in a list, over its rows (DESIGN.md 4). */
export function SectionLabel({ children, count, fold, trailing, className }: SectionLabelProps): JSX.Element {
  const words = (
    <>
      <span className="truncate">{children}</span>
      {count !== undefined && <span className="shrink-0 font-normal text-fg-subtle tabular-nums">{count}</span>}
    </>
  )
  return (
    <div className={cn('flex h-7 min-w-0 items-center gap-1 px-2 text-label text-fg-muted', className)}>
      {fold === undefined ? (
        <span className="flex min-w-0 flex-1 items-center gap-1.5">{words}</span>
      ) : (
        <button
          type="button"
          aria-expanded={!fold.folded}
          onClick={fold.onToggle}
          className="flex min-w-0 flex-1 items-center gap-1.5 rounded-small text-left transition-colors hover:text-fg"
        >
          <CaretIcon width={10} height={10} className={cn('shrink-0 text-fg-subtle transition-transform', !fold.folded && 'rotate-90')} />
          {words}
        </button>
      )}
      {trailing}
    </div>
  )
}
