import { CommonActions } from '@react-navigation/native'
import { useEffect, useState } from 'react'
import { View } from 'react-native'
import { Button } from '../components/Button'
import { LetIn } from '../components/LetIn'
import { PageBody } from '../components/Page'
import { PageHeader } from '../components/PageHeader'
import { ProblemCard } from '../components/ProblemCard'
import { Spinner } from '../components/Spinner'
import { Text } from '../components/Text'
import { useHosts, useStore } from '../hosts'
import { targetOf } from '../hosts/address'
import type { InstallWay } from '../hosts/install'
import type { PageProps } from '../navigation/types'
import { needsNewCode } from '../runtime/retries'
import type { KeyFailure } from '../runtime/types'
import { makeStyles, space } from '../theme'

/** A host's first connection. Leaving the page gives it up. */
export function ConnectingScreen({ navigation, route }: PageProps<'Connecting'>) {
  const styles = useStyles()
  const { params } = route
  const hosts = useHosts()
  const [trial] = useState(() => ('code' in params ? hosts.addByCode(params.code) : hosts.add(params.name, params.address)))
  const { runtime } = trial
  const state = useStore(runtime.state)
  const host = useStore(runtime.host)
  const { name, address } = host
  const online = state.state === 'online'
  // Kept here, for the step goes while the host is tried again.
  const [way, setWay] = useState<InstallWay['id']>('unix')
  const [byCommand, setByCommand] = useState(false)
  const [adding, setAdding] = useState(false)
  const [failure, setFailure] = useState<KeyFailure | null>(null)
  const [triedKey, setTriedKey] = useState(false)
  useEffect(() => () => trial.cancel(), [trial])
  useEffect(() => {
    // There is nothing to go back to: the host is added.
    if (online) navigation.dispatch(CommonActions.reset({ index: 0, routes: [{ name: 'Tabs' }] }))
  }, [online, navigation])
  const failed = state.state === 'offline' && !adding ? state.problem : null
  const connect = () => {
    setFailure(null)
    setTriedKey(true)
    runtime.retry()
  }
  const letIn = async (password: string) => {
    setAdding(true)
    setTriedKey(false)
    const failure = await trial.letIn(password)
    setAdding(false)
    setFailure(failure)
    setByCommand(failure !== null && failure.kind !== 'wrongPassword')
    // The key is there, and the computer is being asked again.
    setTriedKey(failure === null && runtime.state.get().state === 'connecting')
  }
  return (
    <>
      <PageHeader title={address ? name : 'Add a host'} detail={address && targetOf(address)} />
      {address && failed?.kind === 'sshKeyRefused' ? (
        <LetIn
          host={{ name, address }}
          fingerprint={failed.fingerprint}
          failure={failure}
          stillRefused={triedKey}
          byCommand={byCommand}
          onByCommand={setByCommand}
          way={way}
          onWay={setWay}
          onPassword={(password) => void letIn(password)}
          onConnect={connect}
          onBack={() => navigation.goBack()}
        />
      ) : (
        <PageBody
          centered
          foot={
            <>
              {failed && !needsNewCode(failed) && <Button kind="primary" label="Try again" onPress={() => runtime.retry()} />}
              <Button
                kind="quiet"
                label={!failed ? 'Cancel' : address ? 'Change the address' : 'Scan a new code'}
                onPress={() => navigation.goBack()}
              />
            </>
          }
        >
          {failed ? (
            <ProblemCard problem={failed} retries={false} host={host} />
          ) : (
            <View style={styles.connecting} accessible accessibilityState={{ busy: true }}>
              <Spinner size={22} />
              <Text tone="fgMuted" style={styles.words}>
                {address ? `Connecting to ${name}…` : 'Connecting…'}
              </Text>
            </View>
          )}
        </PageBody>
      )}
    </>
  )
}

const useStyles = makeStyles(() => ({
  connecting: { alignItems: 'center', gap: space.lg },
  words: { textAlign: 'center' }
}))
