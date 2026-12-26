import { useState } from 'react'
import { View } from 'react-native'
import type { InstallWay } from '../hosts/install'
import { explainKey } from '../hosts/problems'
import type { HostAddress, KeyFailure } from '../runtime/types'
import { makeStyles } from '../theme'
import { Button } from './Button'
import { Details } from './Details'
import { Key } from './HostFacts'
import { KeyInstall } from './KeyInstall'
import { PageBody } from './Page'
import { PasswordField } from './PasswordField'
import { Text } from './Text'

interface LetInProps {
  host: { readonly name: string; readonly address: HostAddress }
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
          <Button kind="quiet" label="Change the address" onPress={rest.onBack} />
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
          what="password"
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

const useStyles = makeStyles(() => ({
  more: { flexDirection: 'row', flexWrap: 'wrap', gap: 10 }
}))
