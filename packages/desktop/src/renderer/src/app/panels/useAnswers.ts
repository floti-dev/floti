import { useCallback, useEffect, useRef, useSyncExternalStore } from 'react'
import type { SessionPrompt } from '@floti/core/types'
import { Answering, Cell, QUICK_MS, RequestFailed, stateOf } from '@floti/core/chat'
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

/** The answers given in this window, by host and session: what is answered in one place stands as answered in every other. */
const given = new Map<string, Answering>()
const standing = new Cell(0)

function answeringOf(host: string, session: number): Answering {
  const key = `${host}\n${String(session)}`
  let answering = given.get(key)
  if (answering === undefined) {
    answering = new Answering((promptId, answer) => ask(host, session, promptId, answer as CapsuleAnswer), () => undefined, clock)
    answering.last.subscribe(() => standing.set(standing.get() + 1))
    given.set(key, answering)
  }
  return answering
}

/** What a session asks and where its answer stands, or null for what its own panel alone can answer. */
export function requestOn(host: string, session: number, prompt: SessionPrompt): CapsuleRequest | null {
  const asked = askedFor(prompt)
  if (asked === null) return null
  const { standing: stands, reason } = stateOf(given.get(`${host}\n${String(session)}`)?.last.get() ?? null, prompt.id)
  return {
    ...asked,
    // One the host will not answer is answered in its own panel.
    answers: stands === 'refused' ? [] : prompt.answers.filter((answer): answer is CapsuleAnswer => answer === 'allowOnce' || answer === 'deny'),
    answered: stands === 'asked' || stands === 'answered',
    problem: reason
  }
}

export type GiveAnswer = (host: string, session: number, prompt: SessionPrompt, answer: CapsuleAnswer) => void

/**
 * The answers given from one list of requests, each prompt answered once.
 * `order` names what stands in it, one over the other: as it changes, a press
 * already on its way was meant for what was there before, and is not taken.
 */
export function useHostAnswers(order: string): GiveAnswer {
  // What is drawn from `requestOn` is drawn again at each answer that changes.
  useSyncExternalStore((onChange) => standing.subscribe(onChange), () => standing.get())
  const changed = useRef({ order, at: Number.NEGATIVE_INFINITY })
  useEffect(() => {
    if (changed.current.order !== order) changed.current = { order, at: clock.now() }
  }, [order])

  return useCallback<GiveAnswer>((host, session, prompt, answer) => {
    if (clock.now() - changed.current.at >= QUICK_MS) answeringOf(host, session).give(prompt, answer)
  }, [])
}

export interface Answers {
  requestOf: (child: number, prompt: SessionPrompt) => CapsuleRequest | null
  give: (child: number, prompt: SessionPrompt, answer: CapsuleAnswer) => void
}

/** `useHostAnswers` for the capsules of one session. */
export function useAnswers(host: string, order: string): Answers {
  const give = useHostAnswers(order)
  return {
    requestOf: (child, prompt) => requestOn(host, child, prompt),
    give: (child, prompt, answer) => give(host, child, prompt, answer)
  }
}
