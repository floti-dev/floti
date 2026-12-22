import { CommonActions } from '@react-navigation/native'
import { useEffect, useState } from 'react'
import { View } from 'react-native'
import { Button } from '../components/Button'
import { KeyInstall } from '../components/KeyInstall'
import { PageBody } from '../components/Page'
import { PageHeader } from '../components/PageHeader'
import { ProblemCard } from '../components/ProblemCard'
import { Spinner } from '../components/Spinner'
import { Text } from '../components/Text'
import { useHosts, useStore } from '../hosts'
import { targetOf } from '../hosts/address'
import type { InstallWay } from '../hosts/install'
import type { PageProps } from '../navigation/types'
import { makeStyles, space } from '../theme'

/** A host's first connection. Leaving the page gives it up. */
export function ConnectingScreen({ navigation, route }: PageProps<'Connecting'>) {
  const styles = useStyles()
  const { name, address } = route.params
  const hosts = useHosts()
  const [trial] = useState(() => hosts.add(name, address))
  const { runtime } = trial
  const state = useStore(runtime.state)
  const online = state.state === 'online'
  // Kept here, for the step goes while the host is tried again.
  const [way, setWay] = useState<InstallWay['id']>('unix')
  const [triedKey, setTriedKey] = useState(false)
  useEffect(() => () => trial.cancel(), [trial])
  useEffect(() => {
    // There is nothing to go back to: the host is added.
    if (online) navigation.dispatch(CommonActions.reset({ index: 0, routes: [{ name: 'Tabs' }] }))
  }, [online, navigation])
  const failed = state.state === 'offline' ? state.problem : null
  const refused = failed?.kind === 'sshKeyRefused'
  const connect = () => {
    setTriedKey(true)
    runtime.retry()
  }
  return (
    <>
      <PageHeader title={name} detail={targetOf(address)} />
      <PageBody
        centered={!refused}
        foot={
          <>
            {refused && <Button kind="primary" label="Connect" onPress={connect} />}
            <Button label={failed ? 'Change the address' : 'Cancel'} onPress={() => navigation.goBack()} />
          </>
        }
      >
        {refused ? (
          <>
            <Text size="title" accessibilityRole="header">
              Let this phone in
            </Text>
            <KeyInstall on={name} chosen={way} onChoose={setWay} />
            {triedKey && (
              <Text size="secondary" tone="warn" accessibilityLiveRegion="polite">
                {`${name} still doesn’t know this phone.`}
              </Text>
            )}
          </>
        ) : failed ? (
          <ProblemCard problem={failed} retries={false} host={{ id: runtime.id, name, address }}>
            <Button small kind="primary" label="Try again" onPress={() => runtime.retry()} />
          </ProblemCard>
        ) : (
          <View style={styles.connecting} accessible accessibilityState={{ busy: true }}>
            <Spinner size={22} />
            <Text tone="fgMuted" style={styles.words}>
              {`Connecting to ${name}…`}
            </Text>
          </View>
        )}
      </PageBody>
    </>
  )
}

const useStyles = makeStyles(() => ({
  connecting: { alignItems: 'center', gap: space.lg },
  words: { textAlign: 'center' }
}))
