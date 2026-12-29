import { useCallback, useEffect, useLayoutEffect, useRef } from 'react'
import type { ArtifactRef } from '@floti/core/types'
import type { SettingsSectionId } from '@floti/ui'

/** What an agent's `desktop_open` changes in the window beside the panel it opens. */
export type AgentView =
  /** The file at `path` is scrolled to `line`. */
  | { view: 'line'; host: string; path: string; line: number }
  /** The file at `path` shows what `session` and those below it changed in it. */
  | { view: 'changes'; host: string; path: string; session: number }
  /** The artifact shows its newest version, whichever was picked. */
  | { view: 'newest'; ref: ArtifactRef }
  /** The folder `path` is open in the tree of the project at `root`. */
  | { view: 'folder'; host: string; root: string; path: string }
  /** The user is offered History, with `search` typed in, or one conversation of it. */
  | { view: 'history'; host: string; session: number; search: string; conversation?: string }
  | { view: 'section'; section: SettingsSectionId }

export interface AgentViewsDeps {
  /** Whether what opens for a session is seen at once. A new function whenever its answers may have changed. */
  isOnShow: (host: string, session: number) => boolean
  show: (view: AgentView) => void
}

/**
 * Shows what a session's agent asked for at once where the session is on show,
 * and otherwise when the user goes to it: the last of each kind, so that it is
 * what the agent said last.
 */
export function useAgentViews({ isOnShow, show }: AgentViewsDeps): (view: AgentView, host: string, session: number) => void {
  const waiting = useRef(new Map<string, { host: string; session: number; view: AgentView }>())
  const latest = useRef(show)
  useLayoutEffect(() => {
    latest.current = show
  })
  useEffect(() => {
    for (const [key, { host, session, view }] of waiting.current) {
      if (!isOnShow(host, session)) continue
      waiting.current.delete(key)
      latest.current(view)
    }
  }, [isOnShow])
  return useCallback(
    (view, host, session) => {
      const key = JSON.stringify([host, session, view.view])
      waiting.current.delete(key)
      if (isOnShow(host, session)) latest.current(view)
      else waiting.current.set(key, { host, session, view })
    },
    [isOnShow]
  )
}
