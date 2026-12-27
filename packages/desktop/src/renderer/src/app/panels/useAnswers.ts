import { useCallback, useEffect, useRef, useState } from 'react'
import type { SessionPrompt } from '@floti/core/types'
import { Answering, RequestFailed, stateOf } from '@floti/core/chat'
import type { CapsuleAnswer, CapsuleRequest } from '@floti/ui'
import { HostRequestError } from '../../../../shared/host/client'
import { bridgeFor } from '../bridge'
import { askedFor } from './sessionSubject'

/** Only the time is read: an answer sets no timer of its own. */
const clock = { now: () => performance.now(), after: (ms: number, run: () => void) => { const timer = setTimeout(run, ms); return () => clearTimeout(timer) } }

/** The host's refusal as the answering logic reads it; anything else may have gone through. */
const ask = async (host: string, hostSessionId: number, promptId: string, answer: CapsuleAnswer): Promise<void> => {
  try {
    await bridgeFor(host).invoke('session:answerPrompt', { hostSessionId, promptId, answer })
  } catch (error) {
    throw error instanceof HostRequestError ? new RequestFailed('refused', error.code, error.message) : error
  }
}

export interface Answers {
  /** What a child asks and where its answer stands, for its capsule, or null for what its own panel alone can answer. */
  requestOf: (child: number, prompt: SessionPrompt) => CapsuleRequest | null
  give: (child: number, prompt: SessionPrompt, answer: CapsuleAnswer) => void
}

/**
 * The answers given from the capsules of one session, each prompt answered
 * once. `order` names what stands in them, one over the other: as it changes,
 * a press already on its way was meant for what was there before, and is not
 * taken.
 */
export function useAnswers(host: string, order: string): Answers {
  const [all] = useState(() => new Map<number, Answering>())
  const [, redraw] = useState(0)
  const stops = useRef<Array<() => void>>([])
  useEffect(
    () => () => {
      for (const stop of stops.current) stop()
    },
    []
  )
  useEffect(() => {
    for (const each of all.values()) each.came()
  }, [all, order])

  const requestOf = useCallback(
    (child: number, prompt: SessionPrompt): CapsuleRequest | null => {
      const asked = askedFor(prompt)
      if (asked === null) return null
      const { standing, reason } = stateOf(all.get(child)?.last.get() ?? null, prompt.id)
      return {
        ...asked,
        // One the host will not answer is answered in its own panel.
        answers: standing === 'refused' ? [] : prompt.answers.filter((answer): answer is CapsuleAnswer => answer === 'allowOnce' || answer === 'deny'),
        answered: standing === 'asked' || standing === 'answered',
        problem: reason
      }
    },
    [all]
  )
  const give = useCallback(
    (child: number, prompt: SessionPrompt, answer: CapsuleAnswer): void => {
      let answering = all.get(child)
      if (answering === undefined) {
        answering = new Answering((promptId, given) => ask(host, child, promptId, given as CapsuleAnswer), () => undefined, clock)
        stops.current.push(answering.last.subscribe(() => redraw((count) => count + 1)))
        all.set(child, answering)
      }
      answering.give(prompt, answer)
    },
    [all, host]
  )
  return { requestOf, give }
}
