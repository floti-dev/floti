import { View } from 'react-native'
import { useStore } from '../hosts'
import { targetOf } from '../hosts/address'
import type { HostRuntime } from '../runtime/types'
import { makeStyles, space } from '../theme'
import { Fact, Island, Section } from './Island'
import { Text } from './Text'

/** The keys a host is held to, and what is known of it. */
export function HostKeys({ host }: { host: HostRuntime }) {
  const styles = useStyles()
  const facts = useStore(host.facts)
  const { address } = useStore(host.host)
  return (
    <>
      {facts && (
        <Section title="Host keys">
          <Island>
            <View style={styles.keys}>
              <Key label="SSH" value={facts.sshHostKey} />
              <Key label="Floti" value={facts.flotiHostKey} />
              <Text size="small" tone="fgSubtle">
                Pinned. Floti checks these keys every time it connects and stops if one changes.
              </Text>
            </View>
          </Island>
        </Section>
      )}
      <Section title="Details">
        <Island>
          <Fact label="SSH target" value={targetOf(address)} />
          {facts && <Fact label="Floti host" value={facts.version} />}
        </Island>
      </Section>
    </>
  )
}

function Key({ label, value }: { label: string; value: string }) {
  return (
    <View>
      <Text size="small" tone="fgMuted">
        {label}
      </Text>
      <Text size="meta" mono selectable>
        {value}
      </Text>
    </View>
  )
}

const useStyles = makeStyles(() => ({ keys: { gap: space.sm, paddingHorizontal: space.lg, paddingVertical: 14 } }))
