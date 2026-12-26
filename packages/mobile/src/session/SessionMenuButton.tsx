import { IconButton } from '../components/IconButton'
import { useAppNavigation } from '../navigation/types'
import type { HostId, HostSession } from '../runtime/types'

/** Opens the session's menu. An ended session has none. */
export function SessionMenuButton({ hostId, session }: { hostId: HostId; session: HostSession | null }) {
  const navigation = useAppNavigation()
  if (!session) return null
  return (
    <IconButton
      icon="more"
      label="Session menu"
      onPress={() => navigation.navigate('SessionMenu', { hostId, sessionId: session.id })}
    />
  )
}
