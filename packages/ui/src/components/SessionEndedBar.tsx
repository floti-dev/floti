import type { JSX } from 'react'
import { isCrash } from '@floti/core/types'
import { cn } from '../lib/cn'
import { Button } from './Button'
import { CloseIcon, HistoryIcon } from './icons'
import { NoticeBar } from './NoticeBar'
import { StateMark } from './StateMark'

/** A session lost on the host it ran in (its session keeper went), and the way back to it. */
export interface SessionLost {
  /** The host it ran in, as the window names it: "this PC’s host". */
  hostName: string
  /** Whether the host it reconnected to offers this session back yet. */
  restoreReady: boolean
  /** Opens the offer with this session chosen. */
  onRestore: () => void
}

/** The way back to the conversation of a session that has ended. */
export interface SessionResume {
  /** Brings it back in this panel. */
  onResume: () => void
  /** It is on its way. */
  busy: boolean
  /** Why it was refused, in a sentence. */
  refused: string | null
}

export interface SessionEndedBarProps {
  /** Null when the process ended without one being observed. */
  exitCode: number | null
  durationMs: number | null
  onClose: () => void
  /** Set when the session was lost with its host rather than ending. */
  lost?: SessionLost
  /** Set for a session whose conversation can be resumed. */
  resume?: SessionResume | undefined
  /**
   * Set when the host ended the session (Stop, its parent, its parent ending),
   * so the number the system gave its termination is not an exit code: the bar
   * says "Stopped" in the ended tone, as its panel's header does, and never in danger.
   */
  stopped?: boolean
  /**
   * Who stopped it, in the words the bar says ("Stopped by lead", "Stopped by
   * Floti", "Stopped"): set when the host said who ended it. Like `stopped`,
   * it is said in the ended tone with no exit code.
   */
  stoppedBy?: string
}

/**
 * What a terminal pane says once its process is gone.
 *
 * The panel stays: the scrollback is the record of what happened, and a session
 * that ends the moment something goes wrong is exactly the one worth reading.
 * So this reports the outcome and offers the close rather than performing it,
 * with Resume beside it, which brings the conversation back in the same panel.
 *
 * A session lost on its host says so, and offers Restore beside the close:
 * it resumes the conversation through the restore offer the host makes once
 * it is back, so Restore waits until that offer holds this session.
 */
export function SessionEndedBar({
  exitCode,
  durationMs,
  onClose,
  lost,
  resume,
  stopped = false,
  stoppedBy
}: SessionEndedBarProps): JSX.Element {
  // Only a program that exited by itself has an exit code to show.
  const stop = stoppedBy ?? (stopped ? 'Stopped' : undefined)
  const failed = lost === undefined && isCrash({ status: 'exited', exitCode, stopped: stop !== undefined })

  return (
    <NoticeBar
      role="status"
      aria-label={lost === undefined ? 'Session ended' : 'Session lost'}
      data-session-ended={lost === undefined ? 'ended' : 'lost'}
      // An opaque ground: the pane behind the bar is the terminal's own, dark
      // in every theme, and the bar's text is the theme's.
      className={cn('bg-surface', failed ? 'text-danger' : lost !== undefined && 'text-warn')}
      mark={<StateMark state={lost !== undefined ? 'lost' : failed ? 'failed' : 'ended'} />}
      action={
        <span className="flex items-center gap-1">
          {lost !== undefined && (
            <Button
              size="xs"
              kind="quiet"
              icon={<HistoryIcon width={12} height={12} />}
              onClick={lost.onRestore}
              disabled={!lost.restoreReady}
              title={
                lost.restoreReady
                  ? 'Resume this conversation here'
                  : `Waiting for ${lost.hostName}`
              }
            >
              Resume
            </Button>
          )}
          {lost === undefined && resume !== undefined && (
            <Button
              size="xs"
              kind="quiet"
              icon={<HistoryIcon width={12} height={12} />}
              onClick={resume.onResume}
              disabled={resume.busy}
              title="Resume this conversation here"
            >
              Resume
            </Button>
          )}
          <Button size="xs" kind="quiet" icon={<CloseIcon width={12} height={12} />} onClick={onClose}>
            Close panel
          </Button>
        </span>
      }
    >
      <span className="font-medium">
        {lost !== undefined
          ? `Session lost on ${lost.hostName}`
          : stop !== undefined
            ? stop
            : exitCode === null
              ? 'Session ended'
              : failed
                ? `Session exited with code ${String(exitCode)}`
                : 'Session ended'}
      </span>
      {lost === undefined && resume !== undefined && resume.refused !== null ? (
        <span className="ml-2 text-danger" title={resume.refused}>
          {resume.refused}
        </span>
      ) : lost === undefined && durationMs !== null && (
        <span className="ml-2 text-fg-subtle tabular-nums">after {formatDuration(durationMs)}</span>
      )}
    </NoticeBar>
  )
}

/** Coarse on purpose: a session's length is context, not a measurement. */
export function formatDuration(ms: number): string {
  if (ms < 1000) return `${String(Math.max(ms, 0))}ms`

  const seconds = Math.round(ms / 1000)
  if (seconds < 60) return `${String(seconds)}s`

  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${String(minutes)}m ${String(seconds % 60)}s`

  return `${String(Math.floor(minutes / 60))}h ${String(minutes % 60).padStart(2, '0')}m`
}
