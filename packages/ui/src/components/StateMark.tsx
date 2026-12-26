import type { JSX } from 'react'
import { cn } from '../lib/cn'
import { sessionStateMark, type SessionState, type StateShape } from '../lib/sessionstate'

const SHAPE: Record<StateShape, JSX.Element> = {
  open: <path d="M6 1.8A4.2 4.2 0 1 1 1.8 6" />,
  ring: <circle cx="6" cy="6" r="3.4" strokeWidth="1.4" />,
  dotted: <circle cx="6" cy="6" r="3.4" strokeWidth="1.4" strokeDasharray="0.1 2.57" />,
  tick: <path d="M2.6 6.4 5 8.8 9.5 3.6" />,
  disc: <circle cx="6" cy="6" r="4" fill="currentColor" stroke="none" />,
  cross: <path d="M2.8 2.8 9.2 9.2M9.2 2.8 2.8 9.2" />
}

/**
 * What a session is doing, as a mark of its own shape as well as its own
 * colour (DESIGN.md 5, "The session's state"). It says nothing to a screen
 * reader: what is beside it says the state in words (`SESSION_STATE_LABEL`).
 */
export function StateMark({
  state,
  size = 12,
  className
}: {
  /** `lost` while the session's host cannot be reached, null where the window cannot tell. */
  state: SessionState | 'lost' | null
  size?: number | undefined
  className?: string | undefined
}): JSX.Element {
  const { shape, tone } = sessionStateMark(state)
  return (
    <svg
      viewBox="0 0 12 12"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      aria-hidden
      data-state-mark={state ?? 'unknown'}
      className={cn('shrink-0', tone, className)}
    >
      {SHAPE[shape]}
    </svg>
  )
}

/** Whether a host is connected, as a ring. What is beside it says the same in words. */
export function HostMark({ connected, size = 9 }: { connected: boolean; size?: number | undefined }): JSX.Element {
  return (
    <span
      aria-hidden
      data-host-mark={connected ? 'connected' : 'away'}
      style={{ width: size, height: size }}
      className={cn('shrink-0 rounded-full border-[1.6px]', connected ? 'border-success' : 'border-fg-subtle')}
    />
  )
}
