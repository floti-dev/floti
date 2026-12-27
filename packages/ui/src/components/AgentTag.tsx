import type { JSX } from 'react'
import { cn } from '../lib/cn'

/** A word about the thing named before it: plain and quiet, with no pill (DESIGN.md 4). */
export const TAG = 'inline-block max-w-[160px] shrink-0 truncate align-middle font-sans text-meta text-fg-subtle'

export interface AgentTagProps {
  /** The agent the session was started as (`lead`, `research-lead`). */
  name: string
  /**
   * The agent is no longer among its host's agents: the tag is drawn as what
   * is off, and still says what the session was started as.
   */
  gone?: boolean | undefined
  className?: string | undefined
}

/**
 * The agent tag: marks a session started as an agent everywhere it is named,
 * after its name (its row in the Sessions tree, the sessions pane and
 * History). The session is named after its folder,
 * as any session is; the tag says what it was started as.
 */
export function AgentTag({ name, gone = false, className }: AgentTagProps): JSX.Element {
  return (
    <span
      data-agent-tag={name}
      data-agent-gone={gone ? 'true' : undefined}
      className={cn(TAG, gone && 'text-off', className)}
    >
      {name}
    </span>
  )
}
