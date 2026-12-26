import { Pressable, View } from 'react-native'
import { control, makeStyles, space } from '../theme'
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

/** One thing a menu's sheet does. It runs from edge to edge of the sheet. */
export function MenuItem({ icon, label, value, tone = 'fg', off = false, onPress }: MenuItemProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ disabled: off }}
      disabled={off}
      onPress={onPress}
      style={({ pressed }) => [styles.item, pressed && styles.pressed]}
    >
      <View style={styles.lead}>
        <Icon name={icon} size={18} tone={off ? 'off' : tone === 'fg' ? 'fgMuted' : tone} />
      </View>
      <Text tone={off ? 'off' : tone}>{label}</Text>
      {value !== undefined && (
        <Text size="secondary" tone={off ? 'off' : 'fgMuted'} numberOfLines={1} style={styles.value}>
          {value}
        </Text>
      )}
    </Pressable>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  item: {
    minHeight: control.row,
    flexDirection: 'row',
    alignItems: 'center',
    gap: control.leadGap,
    marginHorizontal: -space.xl,
    paddingHorizontal: space.xl
  },
  pressed: { backgroundColor: fills.plain },
  lead: { width: control.lead, alignItems: 'center' },
  value: { flex: 1, textAlign: 'right' }
}))
