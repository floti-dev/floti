import { Pressable, ScrollView, useWindowDimensions, View } from 'react-native'
import { BackendMark, Icon } from '../components/Icon'
import { Island } from '../components/Island'
import { Text } from '../components/Text'
import type { Joinable } from '../hosts/groups'
import { calledOf, folderName } from '../hosts/home'
import { control, makeStyles, space } from '../theme'

interface SessionPickerProps {
  sessions: readonly Joinable[]
  /** Those picked, each by its `thread`, in the order they were. */
  picked: readonly string[]
  off: boolean
  onPick: (picked: readonly string[]) => void
}

/** Sessions to put in a group, the picked ones checked. */
export function SessionPicker({ sessions, picked, off, onPick }: SessionPickerProps) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  return (
    <ScrollView nestedScrollEnabled keyboardShouldPersistTaps="handled" style={[styles.sessions, { maxHeight: height * 0.4 }]} contentContainerStyle={styles.list}>
      {sessions.length === 0 ? (
        <Text size="secondary" tone="fgMuted">
          No sessions to add.
        </Text>
      ) : (
        <Island>
          {sessions.map(({ session, thread }) => {
            const isIn = picked.includes(thread)
            return (
              <Pressable
                key={thread}
                accessibilityRole="checkbox"
                accessibilityLabel={`${calledOf(session)}, ${folderName(session.folder)}`}
                accessibilityState={{ checked: isIn, disabled: off }}
                disabled={off}
                onPress={() => onPick(isIn ? picked.filter((each) => each !== thread) : [...picked, thread])}
                style={({ pressed }) => [styles.row, pressed && styles.pressed]}
              >
                <View style={styles.lead}>
                  <BackendMark backend={session.backend} size={control.lead} />
                </View>
                <View style={styles.text}>
                  <Text numberOfLines={1}>{calledOf(session)}</Text>
                  <Text size="small" tone="fgMuted" numberOfLines={1}>
                    {folderName(session.folder)}
                  </Text>
                </View>
                {isIn && <Icon name="check" size={18} tone="accent" />}
              </Pressable>
            )
          })}
        </Island>
      )}
    </ScrollView>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  // The rows run from edge to edge of the sheet they are in.
  sessions: { marginHorizontal: -space.xl },
  list: { paddingHorizontal: space.xl },
  row: { minHeight: control.tallRow, flexDirection: 'row', alignItems: 'center', gap: control.leadGap, paddingHorizontal: space.xl },
  pressed: { backgroundColor: fills.plain },
  lead: { width: control.lead, alignItems: 'center' },
  text: { flex: 1, minWidth: 0 }
}))
