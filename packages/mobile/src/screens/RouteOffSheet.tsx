import { useState } from 'react'
import { View } from 'react-native'
import { Button, Buttons } from '../components/Button'
import { Details } from '../components/Details'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHost, useHostDetails } from '../hosts'
import { turnOff } from '../hosts/anywhere'
import type { PageProps } from '../navigation/types'
import { space } from '../theme'

/** Asks before a computer added by a code is reached from anywhere no more, which shuts this phone out. */
export function RouteOffSheet({ navigation, route }: PageProps<'RouteOff'>) {
  const host = useHost(route.params.hostId)
  const details = useHostDetails(host)
  const [asking, setAsking] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  if (!host || !details) return null
  const off = () => {
    setAsking(true)
    setFailure(null)
    turnOff(host)
      .then(
        () => navigation.goBack(),
        (error: unknown) => setFailure(error instanceof Error ? error.message : String(error))
      )
      .finally(() => setAsking(false))
  }
  return (
    <Sheet title="Turn off reaching it from anywhere?">
      <Text size="secondary" tone="fgMuted">
        {`This phone can’t reach ${details.name} until it’s on again.`}
      </Text>
      {failure !== null && (
        <View style={{ gap: space.sm }}>
          <Text tone="danger">Couldn’t change it</Text>
          <Details>{failure}</Details>
        </View>
      )}
      <Buttons>
        <Button kind="danger" label="Turn off" disabled={asking} onPress={off} />
        <Button kind="quiet" label="Cancel" onPress={() => navigation.goBack()} />
      </Buttons>
    </Sheet>
  )
}
