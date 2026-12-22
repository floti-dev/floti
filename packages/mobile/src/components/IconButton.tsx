import { Pressable } from 'react-native'
import { makeStyles, radius, TOUCH } from '../theme'
import { Icon, type IconName } from './Icon'

/** A glyph to press, named `label` for a screen reader. */
export function IconButton({ icon, label, onPress }: { icon: IconName; label: string; onPress: () => void }) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      style={({ pressed }) => [styles.button, pressed && styles.pressed]}
    >
      <Icon name={icon} tone="fgMuted" />
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  button: { width: TOUCH, height: TOUCH, alignItems: 'center', justifyContent: 'center', borderRadius: radius.well },
  pressed: { backgroundColor: colors.hover }
}))
