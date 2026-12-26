import type { ReactNode } from 'react'
import { Pressable, View } from 'react-native'
import { control, makeStyles, radius, space, type Tone, TOUCH } from '../theme'
import { Icon, type IconName } from './Icon'
import { Text } from './Text'

interface ButtonProps {
  label: string
  onPress: () => void
  icon?: IconName
  /** `primary` is the page's one action, `quiet` is only its label, and `danger` cannot be taken back. */
  kind?: 'plain' | 'primary' | 'quiet' | 'danger'
  /** Lower, and as wide as its label. */
  small?: boolean
  /** Sharing the width of its row with the others in it, most of it the primary one's. */
  wide?: boolean
  disabled?: boolean
}

const TONES: Record<NonNullable<ButtonProps['kind']>, Tone> = {
  plain: 'fg',
  primary: 'bg',
  quiet: 'fgMuted',
  danger: 'danger'
}

export function Button({ label, onPress, icon, kind = 'plain', small = false, wide = false, disabled = false }: ButtonProps) {
  const styles = useStyles()
  const quiet = kind === 'quiet'
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      hitSlop={(TOUCH - (small ? control.smallButton : control.button)) / 2}
      style={({ pressed }) => [
        styles.button,
        small && styles.small,
        wide && styles.wide,
        wide && kind === 'primary' && styles.widest,
        kind === 'primary' ? styles.main : quiet ? styles.quiet : styles.plain,
        pressed && (kind === 'primary' ? styles.mainPressed : quiet ? styles.plain : styles.pressed),
        disabled && (quiet ? styles.quiet : styles.disabled)
      ]}
    >
      {({ pressed }) => {
        const tone = disabled ? 'off' : kind === 'danger' && pressed ? 'fg' : TONES[kind]
        return (
          <>
            {icon && <Icon name={icon} size={18} tone={tone} />}
            <Text size={small ? 'secondary' : 'button'} tone={tone} numberOfLines={1} style={styles.label}>
              {label}
            </Text>
          </>
        )
      }}
    </Pressable>
  )
}

/** The buttons a page or a sheet ends with, one over the other. They stand nearer its edges than its text. */
export function Buttons({ children }: { children: ReactNode }) {
  return <View style={useStyles().buttons}>{children}</View>
}

const useStyles = makeStyles(({ fills }) => ({
  buttons: { gap: 6, marginHorizontal: space.lg - space.xl },
  button: {
    minHeight: control.button,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 7,
    paddingHorizontal: space.lg,
    borderRadius: radius.well
  },
  small: { minHeight: control.smallButton, paddingHorizontal: 14, alignSelf: 'flex-start', borderRadius: radius.island },
  wide: { flexGrow: 1, flexBasis: 0, paddingHorizontal: space.xs },
  widest: { flexGrow: 1.7 },
  label: { flexShrink: 1 },
  main: { backgroundColor: fills.main },
  mainPressed: { backgroundColor: fills.mainPressed },
  plain: { backgroundColor: fills.plain },
  pressed: { backgroundColor: fills.pressed },
  quiet: { backgroundColor: 'transparent' },
  disabled: { backgroundColor: fills.faint }
}))
