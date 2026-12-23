import { Pressable } from 'react-native'
import { type Colors, makeStyles, radius, space } from '../theme'
import { Icon, type IconName } from './Icon'
import { Text } from './Text'

interface ButtonProps {
  label: string
  onPress: () => void
  icon?: IconName
  /** `primary` is the page's one action; `danger` cannot be taken back. */
  kind?: 'plain' | 'primary' | 'danger'
  /** Lower, and as wide as its label. */
  small?: boolean
  /** As low as a small one, and sharing the width of its row with the others in it. */
  wide?: boolean
  disabled?: boolean
}

const TONES: Record<NonNullable<ButtonProps['kind']>, keyof Colors> = {
  plain: 'fg',
  primary: 'accentText',
  danger: 'danger'
}

/** Tries a host now, or says that it is being tried. */
export function TryAgain({ trying, onPress }: { trying: boolean; onPress: () => void }) {
  return <Button small label={trying ? 'Trying…' : 'Try again'} disabled={trying} onPress={onPress} />
}

export function Button({ label, onPress, icon, kind = 'plain', small = false, wide = false, disabled = false }: ButtonProps) {
  const styles = useStyles()
  const low = small || wide
  const tone = TONES[kind]
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      // Drawn at 40, touched at 48.
      hitSlop={low ? 4 : 0}
      style={({ pressed }) => [
        styles.button,
        styles[kind],
        small && styles.small,
        wide && styles.wide,
        pressed && styles.pressed,
        disabled && styles.disabled
      ]}
    >
      {icon && <Icon name={icon} size={low ? 17 : 20} tone={tone} />}
      <Text size={low ? 'secondary' : kind === 'plain' ? 'body' : 'strong'} tone={tone} numberOfLines={1}>
        {label}
      </Text>
    </Pressable>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  button: {
    minHeight: 50,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: space.sm,
    paddingHorizontal: space.lg,
    borderWidth: 1,
    borderRadius: radius.well
  },
  plain: { borderColor: colors.borderStrong },
  primary: { borderColor: colors.accent },
  danger: { borderColor: colors.danger },
  small: { minHeight: 40, paddingHorizontal: 14, alignSelf: 'flex-start' },
  wide: { minHeight: 42, flexGrow: 1, flexBasis: 0, paddingHorizontal: space.xs },
  pressed: { backgroundColor: colors.hover },
  disabled: { opacity: 0.4 }
}))
