import { memo } from 'react'
import { Keyboard, Platform, Pressable, Vibration, View } from 'react-native'
import { TAP } from '../components/SessionRow'
import { Icon } from '../components/Icon'
import { glyphTone } from '../components/Marks'
import { Text } from '../components/Text'
import { folderName, type TerminalInHome } from '../hosts/home'
import { useAppNavigation } from '../navigation/types'
import { control, makeStyles, space, type } from '../theme'
import { terminalName } from './name'
import { reportedIn } from './reported'
import { waitsOnLine } from '../../../core/src/attention/waits'

interface TerminalRowProps {
  row: TerminalInHome
  /** Beside sessions of other hosts, it names its own. */
  namesHost?: boolean
}

/** One plain terminal: what runs in it and what that reports, and where. A tap opens it, and holding it opens its menu. */
export const TerminalRow = memo(function TerminalRow({ row: { host, terminal, live }, namesHost = false }: TerminalRowProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { id, startedAtMs, exited } = terminal
  const [name, folder] = [terminalName(terminal), folderName(terminal.folder)]
  const which = { hostId: host.id, terminalId: id, startedAtMs }
  const openMenu = () => navigation.navigate('TerminalMenu', which)
  const reported = reportedIn(terminal)
  const detail = reported?.detail ? (reported.state === 'waiting' ? waitsOnLine(reported.detail) : reported.detail) : null
  const says = exited ? 'exited' : live ? (reported?.says ?? null) : null
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[name, 'terminal', folder, host.name, says ?? (live ? null : 'as it was'), detail].filter(Boolean).join(', ')}
      {...(!exited && {
        accessibilityActions: [{ name: 'longpress', label: 'Open the terminal’s menu' }],
        onAccessibilityAction: openMenu,
        onLongPress: () => {
          if (Platform.OS === 'android') Vibration.vibrate(TAP)
          openMenu()
        }
      })}
      onPress={() => {
        // The search's keyboard would stay up, and type into what opens.
        Keyboard.dismiss()
        navigation.navigate('Terminal', which)
      }}
      style={({ pressed }) => [styles.row, !live && styles.away, pressed && styles.pressed]}
    >
      <View style={styles.lead}>
        <Icon name="terminal" size={18} tone={reported ? glyphTone(reported.state) : 'fgMuted'} />
      </View>
      <View style={styles.text}>
        <Text size="strong" numberOfLines={1}>
          {name}
        </Text>
        <Text size="small" tone="fgMuted" numberOfLines={1}>
          {namesHost ? `${folder} · ${host.name}` : folder}
        </Text>
        {detail !== null && (
          <Text size="small" tone={reported?.state === 'error' ? 'danger' : 'fg'} numberOfLines={2}>
            {detail}
          </Text>
        )}
      </View>
      {says !== null && (
        <View style={styles.says}>
          <Text size="small" tone="fgMuted">
            {says}
          </Text>
        </View>
      )}
    </Pressable>
  )
})

const useStyles = makeStyles(({ fills }) => ({
  // As a session's row.
  row: { flexDirection: 'row', gap: control.leadGap, paddingHorizontal: space.xl, paddingVertical: space.sm },
  away: { opacity: 0.5 },
  pressed: { backgroundColor: fills.plain },
  lead: { width: control.lead, height: type.strong.lineHeight, alignItems: 'center', justifyContent: 'center' },
  text: { flex: 1, minWidth: 0 },
  says: { height: type.strong.lineHeight, justifyContent: 'center' }
}))
