import { View } from 'react-native'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHostSession } from '../hosts'
import type { PageProps } from '../navigation/types'
import { space } from '../theme'

/** One session. Its chat and its terminal go here. */
export function SessionScreen({ route }: PageProps<'Session'>) {
  const host = useHost(route.params.hostId)
  const details = useHostDetails(host)
  const session = useHostSession(host, route.params.sessionId)
  return (
    <>
      <PageHeader title={session?.name ?? 'Session'} detail={details?.name} />
      <View style={{ padding: space.xl }}>
        <Text tone="fgMuted">{session?.title ?? 'Nothing to show yet.'}</Text>
      </View>
    </>
  )
}
