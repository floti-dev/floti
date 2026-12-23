import { useState } from 'react'
import { View } from 'react-native'
import { Button } from '../components/Button'
import { Details } from '../components/Details'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHost, useHostDetails } from '../hosts'
import type { PageProps } from '../navigation/types'
import { type Host, type HostRuntime, RequestFailed } from '../runtime/types'
import { space } from '../theme'

const CHANGES = {
  off: {
    title: 'Turn off reaching it from anywhere?',
    label: 'Turn off',
    cuts: ({ name, door }: Host) =>
      door ? `This phone can’t reach ${name} until it’s on again.` : `This phone is connected to ${name} this way now.`,
    ask: (host: HostRuntime) => host.request('settings:write', { reachAnywhere: false })
  },
  newAddress: {
    title: 'Make a new address?',
    label: 'New address',
    cuts: () => 'The old one stops working for phones that use SSH.',
    ask: (host: HostRuntime) => host.request('route:newAddress', null)
  }
} as const

export type RouteChange = keyof typeof CHANGES

/** Asks before a change to how a computer is reached from anywhere that cuts phones off, and says which. */
export function ChangeRouteSheet({ navigation, route }: PageProps<'ChangeRoute'>) {
  const host = useHost(route.params.hostId)
  const details = useHostDetails(host)
  const [asking, setAsking] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  const { title, label, cuts, ask } = CHANGES[route.params.change]
  if (!host || !details) return null
  const change = () => {
    setAsking(true)
    setFailure(null)
    ask(host)
      .then(
        () => navigation.goBack(),
        (error: unknown) => {
          // The change may cut the connection before its answer comes.
          if (error instanceof RequestFailed && error.kind === 'offline') navigation.goBack()
          else setFailure(error instanceof Error ? error.message : String(error))
        }
      )
      .finally(() => setAsking(false))
  }
  return (
    <Sheet title={title}>
      <Text size="secondary" tone="fgMuted">
        {cuts(details)}
      </Text>
      {failure !== null && (
        <View style={{ gap: space.sm }}>
          <Text tone="danger">Couldn’t change it</Text>
          <Details>{failure}</Details>
        </View>
      )}
      <View style={{ gap: 10 }}>
        <Button kind="danger" label={label} disabled={asking} onPress={change} />
        <Button label="Cancel" onPress={() => navigation.goBack()} />
      </View>
    </Sheet>
  )
}
