import type { JSX } from 'react'
import { useSecondsClock } from '../sessionView'
import { isCommandChild, sessionLabel, type FamilyRow, type SessionRecord, type UrgentState } from '@floti/core/types'
import { Capsules, capsulesOf } from '@floti/ui'
import { childCapsule, type SessionNow } from './sessionSubject'
import { useAnswers } from './useAnswers'

export interface SessionCapsulesProps {
  host: string
  /** The session, with what it started under it. */
  family: FamilyRow<SessionRecord>
  /** What a child is doing now. */
  nowOf: (child: SessionRecord) => SessionNow
  /** Whether a child has a panel in the arrangement on show. */
  isOpen: (child: number) => boolean
  /** Whether its first request has the window's one main button. */
  main: boolean
  /** The window's clock, which moves every half minute. */
  now: number
  onOpen: (child: number) => void
}

/** The child sessions and commands of the session whose terminal they stand under. */
export function SessionCapsules({ host, family, nowOf, isOpen, main, now, onOpen }: SessionCapsulesProps): JSX.Element {
  const children = family.children.map((row) => row.session)
  // The window's own clock is too coarse for a command, which counts its seconds.
  const clock = useSecondsClock(now, children.some((child) => child.status === 'running' && isCommandChild(child)))
  const stateOf = (session: SessionRecord): UrgentState | null => nowOf(session).state
  const promptOf = (child: SessionRecord) => {
    const { state, prompt } = nowOf(child)
    return state === 'waiting' ? prompt : undefined
  }
  const answers = useAnswers(host, children.map((child) => `${String(child.id)}:${promptOf(child)?.id ?? ''}`).join(' '))
  const capsules = capsulesOf(
    family,
    (child) => {
      const prompt = promptOf(child)
      return {
        ...childCapsule(child, nowOf(child), sessionLabel(child), clock),
        request: prompt === undefined ? null : answers.requestOf(child.id, prompt),
        open: isOpen(child.id)
      }
    },
    stateOf
  )
  return (
    <div className="flex max-h-[45%] shrink-0 flex-col border-t border-border bg-surface px-[22px] pb-3.5">
      <div className="flex min-h-0 w-full max-w-[760px] flex-col">
        <Capsules
          capsules={capsules}
          main={main}
          onOpen={onOpen}
          onAnswer={(id, answer) => {
            const child = children.find((each) => each.id === id)
            const prompt = child && promptOf(child)
            if (prompt !== undefined) answers.give(id, prompt, answer)
          }}
        />
      </div>
    </div>
  )
}
