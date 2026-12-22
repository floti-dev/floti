import type { ReactNode } from 'react'
import { Pressable, View } from 'react-native'
import { Icon } from '../components/Icon'
import { Text } from '../components/Text'
import { makeStyles, radius, space, TOUCH } from '../theme'

/** Choices made each in a list of its own, in a well with a hairline between them. */
export function Picks({ children }: { children: ReactNode }) {
  return <View style={useStyles().picks}>{children}</View>
}

interface PickProps {
  label: string
  /** What is chosen, or null while it is not known. */
  value: string | null
  /** Nothing in particular is chosen. */
  none?: boolean
  mark?: ReactNode
  /** Under the label: what is inside. */
  detail?: string
  /** One of those another opened. */
  inner?: boolean
  /** Whether what it opens under it is open, for one that does. */
  open?: boolean
  onPress: () => void
}

export function Pick({ label, value, none = false, mark, detail, inner = false, open, onPress }: PickProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={!value ? label : `${label}, ${value}`}
      accessibilityState={{ disabled: value === null, ...(open !== undefined && { expanded: open }) }}
      disabled={value === null}
      onPress={onPress}
      style={({ pressed }) => [styles.pick, inner && styles.inner, pressed && styles.pressed]}
    >
      <View>
        <Text size="secondary" tone="fgMuted">
          {label}
        </Text>
        {detail !== undefined && (
          <Text size="meta" tone="fgSubtle">
            {detail}
          </Text>
        )}
      </View>
      <View style={styles.value}>
        {mark}
        <Text size="secondary" tone={none ? 'fgMuted' : 'fg'} numberOfLines={1} style={styles.text}>
          {value ?? ''}
        </Text>
      </View>
      <View style={open && styles.open}>
        <Icon name="chevron" size={16} tone="fgSubtle" />
      </View>
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  picks: {
    gap: 1,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    // It shows between the rows as their hairlines.
    backgroundColor: colors.border,
    overflow: 'hidden'
  },
  pick: {
    minHeight: TOUCH + 2,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingVertical: 6,
    paddingLeft: 14,
    paddingRight: 10,
    backgroundColor: colors.surfaceSunken
  },
  inner: { paddingLeft: 28 },
  pressed: { backgroundColor: colors.hover },
  value: { flex: 1, minWidth: 0, flexDirection: 'row', alignItems: 'center', justifyContent: 'flex-end', gap: space.sm },
  text: { flexShrink: 1 },
  open: { transform: [{ rotate: '90deg' }] }
}))
