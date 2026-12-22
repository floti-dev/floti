import { Pressable, View } from 'react-native'
import { Text } from '../components/Text'
import { makeStyles, radius, space } from '../theme'

export type SessionView = 'chat' | 'terminal'

const VIEWS = [
  ['chat', 'Chat'],
  ['terminal', 'Terminal']
] as const

/** The two ways to look at a session. */
export function ViewSwitch({ view, onChange }: { view: SessionView; onChange: (view: SessionView) => void }) {
  const styles = useStyles()
  return (
    <View style={styles.bar}>
      <View style={styles.well} accessibilityRole="tablist">
        {VIEWS.map(([each, label]) => (
          <Pressable
            key={each}
            accessibilityRole="tab"
            accessibilityState={{ selected: each === view }}
            onPress={() => onChange(each)}
            hitSlop={{ top: 9, bottom: 9 }}
            style={[styles.part, each === view && styles.chosen]}
          >
            <Text size="small" tone={each === view ? 'fg' : 'fgMuted'}>
              {label}
            </Text>
          </Pressable>
        ))}
      </View>
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  bar: { alignItems: 'center', paddingBottom: space.sm, borderBottomWidth: 1, borderBottomColor: colors.border },
  well: {
    width: 216,
    flexDirection: 'row',
    gap: 2,
    padding: 2,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.well,
    backgroundColor: colors.surfaceSunken
  },
  part: {
    flex: 1,
    height: 30,
    alignItems: 'center',
    justifyContent: 'center',
    borderWidth: 1,
    borderColor: 'transparent',
    borderRadius: radius.island
  },
  chosen: { backgroundColor: colors.surfaceRaised, borderColor: colors.borderStrong }
}))
