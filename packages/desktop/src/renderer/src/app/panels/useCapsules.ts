import { isCommandChild, sessionLabel, type FamilyRow, type SessionRecord, type UrgentState } from '@floti/core/types'
import { capsulesOf, type Capsule, type CapsuleAnswer } from '@floti/ui'
import { useSecondsClock } from '../sessionView'
import { childCapsule, type SessionNow } from './sessionSubject'
import { useAnswers } from './useAnswers'

export interface CapsulesFrom {
  host: string
  /** The session with what it started under it, once the window has it in a tree. */
  family: FamilyRow<SessionRecord> | undefined
  /** What a child is doing now. */
  nowOf: (child: SessionRecord) => SessionNow
  /** Whether a child has a panel in the arrangement on show. */
  isOpen: (child: number) => boolean
  /** The window's clock, which moves every half minute. */
  now: number
}

export interface CapsulesNow {
  capsules: readonly Capsule[]
  onAnswer: (child: number, answer: CapsuleAnswer) => void
}

/** The child sessions and commands of a session, each with what it asks, and how to answer it. */
export function useCapsules({ host, family, nowOf, isOpen, now }: CapsulesFrom): CapsulesNow {
  const children = (family?.children ?? []).map((row) => row.session)
  // The window's own clock is too coarse for a command, which counts its seconds.
  const clock = useSecondsClock(now, children.some((child) => child.status === 'running' && isCommandChild(child)))
  const stateOf = (session: SessionRecord): UrgentState | null => nowOf(session).state
  const promptOf = (child: SessionRecord) => {
    const { state, prompt } = nowOf(child)
    return state === 'waiting' ? prompt : undefined
  }
  const answers = useAnswers(host, children.map((child) => `${String(child.id)}:${promptOf(child)?.id ?? ''}`).join(' '))
  const capsules =
    family === undefined
      ? []
      : capsulesOf(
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
  return {
    capsules,
    onAnswer: (id, answer) => {
      const child = children.find((each) => each.id === id)
      const prompt = child && promptOf(child)
      if (prompt !== undefined) answers.give(id, prompt, answer)
    }
  }
}
