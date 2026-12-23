import { useEffect, useState } from 'react'
import { AppState, Platform } from 'react-native'
import { Field } from './Field'
import { IconButton } from './IconButton'

interface PasswordFieldProps {
  label: string
  /** What the field holds, as its button names it. */
  what: string
  placeholder?: string
  error?: string | null
  value: string
  onChange: (value: string) => void
  onSubmit: () => void
}

/** A password or another secret, hidden until it is asked to be shown. No keyboard learns it and nothing offers to save it. */
export function PasswordField({ label, what, placeholder, error = null, value, onChange, onSubmit }: PasswordFieldProps) {
  const [shown, setShown] = useState(false)
  useEffect(() => {
    // Hidden before the system draws the app among the recent ones.
    const hide = () => setShown(false)
    const events = Platform.OS === 'android' ? (['blur', 'change'] as const) : (['change'] as const)
    const listening = events.map((event) => AppState.addEventListener(event, hide))
    return () => {
      for (const each of listening) each.remove()
    }
  }, [])
  return (
    <Field
      label={label}
      error={error}
      value={value}
      placeholder={placeholder}
      onChangeText={onChange}
      onSubmitEditing={onSubmit}
      autoFocus
      secureTextEntry
      revealed={shown ? value : null}
      autoCapitalize="none"
      autoCorrect={false}
      spellCheck={false}
      autoComplete="off"
      importantForAutofill="no"
      returnKeyType="go"
      submitBehavior="submit"
      trailing={
        <IconButton
          icon={shown ? 'eyeOff' : 'eye'}
          label={shown ? `Hide the ${what}` : `Show the ${what}`}
          onPress={() => setShown(!shown)}
        />
      }
    />
  )
}
