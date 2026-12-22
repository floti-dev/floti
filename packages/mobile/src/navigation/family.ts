import { CommonActions } from '@react-navigation/native'
import { useCallback } from 'react'
import { pagesTo } from '../hosts/family'
import type { HostRuntime } from '../runtime/types'
import { useAppNavigation } from './types'

/** Goes from one session's page to another's in its family, leaving only its ancestors' pages under it. */
export function useOpenInFamily(runtime: HostRuntime): (sessionId: number) => void {
  const navigation = useAppNavigation()
  return useCallback(
    (sessionId) =>
      navigation.dispatch((state) => {
        const routes = pagesTo(state.routes, runtime.id, sessionId, runtime.sessions.get().list)
        return CommonActions.reset({ ...state, routes, index: routes.length - 1 } as typeof state)
      }),
    [navigation, runtime]
  )
}
