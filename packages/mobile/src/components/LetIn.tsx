import { type ComponentRef, useEffect, useRef, useState } from 'react'
import { AppState, Platform, type TextInput, View } from 'react-native'
import type { InstallWay } from '../hosts/install'
import { explainKey } from '../hosts/problems'
import type { Host, KeyFailure } from '../runtime/types'
import { makeStyles } from '../theme'
import { Button } from './Button'
import { Details } from './Details'
import { Field } from './Field'
import { Key } from './HostFacts'
import { IconButton } from './IconButton'
import { KeyInstall } from './KeyInstall'
import { PageBody } from './Page'
import { Text } from './Text'

interface LetInProps {
  host: Omit<Host, 'id'>
  /** The SSH key the computer proved, by its fingerprint. */
  fingerprint: string
  /** Why the last password did not add the phone's key. */
  failure: KeyFailure | null
  /** The computer refused the phone again since. */
  stillRefused: boolean
  /** The command stands in place of the password. */
  byCommand: boolean
  onByCommand: (byCommand: boolean) => void
  way: InstallWay['id']
  onWay: (way: InstallWay['id']) => void
  onPassword: (password: string) => void
  /** The user has run the command. */
  onConnect: () => void
  onBack: () => void
}

/**
 * Asks for the password that adds this phone's key to a computer, or shows the
 * command that does. The password is kept in this page alone, which goes as
 * soon as it is used.
 */
export function LetIn({ host, fingerprint, failure, stillRefused, byCommand, onByCommand, ...rest }: LetInProps) {
  const styles = useStyles()
  const { name, address } = host
  const [password, setPassword] = useState('')
  const said = failure && explainKey(failure, name)
  const wrong = failure?.kind === 'wrongPassword'
  const submit = () => {
    if (password === '') return
    setPassword('')
    rest.onPassword(password)
  }
  const switchTo = (command: boolean) => {
    setPassword('')
    onByCommand(command)
  }
  return (
    <PageBody
      foot={
        <>
          <Button
            kind="primary"
            label="Connect"
            disabled={!byCommand && password === ''}
            onPress={byCommand ? rest.onConnect : submit}
          />
          <Button label="Change the address" onPress={rest.onBack} />
        </>
      }
    >
      <Text size="title" accessibilityRole="header">
        Let this phone in
      </Text>
      {byCommand ? (
        <>
          {said && !wrong && (
            <Text size="secondary" tone="warn" accessibilityLiveRegion="polite">
              {said.title}
            </Text>
          )}
          <KeyInstall on={name} chosen={rest.way} onChoose={rest.onWay} />
        </>
      ) : (
        <PasswordField
          label={`Password for ${address.user} on ${name}`}
          // What was wrong is not what is being typed now.
          error={wrong && password === '' ? (said?.title ?? null) : null}
          value={password}
          onChange={setPassword}
          onSubmit={submit}
        />
      )}
      {stillRefused && (
        <Text size="secondary" tone="warn" accessibilityLiveRegion="polite">
          {`${name} still doesn’t know this phone.`}
        </Text>
      )}
      <View style={styles.more}>
        {!byCommand && <Button small label="Use a command instead" onPress={() => switchTo(true)} />}
        {byCommand && failure?.kind !== 'noPassword' && (
          <Button small label="Use a password instead" onPress={() => switchTo(false)} />
        )}
        <Details>
          {byCommand && said?.reason !== undefined && (
            <Text size="meta" tone="fgMuted" mono selectable>
              {said.reason}
            </Text>
          )}
          <Key label={`${name}’s SSH key`} value={fingerprint} />
        </Details>
      </View>
    </PageBody>
  )
}

interface PasswordFieldProps {
  label: string
  error: string | null
  value: string
  onChange: (password: string) => void
  onSubmit: () => void
}

/** A password, hidden until it is asked to be shown. No keyboard learns it and nothing offers to save it. */
function PasswordField({ label, error, value, onChange, onSubmit }: PasswordFieldProps) {
  const [shown, setShown] = useState(false)
  const input = useRef<ComponentRef<typeof TextInput>>(null)
  const focused = useRef(false)
  const focusOnce = () => {
    if (focused.current) return
    focused.current = true
    input.current?.focus()
  }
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
      onChangeText={onChange}
      onSubmitEditing={onSubmit}
      ref={input}
      // `autoFocus` comes before the field is in place, and brings up no keyboard on Android.
      onLayout={focusOnce}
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
          label={shown ? 'Hide the password' : 'Show the password'}
          onPress={() => setShown(!shown)}
        />
      }
    />
  )
}

const useStyles = makeStyles(() => ({
  more: { flexDirection: 'row', flexWrap: 'wrap', gap: 10 }
}))
