import { Pressable, ScrollView, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Text } from '../../components/Text'
import { Toggle } from '../../components/Toggle'
import { makeStyles, radius, space, TOUCH } from '../../theme'
import { type KeyId, KEYS } from './keys'

interface KeysRowProps {
  /** Whether the session can be typed into now. */
  live: boolean
  fits: boolean
  /** Whether its host can lay it out for the phone. */
  canFit: boolean
  onFit: (on: boolean) => void
  onKey: (key: KeyId) => void
}

/** The keys a terminal needs that a phone's keyboard has not, and whether the screen is laid out for the phone. */
export function KeysRow({ live, fits, canFit, onFit, onKey }: KeysRowProps) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  return (
    <View style={[styles.foot, { paddingBottom: bottom }]}>
      <Toggle label="Fit to phone" on={fits} disabled={!live || !canFit} onChange={onFit} />
      <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={styles.keys}>
        {KEYS.map(({ id, label, name }) => (
          <Pressable
            key={id}
            accessibilityRole="button"
            accessibilityLabel={name}
            accessibilityState={{ disabled: !live }}
            disabled={!live}
            onPress={() => onKey(id)}
            style={({ pressed }) => [styles.key, pressed && styles.pressed, !live && styles.off]}
          >
            <Text mono size="secondary">
              {label}
            </Text>
          </Pressable>
        ))}
      </ScrollView>
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  foot: { backgroundColor: colors.bg, borderTopWidth: 1, borderTopColor: colors.border },
  keys: { gap: 6, paddingHorizontal: space.md, paddingBottom: space.sm },
  key: {
    minWidth: TOUCH,
    height: TOUCH,
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: 10,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    backgroundColor: colors.surfaceRaised
  },
  pressed: { backgroundColor: colors.hover },
  off: { opacity: 0.4 }
}))
