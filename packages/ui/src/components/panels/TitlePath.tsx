import { Fragment, type JSX } from 'react'
import { cn } from '../../lib/cn'
import type { PaneRect } from '@floti/core/types'
import { CaretIcon } from '../icons'
import { GroupIcon } from './GroupIcon'

export interface TitlePathProps {
  /** From what holds it to what is on show: a project and its session, a group and its panel. */
  parts: readonly string[]
  /** Where the panels stand of the group that holds it. Absent for none. */
  layout?: readonly PaneRect[] | undefined
}

/** What is on show, in the title bar. */
export function TitlePath({ parts, layout }: TitlePathProps): JSX.Element | null {
  if (parts.length === 0) return null
  return (
    <>
      {layout !== undefined && (
        <span className="shrink-0 text-fg-muted">
          <GroupIcon layout={layout} />
        </span>
      )}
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
