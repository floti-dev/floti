import type { JSX } from 'react'
import { Button } from './Button'
import { WarnIcon } from './icons'
import { NoticeBar } from './NoticeBar'

/**
 * What the window says about this PC's host, when there is something to say:
 *
 * - `updating`: Floti is restarting it onto its own floti (`to`); its
 *   sessions carry over. Nothing to press.
 * - `refused`: it refused this Floti, saying why (`sentence`). Updating Floti
 *   fixes it where the host is the newer side (`update-floti`); anything
 *   else - a floti that cannot serve, an update that did not take - is tried
 *   again (`try-again`).
 * - `unreachable`: no host could be reached or started (`reason`).
 * - `lost`: it stopped without being asked to; Floti starts a new one
 *   (`restarts`) or waits for it to answer.
 *
 * `retrying` says Floti is trying it again by itself right now.
 */
export type HostNoticeState =
  | { kind: 'updating'; to: string }
  | { kind: 'refused'; sentence: string; fix: 'try-again' | 'update-floti'; retrying: boolean }
  | { kind: 'unreachable'; reason: string; retrying: boolean }
  | { kind: 'lost'; restarts: boolean }

export interface HostNoticeProps {
  /** The host, as the window names it: "this PC’s host". */
  hostName: string
  notice: HostNoticeState
  /** Try again: Floti connects to the host now rather than after its wait. */
  onTryAgain: () => void
  /** Where Floti is updated from: what a host newer than this Floti needs. */
  onUpdateFloti: () => void
}

/** Each state in a word, for the notice's accessible name. */
const STATE: Record<HostNoticeState['kind'], string> = {
  updating: 'updating',
  refused: 'refused',
  unreachable: 'not reachable',
  lost: 'stopped'
}

/** The sentence a notice says, as its strip shows it. */
function noticeText(notice: HostNoticeState, hostName: string): string {
  switch (notice.kind) {
    case 'updating':
      return `Updating ${hostName} to ${notice.to}…`
    case 'refused':
      return notice.sentence
    case 'unreachable':
      return `Floti could not reach ${hostName}. ${notice.reason}`
    case 'lost':
      return notice.restarts ? `Starting ${hostName}…` : `Reconnecting to ${hostName}…`
  }
}

/**
 * The one place the window says this PC's host cannot be used, or is being
 * updated, or stopped: a strip above the panels like the version guard, with
 * the action that fixes it as its button. Everything that waits on the host
 * says only that it waits. It goes by itself once the host answers, so it has
 * no close.
 */
export function HostNotice({ hostName, notice, onTryAgain, onUpdateFloti }: HostNoticeProps): JSX.Element {
  const action =
    notice.kind === 'refused' && notice.fix === 'update-floti'
      ? { label: 'Update Floti…', run: onUpdateFloti, busy: false, title: 'Opens Settings › Computers & phones' }
      : notice.kind === 'refused' || notice.kind === 'unreachable'
        ? {
            label: notice.retrying ? 'Trying again…' : 'Try again',
            run: onTryAgain,
            busy: notice.retrying,
            title: undefined
          }
        : null
  return (
    <NoticeBar
      role="status"
      aria-label={`Host ${STATE[notice.kind]}`}
      data-host-notice={notice.kind}
      className="h-auto min-h-9 py-1.5"
      mark={<WarnIcon width={14} height={14} className="text-warn" />}
      action={
        action !== null && (
          <Button
            size="xs"
            data-host-notice-action={notice.kind === 'refused' ? notice.fix : 'try-again'}
            onClick={action.run}
            disabled={action.busy}
            title={action.title}
          >
            {action.label}
          </Button>
        )
      }
    >
      {/* It wraps rather than truncates: a refusal's sentence is the fix. */}
      <span data-host-notice-text className="break-words whitespace-normal">
        {noticeText(notice, hostName)}
      </span>
    </NoticeBar>
  )
}
