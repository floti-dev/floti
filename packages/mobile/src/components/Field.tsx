import { type ComponentRef, type ReactNode, type Ref, use, useState } from 'react'
import { TextInput, type TextInputProps, View } from 'react-native'
import { control, makeStyles, MONO, radius, space, TOUCH, type } from '../theme'
import { OnSheet, useWellFill } from './ground'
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
  const ground = useWellFill()
  const onSheet = use(OnSheet)
  const off = input.editable === false
  const [focused, setFocused] = useState(false)
  return (
    <View style={styles.field}>
      <Text size="label" tone="fgMuted">
        {label}
      </Text>
      <View style={styles.well}>
        <TextInput
          accessibilityLabel={label}
          accessibilityHint={error ?? undefined}
          placeholderTextColor={(off ? styles.off : onSheet ? styles.placeholderOnSheet : styles.placeholder).color}
          cursorColor={styles.caret.color}
          selectionHandleColor={styles.caret.color}
          selectionColor={styles.selected.color}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          // It would stand among the dots.
          caretHidden={revealed !== null}
          {...input}
          style={[
            styles.input,
            { backgroundColor: ground },
            off && styles.off,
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

const useStyles = makeStyles(({ colors, tones }) => ({
  field: { gap: 7 },
  // It stands as far from the edge as a button, and its name where text does.
  well: { marginHorizontal: space.lg - space.xl },
  input: {
    minHeight: control.field,
    paddingHorizontal: space.lg - control.line,
    // Always there, so that nothing moves when it is seen.
    borderWidth: control.line,
    borderColor: 'transparent',
    borderRadius: radius.field,
    color: colors.fg,
    fontFamily: type.body.fontFamily,
    fontSize: type.body.fontSize
  },
  mono: { fontFamily: MONO, fontSize: type.button.fontSize },
  short: { paddingRight: TOUCH },
  covered: { color: 'transparent' },
  revealed: { position: 'absolute', left: space.lg, right: TOUCH, top: 0, bottom: 0, justifyContent: 'center' },
  value: { fontSize: type.body.fontSize },
  trailing: { position: 'absolute', right: 2, top: 0, bottom: 0, justifyContent: 'center' },
  focused: { borderColor: colors.accent },
  wrong: { borderColor: colors.danger },
  placeholder: { color: colors.fgMuted },
  placeholderOnSheet: { color: colors.fgSubtle },
  off: { color: tones.off },
  caret: { color: colors.accent },
  selected: { color: colors.accentSoftHover }
}))
