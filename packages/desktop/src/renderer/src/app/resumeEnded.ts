import type { SessionRecord } from '@floti/core'
import { findTab, isCommandChild, openTab, paneId, type PaneLayout, replaceSessionTabs, sessionRef } from '@floti/core/types'
import { isPlainTab } from './sessionView'

/** What an ended session's bar resumes it by: its conversation, and the agent it was started as. */
export interface EndedConversation {
  readonly id: string
  readonly agent: string | undefined
}

/**
 * The conversation an ended session can be resumed by, whether it crashed,
 * ended or was stopped. Null for one that runs, one lost with its host (the
 * restore offer brings that back), a command and a plain tab.
 */
export function endedConversation(session: SessionRecord): EndedConversation | null {
  const { status, claudeSessionId: id, agent } = session
  if (status !== 'exited' || id === null || isCommandChild(session) || isPlainTab(session)) return null
  return { id, agent: agent ?? undefined }
}

/** Puts session `resumed` in the tab of the ended one it goes on from, or in a new tab where that was closed meanwhile. */
export function resumedInPlace(layout: PaneLayout, ended: number, resumed: number, host: string): PaneLayout {
  const ref = sessionRef(resumed, host)
  const placed = replaceSessionTabs(layout, new Map([[ended, resumed]]), host)
  return findTab(placed, paneId(ref)) === null ? openTab(placed, ref) : placed
}
