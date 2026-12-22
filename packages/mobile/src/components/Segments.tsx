import { Pressable, View } from 'react-native'
import { makeStyles, radius } from '../theme'
import { Text } from './Text'

interface SegmentsProps {
  /** What is chosen, for a screen reader. */
  label: string
  options: readonly { readonly id: string; readonly name: string }[]
  chosen: string | null
  onChoose: (id: string) => void
}

/** A choice of two or three, side by side in a well. */
export function Segments({ label, options, chosen, onChoose }: SegmentsProps) {
  const styles = useStyles()
  return (
    <View style={styles.well} accessibilityRole="radiogroup" accessibilityLabel={label}>
      {options.map(({ id, name }) => (
        <Pressable
          key={id}
          accessibilityRole="radio"
          accessibilityState={{ checked: id === chosen }}
          onPress={() => onChoose(id)}
          hitSlop={{ top: 4, bottom: 4 }}
          style={[styles.part, id === chosen && styles.chosen]}
        >
          <Text size="secondary" tone={id === chosen ? 'fg' : 'fgMuted'} numberOfLines={1}>
            {name}
          </Text>
        </Pressable>
      ))}
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  well: {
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
    height: 40,
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: 6,
    borderWidth: 1,
    borderColor: 'transparent',
    borderRadius: radius.island
  },
  chosen: { backgroundColor: colors.surfaceRaised, borderColor: colors.borderStrong }
}))
