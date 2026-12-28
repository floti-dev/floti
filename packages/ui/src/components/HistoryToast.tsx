import type { JSX } from 'react'
import { cn } from '../lib/cn'
import { iconButtonClass } from './IconButton'
import { CloseIcon, HistoryIcon } from './icons'
import { NOTICE_BUTTON, NOTICE_PLAIN } from './NeedsYouToast'

export interface HistoryToastProps {
  /** The session whose agent asked, as every surface names it. */
  name: string
  /** What History would be searched for, or empty for all of it. */
  search: string
  /** It is one past session that Show opens, to read. */
  past?: boolean | undefined
  onShow: () => void
  onClose: () => void
}

/** A session's agent wants to show the user History, which takes the keyboard: Show opens it. */
export function HistoryToast({ name, search, past = false, onShow, onClose }: HistoryToastProps): JSX.Element {
  return (
    <div role="status" data-history-toast={search} className="pointer-events-auto flex w-[330px] max-w-full flex-col gap-1.5 popup px-3.5 py-3">
      <div className="flex items-center gap-2 text-strong text-fg">
        <HistoryIcon width={14} height={14} className="shrink-0" />
        <span className="min-w-0 truncate">{past ? 'A past session' : search === '' ? 'History' : `History: ${search}`}</span>
        <button type="button" aria-label="Close notification" onClick={onClose} className={cn(iconButtonClass('sm'), '-my-1 -mr-1.5 ml-auto')}>
          <CloseIcon width={12} height={12} />
        </button>
      </div>
      <p className="m-0 text-secondary text-fg-muted">From {name}</p>
      <div className="mt-1 flex gap-1.5">
        <button type="button" onClick={onShow} className={cn(NOTICE_BUTTON, NOTICE_PLAIN)}>
          Show
        </button>
      </div>
    </div>
  )
}
