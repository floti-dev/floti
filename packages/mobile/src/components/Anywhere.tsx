import { useState } from 'react'
import { View } from 'react-native'
import { useStore } from '../hosts'
import { anywhereOf } from '../hosts/anywhere'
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
  const change = (reachAnywhere: boolean) => {
    if (!reachAnywhere && (byDoor || host.relayed())) {
      navigation.navigate('ChangeRoute', { hostId: host.id, change: 'off' })
      return
    }
    setAsking(true)
    setFailure(null)
    host
      .request('settings:write', { reachAnywhere })
      .catch((error: unknown) => setFailure(error instanceof Error ? error.message : String(error)))
      .finally(() => setAsking(false))
  }
  return (
    <Island>
      <View>
        <Toggle
          label="Reach this computer from anywhere"
          on={on}
          disabled={!online || asking}
          onChange={change}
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
            onPress={() => navigation.navigate('ChangeRoute', { hostId: host.id, change: 'newAddress' })}
          />
        </View>
      )}
    </Island>
  )
}

const useStyles = makeStyles(() => ({
  line: { paddingHorizontal: space.lg, paddingBottom: space.md },
  failure: { gap: space.sm, paddingHorizontal: space.lg, paddingBottom: space.md },
  address: { paddingHorizontal: space.lg, paddingVertical: space.md }
}))
