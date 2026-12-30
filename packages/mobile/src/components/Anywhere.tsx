import { useState } from 'react'
import { View } from 'react-native'
import { useStore } from '../hosts'
import { anywhereOf, turnOff } from '../hosts/anywhere'
import { useAppNavigation } from '../navigation/types'
import type { HostRuntime } from '../runtime/types'
import { makeStyles, space } from '../theme'
import { Button } from './Button'
import { Details } from './Details'
import { Island } from './Island'
import { Text } from './Text'
import { Toggle } from './Toggle'

/** The switch for reaching a computer from anywhere, and its new address. Nothing for a host that cannot do it. */
export function Anywhere({ host }: { host: HostRuntime }) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const byDoor = useStore(host.host).door !== undefined
  const route = useStore(host.route)
  const online = useStore(host.state).state === 'online'
  const [asking, setAsking] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  if (!route) return null
  const { on, line, trouble } = anywhereOf(route)
  const ask = (change: () => Promise<unknown>) => {
    setAsking(true)
    setFailure(null)
    change()
      .catch((error: unknown) => setFailure(error instanceof Error ? error.message : String(error)))
      .finally(() => setAsking(false))
  }
  return (
    <Island>
      <View>
        <Toggle
          label="Allow phone access from any network"
          on={on}
          disabled={!online || asking}
          onChange={(reachAnywhere) => {
            // It is the only way there for a phone added by a code, which could not turn it on again.
            if (!reachAnywhere && byDoor) navigation.navigate('RouteOff', { hostId: host.id })
            else ask(() => (reachAnywhere ? host.request('settings:write', { reachAnywhere }) : turnOff(host)))
          }}
        />
        {line !== null && (
          <Text size="small" tone={trouble ? 'warn' : 'fgSubtle'} style={styles.line}>
            {line}
          </Text>
        )}
        {failure !== null && (
          <View style={styles.failure}>
            <Text size="secondary" tone="danger">
              Couldn’t change it
            </Text>
            <Details>{failure}</Details>
          </View>
        )}
      </View>
      {route.address !== null && (
        <View style={styles.address}>
          <Button
            small
            label="New address"
            disabled={!online || asking}
            onPress={() => ask(() => host.request('route:newAddress', null))}
          />
        </View>
      )}
    </Island>
  )
}

const useStyles = makeStyles(() => ({
  line: { paddingHorizontal: space.xl, paddingBottom: space.md },
  failure: { gap: space.sm, paddingHorizontal: space.xl, paddingBottom: space.md },
  address: { paddingHorizontal: space.xl, paddingVertical: space.md }
}))
