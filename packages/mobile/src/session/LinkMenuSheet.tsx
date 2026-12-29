import { useState } from 'react'
import { View } from 'react-native'
import { MenuItem } from '../components/MenuItem'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHostState } from '../hosts'
import { whyAway, whyFailed } from '../launch/reasons'
import type { PageProps } from '../navigation/types'

/** What can be done with a plugin's page that a session is about, from its line in the strip. */
export function LinkMenuSheet({ navigation, route }: PageProps<'LinkMenu'>) {
  const { hostId, sessionId, link, title } = route.params
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  const state = useHostState(runtime)
  const [removing, setRemoving] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const away = host && state ? whyAway(state, host) : 'This computer was removed.'
  const why = away ?? refusal
  const remove = () => {
    if (!runtime || !host) return
    setRemoving(true)
    setRefusal(null)
    runtime.request('session:takeLink', { hostSessionId: sessionId, id: link }).then(
      () => {
        if (navigation.isFocused()) navigation.goBack()
      },
      (error: unknown) => {
        setRemoving(false)
        setRefusal(whyFailed(error, host))
      }
    )
  }
  return (
    <Sheet title={title}>
      <View>
        <MenuItem icon="close" label="Remove from this list" off={removing || away !== null} onPress={remove} />
        {why !== null && (
          <Text size="secondary" tone={away === null ? 'danger' : 'warn'} accessibilityLiveRegion="polite" selectable>
            {why}
          </Text>
        )}
      </View>
    </Sheet>
  )
}
