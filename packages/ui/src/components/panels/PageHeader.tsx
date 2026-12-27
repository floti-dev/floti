import type { JSX, ReactNode } from 'react'
import { IconButton } from '../IconButton'
import { CloseIcon } from '../icons'
import { saidOnce } from './panelState'

export interface PageHeaderProps {
  name: string
  /** What it is, which tells its accessible name from that of a panel called the same: "project". */
  apart?: string | undefined
  icon: ReactNode
  /** What is said under the name: its host, or that it has changes not saved yet. */
  facts: readonly string[]
  onClose: () => void
}

/** The header of a page over the panels: what it is, and the way back to them. */
export function PageHeader({ name, icon, facts, onClose }: PageHeaderProps): JSX.Element {
  const line = saidOnce(name, facts).join(' · ')
  return (
    <header
      data-page-header
      className="flex h-[calc(var(--floti-strip)+12px)] shrink-0 items-center gap-2.5 border-b border-border pr-2 pl-4 text-fg-muted"
    >
      <span className="shrink-0 text-fg">{icon}</span>
      <div className="min-w-0 flex-1">
        <h1 title={name} className="truncate text-heading text-fg">
          {name}
        </h1>
        {line !== '' && (
          <p title={line} className="truncate text-secondary">
            {line}
          </p>
        )}
      </div>
      <IconButton label={`Close ${name}`} title="Close" size="sm" onClick={onClose}>
        <CloseIcon width={14} height={14} />
      </IconButton>
    </header>
  )
}
