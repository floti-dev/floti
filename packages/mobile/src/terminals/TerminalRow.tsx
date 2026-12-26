import { memo } from 'react'
import { Keyboard, Platform, Pressable, Vibration, View } from 'react-native'
import { TAP } from '../components/SessionRow'
import { Icon } from '../components/Icon'
import { Text } from '../components/Text'
import { folderName, type TerminalInHome } from '../hosts/home'
import { useAppNavigation } from '../navigation/types'
import { control, makeStyles, space, type } from '../theme'
import { terminalName } from './name'

/** One plain terminal: what runs in it, and where. A tap opens it, and holding it opens its menu. */
export const TerminalRow = memo(function TerminalRow({ row: { host, terminal, live } }: { row: TerminalInHome }) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { id, startedAtMs, exited } = terminal
  const [name, folder] = [terminalName(terminal), folderName(terminal.folder)]
  const which = { hostId: host.id, terminalId: id, startedAtMs }
  const openMenu = () => navigation.navigate('TerminalMenu', which)
  const says = exited ? 'exited' : live ? null : 'as it was'
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[name, 'terminal', folder, host.name, says].filter(Boolean).join(', ')}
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
        <Icon name="terminal" size={18} tone="fgMuted" />
      </View>
      <View style={styles.text}>
        <Text size="strong" numberOfLines={1}>
          {name}
        </Text>
        <Text size="small" tone="fgMuted" numberOfLines={1}>
          {folder}
        </Text>
      </View>
      {exited && (
        <View style={styles.says}>
          <Text size="small" tone="fgMuted">
            exited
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
