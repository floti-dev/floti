import type { ReactNode } from 'react'
import { ScrollView, useWindowDimensions, View } from 'react-native'
import { Button } from '../components/Button'
import { IconButton } from '../components/IconButton'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { Toggle } from '../components/Toggle'
import { useStore } from '../hosts'
import type { PageProps } from '../navigation/types'
import { AS_IT_COMES, type BarKey, keysOf, moved, othersThan } from '../session/terminal/bar'
import { KeyFace } from '../session/terminal/KeyFace'
import { arrange, autocorrects, barKeys, setAutocorrect } from '../session/terminal/typing'
import { makeStyles, space, TOUCH } from '../theme'

/** Which keys are over the keyboard in a terminal, and in which order. */
export function TerminalKeysSheet(_: PageProps<'TerminalKeys'>) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  const own = useStore(barKeys)
  const corrects = useStore(autocorrects)
  const shown = keysOf(own)
  return (
    <Sheet title="Terminal keys">
      <View style={styles.toggle}>
        <Toggle label="Autocorrect" on={corrects} onChange={setAutocorrect} />
      </View>
      <ScrollView nestedScrollEnabled style={{ maxHeight: height * 0.55 }}>
        {shown.map((key, index) => (
          <Line key={key.id} of={key}>
            {index > 0 && (
              <IconButton icon="up" label={`Move ${key.name} up`} onPress={() => arrange(moved(own, key.id, -1))} />
            )}
            {index < shown.length - 1 && (
              <IconButton icon="down" label={`Move ${key.name} down`} onPress={() => arrange(moved(own, key.id, 1))} />
            )}
            <IconButton
              icon="close"
              label={`Remove ${key.name}`}
              onPress={() => arrange(own.filter((id) => id !== key.id))}
            />
          </Line>
        ))}
        <Text size="label" tone="fgMuted" accessibilityRole="header" style={styles.more}>
          More keys
        </Text>
        {othersThan(own).map((key) => (
          <Line key={key.id} of={key}>
            <IconButton icon="plus" label={`Add ${key.name}`} onPress={() => arrange([...own, key.id])} />
          </Line>
        ))}
      </ScrollView>
      <Button label="Reset" disabled={own === AS_IT_COMES} onPress={() => arrange(AS_IT_COMES)} />
    </Sheet>
  )
}

function Line({ of: { label, icon, name }, children }: { of: BarKey; children: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={styles.line}>
      <View style={styles.key}>
        <KeyFace label={label} icon={icon} tone="soft" />
      </View>
      <Text numberOfLines={1} style={styles.name}>
        {name}
      </Text>
      {children}
    </View>
  )
}

const useStyles = makeStyles(() => ({
  // Its row has room at its sides that the sheet has already.
  toggle: { marginHorizontal: -space.xl },
  line: { minHeight: TOUCH, flexDirection: 'row', alignItems: 'center' },
  key: { minWidth: 40, alignItems: 'center' },
  name: { flex: 1, marginLeft: space.md },
  more: { paddingTop: space.lg, paddingBottom: space.sm }
}))
