import type { SessionRecord } from '@floti/core'
import { isCommandChild, sessionRef, type SessionRef } from '@floti/core/types'
import { isPlainSession } from './sessionView'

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
  if (status !== 'exited' || id === null || isCommandChild(session) || isPlainSession(session)) return null
  return { id, agent: agent ?? undefined }
}

/**
 * Each session here that ended and goes on in a later row, to that row: one
 * resumed, by whoever and from wherever, is the same session.
 */
export function wentOnAs(sessions: readonly SessionRecord[]): Map<number, number> {
  const newest = new Map<string, number>()
  for (const { id, thread } of sessions) if (thread !== undefined) newest.set(thread, Math.max(id, newest.get(thread) ?? id))
  return new Map(
    sessions.flatMap(({ id, thread, status }) => {
      const to = thread === undefined ? undefined : newest.get(thread)
      return to === undefined || to === id || status === 'running' ? [] : [[id, to] as const]
    })
  )
}

/** The rows that go once these went on: theirs, and those of the commands they had, which are not run again. */
export const rowsLeft = (sessions: readonly SessionRecord[], wentOn: ReadonlyMap<number, number>): Set<number> =>
  new Set([
    ...wentOn.keys(),
    ...sessions.flatMap((each) =>
      isCommandChild(each) && each.status !== 'running' && each.parentId != null && wentOn.has(each.parentId) ? [each.id] : []
    )
  ])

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
