import { useEffect } from 'react'
import { AppState } from 'react-native'
import { notifying } from '../native/notifying'
import type { HostId } from '../runtime/types'

/** Takes down the notification of a session once its page is on the screen of a phone someone looks at. */
export function useSeen(host: HostId, session: number, focused: boolean): void {
  useEffect(() => {
    if (!focused) return
    const look = () => {
      if (AppState.currentState === 'active') notifying.seen(host, session)
    }
    look()
    const listening = AppState.addEventListener('change', look)
    return () => listening.remove()
  }, [host, session, focused])
}
