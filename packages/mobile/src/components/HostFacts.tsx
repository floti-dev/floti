import { useState } from 'react'
import { Pressable, View } from 'react-native'
import { useStore } from '../hosts'
import { chatLine, inShort } from '../runtime/steps'
import type { HostRuntime } from '../runtime/types'
import { control, makeStyles, space } from '../theme'
import { Icon } from './Icon'
import { Fact, Island } from './Island'
import { Text } from './Text'

/** What the last connection to a host left: its version, the keys it is held to and where its time went. */
export function HostFacts({ host }: { host: HostRuntime }) {
  const styles = useStyles()
  const facts = useStore(host.facts)
  const tried = useStore(host.tried)
  const chat = useStore(host.chat)
  const took = [tried && inShort(tried), chat && chatLine(chat)].filter(Boolean).join('\n')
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
        <Text tone="fgMuted">
          Host keys
        </Text>
        <View style={open && styles.turned}>
          <Icon name="chevron" size={16} tone="fgSubtle" />
        </View>
      </Pressable>
      {open && (
        <View style={styles.keys}>
          {facts.sshHostKey !== null && <Key label="SSH" value={facts.sshHostKey} />}
          <Key label="Floti" value={facts.flotiHostKey} />
        </View>
      )}
      {took !== '' && (
        <Text size="meta" tone="fgSubtle" style={styles.took}>
          {took}
        </Text>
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

const useStyles = makeStyles(({ fills }) => ({
  row: {
    minHeight: control.formRow,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingHorizontal: space.xl
  },
  pressed: { backgroundColor: fills.plain },
  turned: { transform: [{ rotate: '90deg' }] },
  took: { paddingHorizontal: space.xl, paddingVertical: space.md },
  keys: { gap: space.sm, paddingHorizontal: space.xl, paddingVertical: 14 }
}))
