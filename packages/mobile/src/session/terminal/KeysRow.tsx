import { Pressable, ScrollView, View } from 'react-native'
import { Toggle } from '../../components/Toggle'
import { control, makeStyles, radius, space } from '../../theme'
import { KeyFace } from './KeyFace'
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
  return (
    <View style={styles.rows}>
      <Toggle label="Fit to phone" on={fits} disabled={!live || !canFit} onChange={onFit} />
      <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={styles.keys}>
        {KEYS.map((key) => (
          <Pressable
            key={key.id}
            accessibilityRole="button"
            accessibilityLabel={key.name}
            accessibilityState={{ disabled: !live }}
            disabled={!live}
            onPress={() => onKey(key.id)}
            style={styles.key}
          >
            {({ pressed }) => (
              <View style={[styles.cap, pressed && styles.pressed]}>
                <KeyFace label={key.label} icon={'icon' in key ? key.icon : undefined} tone={live ? 'fg' : 'off'} />
              </View>
            )}
          </Pressable>
        ))}
      </ScrollView>
    </View>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  rows: { paddingTop: space.sm },
  keys: { paddingHorizontal: space.sm },
  key: { height: control.key.touch, justifyContent: 'center' },
  cap: {
    minWidth: control.key.touch,
    height: control.key.height,
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: space.xs,
    borderRadius: radius.key
  },
  pressed: { backgroundColor: fills.plain }
}))
