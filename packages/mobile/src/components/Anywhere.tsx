import { useState } from 'react'
import { View } from 'react-native'
import { useRelayed, useStore } from '../hosts'
import { anywhereOf } from '../hosts/anywhere'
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
  const route = useStore(host.route)
  const online = useStore(host.state).state === 'online'
  const relayed = useRelayed(host)
  const [asking, setAsking] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  if (!route) return null
  const { on, line, trouble } = anywhereOf(route, relayed)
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
          label="Reach this computer from anywhere"
          on={on}
          disabled={!online || asking}
          onChange={(reachAnywhere) => ask(() => host.request('settings:write', { reachAnywhere }))}
        />
        <Text size="small" tone={trouble ? 'warn' : 'fgSubtle'} style={styles.line}>
          {line}
        </Text>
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
          <Text size="small" tone="fgSubtle" style={styles.words}>
            A new address ends the old one for every phone.
          </Text>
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
  line: { paddingHorizontal: space.lg, paddingBottom: space.md },
  failure: { gap: space.sm, paddingHorizontal: space.lg, paddingBottom: space.md },
  address: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingHorizontal: space.lg,
    paddingVertical: space.md
  },
  words: { flex: 1 }
}))
