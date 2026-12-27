import { useCallback, useLayoutEffect, useRef } from 'react'
import {
  DEFAULT_SETTINGS,
  isCommandChild,
  sessionViewKey,
  withSessionView,
  type AppSettings,
  type SessionRecord,
  type SessionView
} from '@floti/core/types'
import { sessionChats } from '../chat/useSessionChat'

export interface SessionViews {
  /** The view a session's panel shows: the one last chosen for it, or the one new sessions open in. */
  viewOf: (host: string, session: SessionRecord) => SessionView
  show: (host: string, session: number, view: SessionView) => void
  /** Sessions went on as others, by row id on one host: each keeps its view and what was written in its chat. */
  wentOn: (pairs: ReadonlyMap<number, number>, host: string) => void
}

/** Which view each session's panel shows, kept on this device. */
export function useSessionViews(settings: AppSettings | null, write: (patch: Pick<AppSettings, 'sessionViews'>) => void): SessionViews {
  const { sessionViews: views, newSessionView } = settings ?? DEFAULT_SETTINGS
  // Two choices in a row build on each other, before the first is written.
  const latest = useRef(views)
  useLayoutEffect(() => {
    latest.current = views
  }, [views])
  const keep = useCallback(
    (next: AppSettings['sessionViews']) => {
      latest.current = next
      write({ sessionViews: next })
    },
    [write]
  )
  const show = useCallback(
    (host: string, session: number, view: SessionView) => keep(withSessionView(latest.current, sessionViewKey(host, session), view)),
    [keep]
  )
  const wentOn = useCallback(
    (pairs: ReadonlyMap<number, number>, host: string) => {
      let next = latest.current
      for (const [from, to] of pairs) {
        sessionChats.resumed(host, from, to)
        const view = next[sessionViewKey(host, from)]
        if (view !== undefined) next = withSessionView(next, sessionViewKey(host, to), view)
      }
      if (next !== latest.current) keep(next)
    },
    [keep]
  )
  return {
    viewOf: (host, session) => (hasChat(session) ? (views[sessionViewKey(host, session.id)] ?? newSessionView) : 'terminal'),
    show,
    wentOn
  }
}

/** Whether a session has a chat: a command has no conversation. */
export const hasChat = (session: SessionRecord): boolean => !isCommandChild(session)
