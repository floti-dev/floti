import { useState } from 'react'
import { Pressable, View } from 'react-native'
import { useStore } from '../hosts'
import type { HostRuntime } from '../runtime/types'
import { makeStyles, space } from '../theme'
import { Icon } from './Icon'
import { Fact, Island } from './Island'
import { Text } from './Text'

/** What the last connection to a host left: its version, and the keys it is held to. */
export function HostFacts({ host }: { host: HostRuntime }) {
  const styles = useStyles()
  const facts = useStore(host.facts)
  const [open, setOpen] = useState(false)
  if (!facts) return null
  return (
    <Island>
      <Fact label="Version" value={facts.version} />
      <Pressable
        accessibilityRole="button"
        accessibilityState={{ expanded: open }}
        onPress={() => setOpen(!open)}
        style={({ pressed }) => [styles.row, pressed && styles.pressed]}
      >
        <Text size="secondary" tone="fgMuted">
          Host keys
        </Text>
        <View style={open && styles.turned}>
          <Icon name="chevron" size={16} tone="fgSubtle" />
        </View>
      </Pressable>
      {open && (
        <View style={styles.keys}>
          <Key label="SSH" value={facts.sshHostKey} />
          <Key label="Floti" value={facts.flotiHostKey} />
        </View>
      )}
    </Island>
  )
}

/** A key's fingerprint, by its name. */
export function Key({ label, value }: { label: string; value: string }) {
  return (
    <View>
      <Text size="small" tone="fgSubtle">
        {label}
      </Text>
      <Text size="meta" tone="fgMuted" mono selectable>
        {value}
      </Text>
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  row: {
    minHeight: 48,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingLeft: space.lg,
    paddingRight: space.md
  },
  pressed: { backgroundColor: colors.hover },
  turned: { transform: [{ rotate: '90deg' }] },
  keys: { gap: space.sm, paddingHorizontal: space.lg, paddingVertical: 14 }
}))
