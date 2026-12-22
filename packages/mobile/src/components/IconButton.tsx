import { Pressable, View } from 'react-native'
import { makeStyles, TOUCH } from '../theme'
import { Icon, type IconName } from './Icon'

/** A glyph to press, named `label` for a screen reader. */
export function IconButton({ icon, label, onPress }: { icon: IconName; label: string; onPress: () => void }) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      style={styles.button}
    >
      {({ pressed }) => (
        <>
          {/* Always there: Android drops the corners of a ground given only at the press. */}
          <View style={[styles.ground, pressed && styles.pressed]} />
          <Icon name={icon} tone="fgMuted" />
        </>
      )}
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  button: { width: TOUCH, height: TOUCH, alignItems: 'center', justifyContent: 'center' },
  ground: { position: 'absolute', width: 40, height: 40, borderRadius: 20, backgroundColor: colors.hover, opacity: 0 },
  pressed: { opacity: 1 }
}))
