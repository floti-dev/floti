import { View } from 'react-native'
import type { SessionState } from '../runtime/types'
import { makeStyles } from '../theme'
import { Facts } from './Facts'
import { Icon } from './Icon'
import { glyphTone } from './Marks'

/** Where a command or a terminal is, after the state its program reports. */
export function ReportedPlace({ state, says, facts }: { state: SessionState; says: string; facts: readonly string[] }) {
  const styles = useStyles()
  const all = [`${says.charAt(0).toUpperCase()}${says.slice(1)}`, ...facts]
  return (
    <View accessible accessibilityLabel={all.join(', ')} style={styles.place}>
      <Icon name="terminal" size={14} tone={glyphTone(state)} />
      <Facts facts={all} />
    </View>
  )
}

const useStyles = makeStyles(() => ({
  place: { flexDirection: 'row', alignItems: 'center', gap: 6 }
}))
