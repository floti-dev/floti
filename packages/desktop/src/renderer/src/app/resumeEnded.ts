import type { SessionRecord } from '@floti/core'
import { findTab, isCommandChild, openTab, paneId, type PaneLayout, replaceSessionTabs, sessionRef } from '@floti/core/types'
import { heldIn, type ArrangementPlace, type HeldChange } from './arrangements'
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

/**
 * Puts session `resumed` in the tab of the ended one it goes on from, in each
 * arrangement that has it, or in a new tab where that was closed meanwhile.
 */
export function resumedInPlace(
  layout: PaneLayout,
  { onShow, others }: ArrangementPlace,
  ended: number,
  resumed: number,
  host: string
): PaneLayout {
  const ref = sessionRef(resumed, host)
  const placed = replaceSessionTabs(layout, new Map([[ended, resumed]]), host)
  if (!onShow || findTab(placed, paneId(ref)) !== null || heldIn(others, paneId(sessionRef(ended, host)))) return placed
  return openTab(placed, ref)
}

/** The window's own ways to take a session, change its panes and forget a session. */
export interface GoOnSteps {
  readonly adopt: (record: SessionRecord) => void
  readonly commitHeld: (op: HeldChange) => void
  readonly close: (id: number) => Promise<boolean>
}

/**
 * Shows `resumed` where session `ended` was, and forgets the ended one.
 *
 * The panes change once. An ended session closes at once, before the window has
 * drawn the resumed one, and a second change would be measured against the
 * sessions drawn last and drop the resumed one's tab as a session that is gone.
 */
export function goOnInPlace(host: string, ended: number, resumed: SessionRecord, steps: GoOnSteps): void {
  steps.adopt(resumed)
  steps.commitHeld((current, place) => resumedInPlace(current, place, ended, resumed.id, host))
  void steps.close(ended)
}
