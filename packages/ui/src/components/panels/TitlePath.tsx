import { Fragment, type JSX } from 'react'
import { cn } from '../../lib/cn'
import { CaretIcon, SplitIcon } from '../icons'

export interface TitlePathProps {
  /** From what holds it to what is on show: a project and its session, a group and its panel. */
  parts: readonly string[]
  isGroup?: boolean | undefined
}

/** What is on show, in the title bar. */
export function TitlePath({ parts, isGroup = false }: TitlePathProps): JSX.Element | null {
  if (parts.length === 0) return null
  return (
    <>
      {isGroup && <SplitIcon width={14} height={14} className="shrink-0 text-fg-muted" />}
      <h1 data-title-path title={parts.join(' › ')} className="flex min-w-0 items-center gap-2 text-body text-fg-muted">
        {parts.map((part, at) => {
          const isLast = at === parts.length - 1
          return (
            <Fragment key={at}>
              {at > 0 && <CaretIcon width={9} height={9} className="shrink-0 text-fg-subtle" />}
              {/* What holds it gives way first. */}
              <span className={cn('min-w-0 truncate', isLast ? 'text-strong text-fg' : 'shrink-[4]')}>{part}</span>
            </Fragment>
          )
        })}
      </h1>
    </>
  )
}
