import { View } from 'react-native'
import type { SessionState } from '../runtime/types'
import { makeStyles } from '../theme'
import { Icon } from './Icon'
import { glyphTone } from './Marks'
import { Text } from './Text'

/** Where a command or a terminal is, after the state its program reports. */
export function ReportedPlace({ state, says, children }: { state: SessionState; says: string; children: string }) {
  const styles = useStyles()
  const text = `${says.charAt(0).toUpperCase()}${says.slice(1)} · ${children}`
  return (
    <View accessible accessibilityLabel={text} style={styles.place}>
      <Icon name="terminal" size={14} tone={glyphTone(state)} />
      <Text size="meta" tone="fgMuted" numberOfLines={1} style={styles.text}>
        {text}
      </Text>
    </View>
  )
}

const useStyles = makeStyles(() => ({
  place: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  text: { flexShrink: 1 }
}))
