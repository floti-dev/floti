import { type ComponentRef, type ReactNode, type Ref, useState } from 'react'
import { TextInput, type TextInputProps, View } from 'react-native'
import { makeStyles, MONO, radius, TOUCH, type } from '../theme'
import { Text } from './Text'

interface FieldProps extends TextInputProps {
  label: string
  /** What is wrong with what is typed. */
  error?: string | null
  mono?: boolean
  /** What stands at the end of the line, such as a button. */
  trailing?: ReactNode
  /** The value of a hidden field, drawn over its dots: to the keyboard it stays a password. */
  revealed?: string | null
  ref?: Ref<ComponentRef<typeof TextInput>>
}

/** A line of text to type, under its name. */
export function Field({ label, error, mono = false, trailing, revealed = null, ...input }: FieldProps) {
  const styles = useStyles()
  const [focused, setFocused] = useState(false)
  return (
    <View style={styles.field}>
      <Text size="small" tone="fgMuted">
        {label}
      </Text>
      <View>
        <TextInput
          accessibilityLabel={label}
          accessibilityHint={error ?? undefined}
          placeholderTextColor={styles.placeholder.color}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          // It would stand among the dots.
          caretHidden={revealed !== null}
          {...input}
          style={[
            styles.input,
            mono && styles.mono,
            trailing != null && styles.short,
            revealed !== null && styles.covered,
            focused && styles.focused,
            error != null && styles.wrong
          ]}
        />
        {revealed !== null && (
          <View pointerEvents="none" style={styles.revealed}>
            {/* Cut at its start: what is typed shows at its end. */}
            <Text numberOfLines={1} ellipsizeMode="head" style={styles.value}>
              {revealed}
            </Text>
          </View>
        )}
        {trailing != null && <View style={styles.trailing}>{trailing}</View>}
      </View>
      {error != null && (
        <Text size="small" tone="danger" accessibilityLiveRegion="polite">
          {error}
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
  short: { paddingRight: TOUCH },
  covered: { color: 'transparent' },
  revealed: { position: 'absolute', left: 15, right: TOUCH, top: 0, bottom: 0, justifyContent: 'center' },
  value: { fontSize: 16 },
  trailing: { position: 'absolute', right: 0, top: 0, bottom: 0, justifyContent: 'center' },
  focused: { borderColor: colors.accent },
  wrong: { borderColor: colors.danger },
  placeholder: { color: colors.fgSubtle }
}))
