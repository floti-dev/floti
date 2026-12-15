import type { JSX } from 'react'
import { cn } from '../lib/cn'
import type { AgentBannerKind } from '../lib/agentBanner'
import { CloseIcon, WarnIcon } from './icons'

export interface VersionBannerProps {
  /** Why the banner is up; only `missing` offers Locate. */
  kind: AgentBannerKind
  /** What the host calls the agent, such as "Claude Code". */
  name: string
  /** The version that was found, raw. */
  version: string | null
  /** The range this build was tested against. */
  range: { min: string; max: string }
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
  version,
  range,
  error,
  onDismiss,
  onLocate
}: VersionBannerProps): JSX.Element {
  return (
    <div
      role="status"
      data-version-banner
      className={cn(
        // Its own small island above the tabs, not a strip fused to them: the
        // canvas shows through around it like everywhere else.
        'flex shrink-0 items-center gap-2.5 rounded-raised border border-warn/30 bg-warn/10 px-3 py-1.5',
        'text-[12px] text-warn'
      )}
    >
      <WarnIcon width={13} height={13} className="shrink-0" />
      <span className="min-w-0 flex-1 truncate">
        {kind === 'outside-range'
          ? `${name} ${version ?? ''} is outside the range Floti was tested against (${range.min} up to ${range.max}). Nothing is blocked; if a launch misbehaves, suspect this first.`
          : kind === 'unanswered'
            ? (error ?? `${name} is installed, but its version is unknown.`)
            : (error ?? `Floti couldn’t find ${name}. Install it, or set its location in Settings, to start sessions with it.`)}
      </span>
      {kind === 'missing' && (
        <button
          type="button"
          data-version-banner-locate
          onClick={onLocate}
          className="shrink-0 rounded px-1.5 py-0.5 underline-offset-2 hover:underline"
        >
          Locate {name}…
        </button>
      )}
      <button
        type="button"
        onClick={onDismiss}
        aria-label="Dismiss"
        title="Dismiss until the next launch"
        className="grid size-5 shrink-0 place-items-center rounded hover:bg-warn/15"
      >
        <CloseIcon width={11} height={11} />
      </button>
    </div>
  )
}
