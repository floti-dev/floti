import type { ReactNode } from 'react'
import { Pressable, View } from 'react-native'
import { control, makeStyles, radius, space } from '../theme'
import { Text } from './Text'

interface ToggleProps {
  label: string
  /** What stands before the label. */
  mark?: ReactNode
  on: boolean
  disabled?: boolean
  onChange: (on: boolean) => void
}

/** Something that is on or off, its name at the left and its switch at the right. */
export function Toggle({ label, mark, on, disabled = false, onChange }: ToggleProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="switch"
      accessibilityLabel={label}
      accessibilityState={{ checked: on, disabled }}
      disabled={disabled}
      onPress={() => onChange(!on)}
      style={({ pressed }) => [styles.row, pressed && styles.pressed]}
    >
      {mark !== undefined && <View style={styles.lead}>{mark}</View>}
      <Text tone={disabled ? 'off' : 'fg'} style={styles.label}>
        {label}
      </Text>
      {/* A view of its own each time: Android drops the corners of a ground that changes. */}
      <View key={`${on} ${disabled}`} style={[styles.track, on && styles.on, disabled && (on ? styles.trackOffOn : styles.trackOff)]}>
        <View style={[styles.knob, on ? styles.knobOn : disabled && styles.knobOff]} />
      </View>
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors, fills, tones }) => ({
  row: {
    minHeight: control.row,
    flexDirection: 'row',
    alignItems: 'center',
    gap: control.leadGap,
    paddingHorizontal: space.xl
  },
  pressed: { backgroundColor: fills.plain },
  lead: { width: control.lead, alignItems: 'center' },
  label: { flex: 1 },
  track: {
    ...control.track,
    justifyContent: 'center',
    alignItems: 'flex-start',
    paddingHorizontal: space.xs,
    borderRadius: radius.pill,
    backgroundColor: fills.strong
  },
  on: { alignItems: 'flex-end', backgroundColor: colors.accent },
  trackOff: { backgroundColor: fills.plain },
  trackOffOn: { backgroundColor: tones.off },
  knob: { width: control.knob, height: control.knob, borderRadius: radius.pill, backgroundColor: colors.fgMuted },
  knobOff: { backgroundColor: tones.off },
  knobOn: { backgroundColor: colors.accentFg }
}))
