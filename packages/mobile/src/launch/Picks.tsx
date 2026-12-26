import type { ReactNode } from 'react'
import { Pressable, View } from 'react-native'
import { Icon } from '../components/Icon'
import { Text } from '../components/Text'
import { control, makeStyles, space } from '../theme'

interface PickProps {
  label: string
  /** What is chosen, or null while it is not known. */
  value: string | null
  mark?: ReactNode
  /** Before the value: what is inside, or where it is. */
  aside?: string | undefined
  /** What a screen reader says for it, where that is more than its name and value. */
  spoken?: string
  /** At its end: a choice opens, it leads on, or a list is searched. */
  glyph?: 'collapse' | 'chevron' | 'search'
  /** One of those another opened. */
  inner?: boolean
  /** Whether what it opens under it is open, for one that does. */
  open?: boolean
  onPress: () => void
}

/** A row of a form: a choice made in a list of its own. */
export function Pick({ label, value, mark, aside, spoken, glyph = 'collapse', inner = false, open, onPress }: PickProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={spoken ?? (value ? `${label}, ${value}` : label)}
      accessibilityState={{ disabled: value === null, ...(open !== undefined && { expanded: open }) }}
      disabled={value === null}
      onPress={onPress}
      style={({ pressed }) => [styles.pick, inner && styles.inner, pressed && styles.pressed]}
    >
      <Text tone="fgMuted">{label}</Text>
      <View style={styles.value}>
        {aside !== undefined && (
          <Text
            size="small"
            tone="fgMuted"
            numberOfLines={1}
            // The end of a path says the most; of a list, its start does.
            ellipsizeMode={/[\\/]/.test(aside) ? 'head' : 'tail'}
            style={styles.aside}
          >
            {aside}
          </Text>
        )}
        {mark}
        <Text numberOfLines={1} style={styles.text}>
          {value ?? ''}
        </Text>
      </View>
      <View style={open && styles.open}>
        <Icon name={glyph} size={16} tone="fgSubtle" />
      </View>
    </Pressable>
  )
}

/** A row of a form whose choice is made in the row itself. */
export function PickHere({ label, children }: { label: string; children: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={styles.pick}>
      <Text tone="fgMuted">{label}</Text>
      <View style={[styles.value, styles.here]}>{children}</View>
    </View>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  pick: {
    minHeight: control.formRow,
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
    paddingHorizontal: space.xl
  },
  inner: { paddingLeft: space.xl + space.lg },
  pressed: { backgroundColor: fills.plain },
  value: {
    flex: 1,
    minWidth: 0,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'flex-end',
    gap: 6,
    paddingLeft: space.md
  },
  // The fill of its last part ends near the edge, and its word where the other rows' do.
  here: { marginRight: -space.sm },
  text: { flexShrink: 1 },
  // It gives way before the value does.
  aside: { flexShrink: 20 },
  open: { transform: [{ rotate: '90deg' }] }
}))
