import { StackActions } from '@react-navigation/native'
import { type RootParams, useAppNavigation } from '../navigation/types'
import type { HostRuntime } from '../runtime/types'
import { outboxOf } from '../session/chat/outboxes'
import type { KeptArtifact } from './artifacts'
import { changeOf, draftWith } from './list'

/**
 * Opens the session that made an artifact with the request begun in its message
 * box. One that has ended is resumed from there, and what is in its box goes
 * with it. One of no session begins a new one.
 */
export function useAskForChanges(host: HostRuntime): (artifact: KeptArtifact) => void {
  const navigation = useAppNavigation()
  return (artifact) => {
    const change = changeOf(artifact)
    const { session } = artifact
    if (session === null) return navigation.navigate('NewSession', { hostId: host.id, message: change })
    const outbox = outboxOf(host, session)
    outbox.write(draftWith(outbox.view.get().draft, change))
    const to = { hostId: host.id, sessionId: session }
    // The artifact may have been opened from that session's chat.
    const under = navigation.getState().routes.at(-2)
    const params = under?.params as Partial<RootParams['Session']> | undefined
    const at = { ...to, group: params?.group, panel: undefined, version: undefined }
    // On that session's page, and on none of what it made.
    if (under?.name === 'Session' && params?.hostId === to.hostId && params.sessionId === session) navigation.dispatch(StackActions.popTo('Session', at))
    else navigation.dispatch(StackActions.push('Session', to))
  }
}
