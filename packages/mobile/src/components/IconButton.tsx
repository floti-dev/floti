import { Pressable, View } from 'react-native'
import { control, makeStyles, radius, TOUCH } from '../theme'
import { Icon, type IconName } from './Icon'

interface IconButtonProps {
  icon: IconName
  label: string
  disabled?: boolean
  onPress: () => void
}

/** A glyph to press, named `label` for a screen reader. */
export function IconButton({ icon, label, disabled = false, onPress }: IconButtonProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      style={styles.button}
    >
      {({ pressed }) => (
        <>
          {/* Always there: Android drops the corners of a ground given only at the press. */}
          <View style={[styles.ground, pressed && styles.pressed]} />
          <Icon name={icon} tone={disabled ? 'off' : pressed ? 'fg' : 'fgMuted'} />
        </>
      )}
    </Pressable>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  button: { width: TOUCH, height: TOUCH, alignItems: 'center', justifyContent: 'center' },
  ground: {
    position: 'absolute',
    width: control.glyph,
    height: control.glyph,
    borderRadius: radius.island,
    backgroundColor: fills.plain,
    opacity: 0
  },
  pressed: { opacity: 1 }
}))
