import { Pressable } from 'react-native'
import { Icon } from '../components/Icon'
import { Text } from '../components/Text'
import { useAppNavigation } from '../navigation/types'
import { makeStyles, radius, space, TOUCH } from '../theme'

/** The home's one action, over what scrolls. */
export function NewSessionButton() {
  const styles = useStyles()
  const navigation = useAppNavigation()
  return (
    <Pressable
      accessibilityRole="button"
      onPress={() => navigation.navigate('NewSession')}
      style={({ pressed }) => [styles.button, pressed && styles.pressed]}
    >
      <Icon name="plus" size={18} tone="accentText" />
      <Text size="strong" tone="accentText">
        New session
      </Text>
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  button: {
    minHeight: TOUCH,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.sm,
    paddingLeft: 14,
    paddingRight: 18,
    borderWidth: 1,
    borderColor: colors.accent,
    borderRadius: radius.well,
    backgroundColor: colors.surfaceRaised,
    overflow: 'hidden'
  },
  pressed: { backgroundColor: colors.active }
}))
