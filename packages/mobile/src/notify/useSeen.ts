import { useEffect } from 'react'
import { AppState } from 'react-native'
import { notifying } from '../native/notifying'
import type { HostId } from '../runtime/types'
import type { Outbox } from '../../../core/src/chat/outbox'

/**
 * Once the page of a session is on the screen of a phone someone looks at, takes down its notification, and puts
 * a reply that did not get there from one in the session's box.
 */
export function useSeen(host: HostId, session: number, focused: boolean, outbox: Outbox): void {
  useEffect(() => {
    if (!focused) return
    const look = () => {
      if (AppState.currentState !== 'active') return
      notifying.seen(host, session)
      notifying.unsent(host, session).then(
        (unsent) => unsent && outbox.restore(unsent.text, unsent.used),
        // It stays where it is kept, for the next time.
        () => {}
      )
    }
    look()
    const listening = AppState.addEventListener('change', look)
    const stop = notifying.news.subscribe(look)
    return () => {
      listening.remove()
      stop()
      notifying.left(host, session)
    }
  }, [host, session, focused, outbox])
}
