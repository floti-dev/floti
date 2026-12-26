import type { JSX } from 'react'
import { cn } from '../lib/cn'
import type { SessionState } from '../lib/sessionstate'
import { IconButton } from './IconButton'
import { CloseIcon } from './icons'
import { NOTICE_BUTTON, NOTICE_PLAIN, NOTICE_PRIMARY } from './NeedsYouToast'
import { StateMark } from './StateMark'

/** How a row's dot is toned: warn for a child that needs a person or a refused start, danger for an error. */
export type AwayTone = 'needs' | 'danger'

export interface AwayRowView {
  /** Names the row among the list's. */
  key: string
  tone: AwayTone
  /** What it is about, in a few words ("worker-2 needs you"). */
  title: string
  /** The sentence saying more. */
  detail: string
  /** Peek and Open as tab for a child that needs you; Dismiss for a refused start or an error. */
  actions: ReadonlyArray<{ label: 'Preview' | 'Open as tab' | 'Dismiss'; onPress: () => void }>
}

export interface AwayListProps {
  /** The host the window connected to, as the window names it. */
  host: string
  rows: readonly AwayRowView[]
  /** The close button: closes the list in this window until its next connection to the host. */
  onClose: () => void
}

const MARK: Record<AwayTone, SessionState> = { needs: 'waiting', danger: 'error' }

/**
 * While you were away on a host: the notices standing there when this window
 * connected, each saying what it is about, with Peek and Open for a child that
 * needs you and Dismiss for a refused start or an error. The close button
 * closes the list in this window only; the notices stand on the host.
 */
export function AwayList({ host, rows, onClose }: AwayListProps): JSX.Element {
  return (
    <section
      aria-label="While you were away"
      data-away-list
      className="pointer-events-auto flex w-[372px] max-w-full flex-col popup"
    >
      <div className="flex items-center gap-2 pt-2.5 pr-2.5 pb-1.5 pl-3.5 text-strong text-fg">
        <span className="min-w-0 truncate">While you were away on {host}</span>
        <IconButton size="sm" label="Close list" onClick={onClose} className="ml-auto">
          <CloseIcon width={14} height={14} />
        </IconButton>
      </div>
      {rows.map((row) => (
        <div
          key={row.key}
          data-away-row={row.key}
          className="grid grid-cols-[12px_minmax(0,1fr)] items-start gap-x-[9px] px-3.5 py-2"
        >
          <StateMark state={MARK[row.tone]} className="mt-1" />
          <div>
            <div className="text-body text-fg">{row.title}</div>
            <div className="text-secondary text-fg-muted">{row.detail}</div>
            <div className="mt-[7px] flex gap-1.5">
              {row.actions.map((action) => (
                <button
                  key={action.label}
                  type="button"
                  onClick={action.onPress}
                  className={cn(NOTICE_BUTTON, action.label === 'Open as tab' ? NOTICE_PRIMARY : NOTICE_PLAIN)}
                >
                  {action.label}
                </button>
              ))}
            </div>
          </div>
        </div>
      ))}
    </section>
  )
}
