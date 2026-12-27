import type { JSX } from 'react'
import { WarnIcon } from './icons'
import { NoticeBar } from './NoticeBar'

export interface OwnDataBannerProps {
  /** Why the copy stopped, in words that name no row of it. */
  reason: string
  onDismiss: () => void
}

/**
 * Says that copying what only the desktop's own database holds into the local host
 * stopped part way, as a strip above the panels like the version guard.
 *
 * Nothing is lost: the desktop's database is never written by the copy, and the host
 * keeps every whole batch it was sent, so this is a fact to know rather than
 * something to fix. Dismissible for the session; it does not come back once
 * a later attempt finishes.
 */
export function OwnDataBanner({ reason, onDismiss }: OwnDataBannerProps): JSX.Element {
  return (
    <NoticeBar
      role="status"
      data-own-data-banner
      mark={<WarnIcon width={14} height={14} className="text-warn" />}
      onClose={onDismiss}
      closeLabel="Dismiss"
      closeTitle="Dismiss until the next launch"
    >
      {/* The reason last, so a narrow window cuts it, which the tooltip still has. */}
      <span title={reason}>
        Floti could not copy history, usage and configuration versions to this PC’s host: {reason.replace(/\.$/, '')}.
      </span>
    </NoticeBar>
  )
}
