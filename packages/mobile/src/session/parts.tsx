import { useState } from 'react'
import { View } from 'react-native'
import { Button } from '../components/Button'
import { Empty } from '../components/Empty'
import { Loading } from '../components/Loading'
import type { HostSession, HostState } from '../runtime/types'
import { StatusLine } from './chat/StatusLine'

interface NoConversationProps {
  phase: 'loading' | 'none' | 'unknown'
  online: boolean
  /** Whether what the session is doing is known as it is now. */
  live: boolean
  ended: boolean
  folder: string | undefined
  session: HostSession | null
  /** Null for one whose screen cannot be looked at. */
  onTerminal: (() => void) | null
}

/** In place of a chat there is none of, saying which of the reasons it is. */
export function NoConversation({ phase, online, live, ended, folder, session, onTerminal }: NoConversationProps) {
  // Its room stays, as the message box stands under it.
  if (phase === 'loading') return online ? <Loading /> : <View style={{ flex: 1 }} />
  if (phase === 'none') {
    return (
      <Empty title={ended ? 'Nothing was said' : 'Nothing said yet'} detail={folder} action={live && session && <StatusLine session={session} />} />
    )
  }
  return (
    <Empty
      title="Can’t show this conversation"
      action={
        online &&
        onTerminal && (
          <>
            <Button small icon="terminal" label="Open terminal" onPress={onTerminal} />
            {live && session && <StatusLine session={session} />}
          </>
        )
      }
    />
  )
}

/** What the session's program is called, as its host last said. */
export function useBackendName(state: HostState, id: string | null): string | null {
  const names = state.state === 'online' ? state.welcome.backends : null
  const [held, setHeld] = useState(names)
  if (names !== null && names !== held) setHeld(names)
  return (names ?? held)?.find((backend) => backend.id === id)?.name ?? id
}
