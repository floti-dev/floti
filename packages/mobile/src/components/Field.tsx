import { type ComponentRef, type Ref, useState } from 'react'
import { TextInput, type TextInputProps, View } from 'react-native'
import { makeStyles, MONO, radius, TOUCH, type } from '../theme'
import { Text } from './Text'

interface FieldProps extends TextInputProps {
  label: string
  help?: string
  /** What is wrong with what is typed, in place of the help. */
  error?: string | null
  mono?: boolean
  ref?: Ref<ComponentRef<typeof TextInput>>
}

/** A line of text to type, under its name. */
export function Field({ label, help, error, mono = false, ...input }: FieldProps) {
  const styles = useStyles()
  const [focused, setFocused] = useState(false)
  const note = error ?? help
  return (
    <View style={styles.field}>
      <Text size="small" tone="fgMuted">
        {label}
      </Text>
      <TextInput
        accessibilityLabel={label}
        accessibilityHint={note}
        placeholderTextColor={styles.placeholder.color}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        {...input}
        style={[styles.input, mono && styles.mono, focused && styles.focused, error != null && styles.wrong]}
      />
      {note !== undefined && (
        <Text size="small" tone={error ? 'danger' : 'fgSubtle'} accessibilityLiveRegion={error ? 'polite' : 'none'}>
          {note}
        </Text>
      )}
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  field: { gap: 7 },
  input: {
    minHeight: TOUCH,
    paddingHorizontal: 14,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.well,
    backgroundColor: colors.surfaceSunken,
    color: colors.fg,
    fontFamily: type.body.fontFamily,
    fontSize: 16
  },
  mono: { fontFamily: MONO, fontSize: 15 },
  focused: { borderColor: colors.accent },
  wrong: { borderColor: colors.danger },
  placeholder: { color: colors.fgSubtle }
}))
