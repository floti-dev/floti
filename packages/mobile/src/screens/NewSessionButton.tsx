import { Pressable, View } from 'react-native'
import { floating } from '../components/foot'
import { Icon } from '../components/Icon'
import { useAppNavigation } from '../navigation/types'
import { control, makeStyles, radius } from '../theme'

/** Starts a session or a terminal, from any tab. */
export function NewSessionButton() {
  const styles = useStyles()
  const navigation = useAppNavigation()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel="New session"
      onPress={() => navigation.navigate('NewSession')}
      style={styles.button}
    >
      {({ pressed }) => (
        <>
          {/* Always there: Android drops the corners of a ground given only at the press. */}
          <View style={[styles.fill, pressed && styles.pressed]} />
          <Icon name="plus" size={24} />
        </>
      )}
    </Pressable>
  )
}

const useStyles = makeStyles((theme) => ({
  button: {
    ...floating(theme),
    width: control.bar,
    height: control.bar,
    alignItems: 'center',
    justifyContent: 'center',
    borderRadius: radius.sheet
  },
  // Inside the button's line.
  fill: {
    position: 'absolute',
    top: 0,
    right: 0,
    bottom: 0,
    left: 0,
    borderRadius: radius.sheet - 1,
    backgroundColor: theme.fills.pressed,
    opacity: 0
  },
  pressed: { opacity: 1 }
}))
