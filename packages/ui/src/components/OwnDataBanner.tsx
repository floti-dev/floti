import type { JSX } from 'react'
import { NOTICE_BAR } from '../lib/notice'
import { IconButton } from './IconButton'
import { CloseIcon, WarnIcon } from './icons'

export interface OwnDataBannerProps {
  /** Why the copy stopped, in words that name no row of it. */
  reason: string
  onDismiss: () => void
}

/**
 * Says that copying what only the desktop's own database holds into the local host
 * stopped part way, as a strip above the tabs like the version guard.
 *
 * Nothing is lost: the desktop's database is never written by the copy, and the host
 * keeps every whole batch it was sent, so this is a fact to know rather than
 * something to fix. Dismissible for the session; it does not come back once
 * a later attempt finishes.
 */
export function OwnDataBanner({ reason, onDismiss }: OwnDataBannerProps): JSX.Element {
  return (
    <div
      role="status"
      data-own-data-banner
      className={NOTICE_BAR}
    >
      <WarnIcon width={14} height={14} className="shrink-0 text-warn" />
      {/* The reason last, so a narrow window cuts it, which the tooltip still has. */}
      <span className="min-w-0 flex-1 truncate" title={reason}>
        Floti could not copy history, usage and configuration versions to this PC’s host:{' '}
        <span className="text-fg-muted">{reason.replace(/\.$/, '')}.</span>
      </span>
      <IconButton size="sm" label="Dismiss" title="Dismiss until the next launch" onClick={onDismiss}>
        <CloseIcon width={14} height={14} />
      </IconButton>
    </div>
  )
}
