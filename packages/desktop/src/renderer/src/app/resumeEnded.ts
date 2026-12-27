import type { SessionRecord } from '@floti/core'
import { isCommandChild, sessionRef, type SessionRef } from '@floti/core/types'
import { isPlainTab } from './sessionView'

/** What an ended session's bar resumes it by: its conversation, and the agent it was started as. */
export interface EndedConversation {
  readonly id: string
  readonly agent: string | undefined
}

/**
 * The conversation an ended session can be resumed by, whether it crashed,
 * ended or was stopped. Null for one that runs, one lost with its host (the
 * restore offer brings that back), a command and a plain session.
 */
export function endedConversation(session: SessionRecord): EndedConversation | null {
  const { status, claudeSessionId: id, agent } = session
  if (status !== 'exited' || id === null || isCommandChild(session) || isPlainTab(session)) return null
  return { id, agent: agent ?? undefined }
}

/** The window's own ways to take a session, change its panels and forget a session. */
export interface GoOnSteps {
  readonly adopt: (record: SessionRecord) => void
  /** Whether the ended session still has a panel anywhere. */
  readonly isHeld: boolean
  readonly replace: (pairs: ReadonlyMap<number, number>, host: string) => void
  readonly show: (session: SessionRef) => void
  readonly close: (id: number) => Promise<boolean>
}

/**
 * Shows `resumed` where session `ended` was, in each arrangement that has it,
 * or in its own where that was closed meanwhile, and forgets the ended one.
 *
 * The panels change first. An ended session closes at once, before the window
 * has drawn the resumed one, and what has no session left would be let go.
 */
export function goOnInPlace(host: string, ended: number, resumed: SessionRecord, steps: GoOnSteps): void {
  steps.adopt(resumed)
  steps.replace(new Map([[ended, resumed.id]]), host)
  if (!steps.isHeld) steps.show(sessionRef(resumed.id, host))
  void steps.close(ended)
}
