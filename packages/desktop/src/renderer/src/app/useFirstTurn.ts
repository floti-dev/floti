import { useCallback, useEffect, useMemo, useRef } from 'react'

/** A text for a session the user has yet to start, held while the launcher is open. */
export interface FirstTurn {
  /** Holds `text` for the next session the launcher starts on `host`. Resolves to why it was not sent, or null. */
  hold: (host: string, text: string) => Promise<string | null>
  /** The launcher started `session` on `host`. */
  launched: (host: string, session: number) => void
}

/** The launcher was closed without starting one. */
export const NOT_SENT = 'Not sent: no session was started.'
export const ELSEWHERE = 'Not sent: the session is on another computer than the artifact.'

export function useFirstTurn(launcherOpen: boolean, send: (host: string, session: number, text: string) => Promise<string | null>): FirstTurn {
  const held = useRef<{ host: string; text: string; answer: (why: string | null) => void } | null>(null)
  const drop = useCallback(() => {
    held.current?.answer(NOT_SENT)
    held.current = null
  }, [])
  // The launcher closed: whatever it did not start, nothing starts now.
  useEffect(() => (launcherOpen ? drop : undefined), [launcherOpen, drop])
  return useMemo(
    () => ({
      hold: (host, text) => {
        drop()
        return new Promise((answer) => {
          held.current = { host, text, answer }
        })
      },
      launched: (host, session) => {
        const waiting = held.current
        if (waiting === null) return
        held.current = null
        if (waiting.host !== host) waiting.answer(ELSEWHERE)
        else void send(host, session, waiting.text).then(waiting.answer)
      }
    }),
    [drop, send]
  )
}
