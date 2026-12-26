import type { JSX } from 'react'
import { cn } from '../lib/cn'

/** What says what a session was started as: quieter words after its name, with nothing round them. */
export const TAG = 'inline-block max-w-[160px] shrink-0 truncate align-middle font-sans text-meta'

export interface AgentTagProps {
  /** The agent the session was started as (`lead`, `research-lead`). */
  name: string
  /**
   * The agent is no longer among its host's agents: the tag still says what
   * the session was started as, in the tone of what is off.
   */
  gone?: boolean | undefined
  className?: string | undefined
  /** The crumb names its tag for the drivers (`data-crumb="tag"`). */
  'data-crumb'?: string | undefined
  'data-crumb-tag'?: string | undefined
}

/**
 * The agent tag: marks a session started as an agent everywhere it is named,
 * after its name (on its tab, its row in the Sessions tree, the sessions pane
 * and History) and leading its crumb. The session is named after its folder,
 * as any session is; the tag says what it was started as.
 */
export function AgentTag({ name, gone = false, className, ...data }: AgentTagProps): JSX.Element {
  return (
    <span
      data-agent-tag={name}
      data-agent-gone={gone ? 'true' : undefined}
      className={cn(TAG, gone ? 'text-off' : 'text-fg-subtle', className)}
      {...data}
    >
      {name}
    </span>
  )
}
