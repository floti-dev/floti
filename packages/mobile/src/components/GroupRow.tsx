import { Keyboard, Pressable, View } from 'react-native'
import type { GroupInHome } from '../hosts/groups'
import { useAppNavigation } from '../navigation/types'
import { control, makeStyles, space, type } from '../theme'
import { Icon } from './Icon'
import { STATE_WORDS, StateDot } from './Marks'
import { Text } from './Text'

const WAITING = { state: 'waiting' } as const

/** One group: its name, its sessions, and whether one of them needs the user. A tap opens it. */
export function GroupRow({ row: { host, group, sessions, needsYou, live }, namesHost }: { row: GroupInHome; namesHost: boolean }) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const detail = [...(sessions.length > 0 ? sessions : ['No sessions']), ...(namesHost ? [host.name] : [])].join(' · ')
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[group.name, 'group', detail, needsYou && STATE_WORDS.waiting, !live && 'as it was'].filter(Boolean).join(', ')}
      onPress={() => {
        // The search's keyboard would stay up, and type into what opens.
        Keyboard.dismiss()
        navigation.navigate('Session', { hostId: host.id, group: group.id, sessionId: null })
      }}
      style={({ pressed }) => [styles.row, !live && styles.away, pressed && styles.pressed]}
    >
      <View style={styles.lead}>
        <Icon name="group" size={control.lead} tone="fgMuted" />
      </View>
      <View style={styles.text}>
        <Text size="strong" numberOfLines={1}>
          {group.name}
        </Text>
        <Text size="small" tone="fgMuted" numberOfLines={1}>
          {detail}
        </Text>
      </View>
      {needsYou && (
        <View style={styles.needs}>
          <StateDot session={WAITING} />
          <Text size="label">{STATE_WORDS.waiting}</Text>
        </View>
      )}
      <View style={styles.chevron}>
        <Icon name="chevron" size={16} tone="fgSubtle" />
      </View>
    </Pressable>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  // As a session's row.
  row: { flexDirection: 'row', gap: control.leadGap, paddingHorizontal: space.xl, paddingVertical: space.sm },
  away: { opacity: 0.5 },
  pressed: { backgroundColor: fills.plain },
  lead: { width: control.lead, height: type.strong.lineHeight, alignItems: 'center', justifyContent: 'center' },
  text: { flex: 1, minWidth: 0 },
  needs: { height: type.strong.lineHeight, flexDirection: 'row', alignItems: 'center', gap: 6 },
  // Its point ends where the page's text does.
  chevron: { justifyContent: 'center', marginRight: -3 }
}))
