import { IconButton } from '../components/IconButton'
import { useAppNavigation } from '../navigation/types'
import type { HostId, HostSession } from '../runtime/types'

interface SessionMenuButtonProps {
  hostId: HostId
  session: HostSession | null
  /** Whether its terminal is on the screen. */
  terminal: boolean
}

/** Opens the session's menu. An ended session has none. */
export function SessionMenuButton({ hostId, session, terminal }: SessionMenuButtonProps) {
  const navigation = useAppNavigation()
  if (!session) return null
  return (
    <IconButton
      icon="more"
      label="Session menu"
      onPress={() => navigation.navigate('SessionMenu', { hostId, sessionId: session.id, terminal })}
    />
  )
}
