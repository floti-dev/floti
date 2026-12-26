import { type ComponentRef, use, useEffect, useRef, useState } from 'react'
import { Keyboard, TextInput, View } from 'react-native'
import { control, makeStyles, MONO, radius, space, TOUCH, type } from '../theme'
import { OnSheet, useWellFill } from './ground'
import { Icon } from './Icon'
import { IconButton } from './IconButton'

interface SearchProps {
  /** Names the field for a screen reader, where `placeholder` says less. */
  label?: string
  placeholder: string
  mono?: boolean
  value: string
  onChange: (value: string) => void
}

/** A line that a list is searched by. On a sheet it is as high as a field there. */
export function Search({ label, placeholder, mono = false, value, onChange }: SearchProps) {
  const styles = useStyles()
  const ground = useWellFill()
  const onSheet = use(OnSheet)
  const [focused, setFocused] = useState(false)
  const input = useRef<ComponentRef<typeof TextInput>>(null)
  // Android's own back puts the keyboard away and leaves the field as if it were typed in.
  useEffect(() => {
    const listening = Keyboard.addListener('keyboardDidHide', () => input.current?.blur())
    return () => listening.remove()
  }, [])
  return (
    <View style={[styles.search, onSheet && styles.onSheet]}>
      <View
        style={[
          styles.ground,
          onSheet && styles.groundOnSheet,
          { backgroundColor: ground },
          focused && styles.focused
        ]}
      />
      <Icon name="search" size={18} tone={onSheet ? 'fgSubtle' : 'fgMuted'} />
      <TextInput
        ref={input}
        accessibilityLabel={label ?? placeholder}
        placeholder={placeholder}
        placeholderTextColor={(onSheet ? styles.placeholderOnSheet : styles.placeholder).color}
        cursorColor={styles.caret.color}
        selectionHandleColor={styles.caret.color}
        selectionColor={styles.selected.color}
        value={value}
        onChangeText={onChange}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        autoCapitalize="none"
        autoCorrect={false}
        returnKeyType="search"
        style={[styles.input, mono && styles.mono]}
      />
      {value !== '' && <IconButton icon="close" label="Clear" onPress={() => onChange('')} />}
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  search: {
    height: TOUCH,
    flexDirection: 'row',
    alignItems: 'center',
    gap: 10,
    marginHorizontal: space.lg - space.xl,
    paddingLeft: space.md
  },
  onSheet: { height: control.field, paddingLeft: space.lg },
  // On a page it is drawn lower than it is to the touch.
  ground: {
    position: 'absolute',
    top: (TOUCH - control.touch) / 2,
    right: 0,
    bottom: (TOUCH - control.touch) / 2,
    left: 0,
    // Always there, so that nothing moves when it is seen.
    borderWidth: control.line,
    borderColor: 'transparent',
    borderRadius: radius.well
  },
  groundOnSheet: { top: 0, bottom: 0, borderRadius: radius.field },
  focused: { borderColor: colors.accent },
  input: {
    flex: 1,
    height: '100%',
    padding: 0,
    color: colors.fg,
    fontFamily: type.body.fontFamily,
    fontSize: type.body.fontSize
  },
  mono: { fontFamily: MONO, fontSize: type.button.fontSize },
  placeholder: { color: colors.fgMuted },
  placeholderOnSheet: { color: colors.fgSubtle },
  caret: { color: colors.accent },
  selected: { color: colors.accentSoftHover }
}))
