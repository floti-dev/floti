import { Pressable, View } from 'react-native'
import { makeStyles, space, TOUCH } from '../theme'
import { Text } from './Text'

interface ToggleProps {
  label: string
  on: boolean
  disabled?: boolean
  onChange: (on: boolean) => void
}

/** Something that is on or off, its name at the left and its switch at the right. */
export function Toggle({ label, on, disabled = false, onChange }: ToggleProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="switch"
      accessibilityLabel={label}
      accessibilityState={{ checked: on, disabled }}
      disabled={disabled}
      onPress={() => onChange(!on)}
      style={[styles.row, disabled && styles.off]}
    >
      <Text size="secondary" tone={on ? 'fg' : 'fgMuted'} style={styles.label}>
        {label}
      </Text>
      <View style={[styles.track, on && styles.on]}>
        <View style={[styles.knob, on && styles.knobOn]} />
      </View>
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  row: {
    minHeight: TOUCH,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: space.md,
    paddingHorizontal: space.lg
  },
  label: { flexShrink: 1 },
  off: { opacity: 0.4 },
  track: {
    width: 40,
    height: 24,
    justifyContent: 'center',
    paddingHorizontal: 4,
    borderWidth: 1,
    borderColor: colors.borderStrong,
    borderRadius: 12,
    backgroundColor: colors.surfaceSunken
  },
  on: { alignItems: 'flex-end', borderColor: colors.accent, backgroundColor: colors.accentSoft },
  knob: { width: 14, height: 14, borderRadius: 7, backgroundColor: colors.fgSubtle },
  knobOn: { backgroundColor: colors.accentText }
}))
