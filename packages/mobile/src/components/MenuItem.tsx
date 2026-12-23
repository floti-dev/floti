import { Pressable } from 'react-native'
import { makeStyles, radius, space, TOUCH } from '../theme'
import { Icon, type IconName } from './Icon'
import { Text } from './Text'

interface MenuItemProps {
  icon: IconName
  label: string
  /** What it is now, at its right. */
  value?: string | undefined
  tone?: 'fg' | 'danger'
  off?: boolean
  onPress: () => void
}

/** One thing a menu's sheet does. */
export function MenuItem({ icon, label, value, tone = 'fg', off = false, onPress }: MenuItemProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ disabled: off }}
      disabled={off}
      onPress={onPress}
      style={({ pressed }) => [styles.item, off && styles.off, pressed && styles.pressed]}
    >
      <Icon name={icon} tone={tone} />
      <Text tone={tone}>{label}</Text>
      {value !== undefined && (
        <Text size="secondary" tone="fgMuted" numberOfLines={1} style={styles.value}>
          {value}
        </Text>
      )}
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  item: {
    minHeight: TOUCH,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingHorizontal: space.md,
    borderRadius: radius.island,
    overflow: 'hidden'
  },
  value: { flex: 1, textAlign: 'right' },
  off: { opacity: 0.4 },
  pressed: { backgroundColor: colors.hover }
}))
