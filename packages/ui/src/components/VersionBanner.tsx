import type { JSX } from 'react'
import { NOTICE_BAR } from '../lib/notice'
import type { AgentBannerKind } from '../lib/agentBanner'
import { Button } from './Button'
import { IconButton } from './IconButton'
import { CloseIcon, WarnIcon } from './icons'

export interface VersionBannerProps {
  /** Why the banner is up; only `missing` offers Locate. */
  kind: AgentBannerKind
  /** What the host calls the agent, such as "Claude Code". */
  name: string
  /** Set when the agent's program could not be found or run at all. */
  error?: string | null | undefined
  onDismiss: () => void
  onLocate: () => void
}

/**
 * The version guard for the host's default agent, as a strip above the tabs.
 *
 * A warning and not a gate (SPEC 7). An agent's flags are a stable public
 * surface and a newer CLI is far more likely to work than not, so an app that
 * refused to run outside a tested range would break on someone else's release
 * schedule for no measured reason. What it does instead is make sure that when
 * something *does* misbehave, the first thing the user sees is the one fact
 * that explains it.
 *
 * Dismissible, and dismissed only for the session: this is a fact about the
 * machine, not a notification, and it comes back next launch because it is
 * still true.
 */
export function VersionBanner({
  kind,
  name,
  error,
  onDismiss,
  onLocate
}: VersionBannerProps): JSX.Element {
  return (
    <div
      role="status"
      data-version-banner
      className={NOTICE_BAR}
    >
      <WarnIcon width={14} height={14} className="shrink-0 text-warn" />
      <span className="min-w-0 flex-1 truncate">
        {kind === 'unanswered'
          ? (error ?? `${name} is installed, but its version is unknown.`)
          : (error ?? `Floti could not find ${name}. Install it, or locate it.`)}
      </span>
      {kind === 'missing' && (
        <Button size="sm" data-version-banner-locate onClick={onLocate}>
          Locate {name}…
        </Button>
      )}
      <IconButton size="sm" label="Dismiss" title="Dismiss until the next launch" onClick={onDismiss}>
        <CloseIcon width={14} height={14} />
      </IconButton>
    </div>
  )
}
