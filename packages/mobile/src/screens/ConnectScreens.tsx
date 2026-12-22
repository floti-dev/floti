import { CommonActions } from '@react-navigation/native'
import { useEffect, useState } from 'react'
import { View } from 'react-native'
import { Button } from '../components/Button'
import { HostKeys } from '../components/HostKeys'
import { Icon } from '../components/Icon'
import { Island, Section } from '../components/Island'
import { PageBody } from '../components/Page'
import { PageHeader } from '../components/PageHeader'
import { ProblemCard } from '../components/ProblemCard'
import { Spinner } from '../components/Spinner'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHosts, useStore } from '../hosts'
import { targetOf } from '../hosts/address'
import type { PageProps } from '../navigation/types'
import type { HostRuntime } from '../runtime/types'
import { makeStyles, space } from '../theme'

/** A host's first connection. Leaving the page gives it up. */
export function ConnectingScreen({ navigation, route }: PageProps<'Connecting'>) {
  const { name, address } = route.params
  const hosts = useHosts()
  const [trial] = useState(() => hosts.add(name, address))
  const { runtime } = trial
  const state = useStore(runtime.state)
  const online = state.state === 'online'
  useEffect(() => () => trial.cancel(), [trial])
  useEffect(() => {
    if (!online) return
    // There is nothing to go back to: the host is added.
    navigation.dispatch(
      CommonActions.reset({ index: 1, routes: [{ name: 'Tabs' }, { name: 'Connected', params: { hostId: runtime.id } }] })
    )
  }, [online, navigation, runtime])
  const failed = state.state === 'offline' ? state.problem : null
  const asking = state.state === 'connecting' && state.step === 'asking'
  return (
    <>
      <PageHeader title={name} detail={targetOf(address)} />
      <PageBody
        centered
        foot={<Button label={failed ? 'Change the address' : 'Cancel'} onPress={() => navigation.goBack()} />}
      >
        {failed ? (
          <ProblemCard problem={failed} retries={false} host={{ id: runtime.id, name, address }}>
            <Button small kind="primary" label="Try again" onPress={() => runtime.retry()} />
          </ProblemCard>
        ) : (
          <Section title="Connecting">
            <Island>
              <Step
                at={asking || online ? 'done' : 'now'}
                doing="Reaching the computer over SSH"
                done="Reached the computer over SSH"
              />
              <Step
                at={online ? 'done' : asking ? 'now' : 'next'}
                doing="Looking for the Floti host there"
                done="Found the Floti host there"
              />
              <Step at={online ? 'done' : 'next'} doing="Pinning its host key" done="Pinned its host key" />
            </Island>
          </Section>
        )}
      </PageBody>
    </>
  )
}

function Step({ at, doing, done }: { at: 'done' | 'now' | 'next'; doing: string; done: string }) {
  const styles = useStyles()
  return (
    <View style={styles.step} accessible accessibilityState={{ busy: at === 'now', checked: at === 'done' }}>
      <View style={styles.mark}>
        {at === 'done' && <Icon name="check" size={18} tone="success" />}
        {at === 'now' && <Spinner />}
        {at === 'next' && <View style={styles.next} />}
      </View>
      <Text tone={at === 'done' ? 'fgMuted' : at === 'now' ? 'fg' : 'fgSubtle'} style={styles.words}>
        {at === 'done' ? done : doing}
      </Text>
    </View>
  )
}

export function ConnectedScreen({ navigation, route }: PageProps<'Connected'>) {
  const styles = useStyles()
  const host = useHost(route.params.hostId)
  const details = useHostDetails(host)
  if (!host || !details) return null
  return (
    <PageBody
      centered
      foot={
        <Button
          kind="primary"
          label="Go to sessions"
          onPress={() => navigation.popTo('Tabs', { screen: 'Sessions' })}
        />
      }
    >
      <View style={styles.connected}>
        <View style={styles.check}>
          <Icon name="check" size={24} tone="success" />
        </View>
        <Text size="title" accessibilityRole="header" style={styles.centered}>
          {`Connected to ${details.name}`}
        </Text>
        <Counted host={host} />
      </View>
      <HostKeys host={host} />
    </PageBody>
  )
}

function Counted({ host }: { host: HostRuntime }) {
  const styles = useStyles()
  const { list, current } = useStore(host.sessions)
  return (
    <Text tone="fgMuted" style={styles.centered}>
      {current ? countSessions(list.filter(({ command }) => command === null).length) : 'Reading its sessions…'}
    </Text>
  )
}

function countSessions(count: number): string {
  if (count === 0) return 'No sessions are running there yet.'
  return count === 1 ? '1 session is running there.' : `${count} sessions are running there.`
}

const useStyles = makeStyles(({ colors }) => ({
  step: { flexDirection: 'row', alignItems: 'center', gap: 14, minHeight: 50, paddingHorizontal: space.lg, paddingVertical: 14 },
  mark: { width: 20, alignItems: 'center' },
  next: { width: 12, height: 12, borderRadius: 6, borderWidth: 1.5, borderColor: colors.fgSubtle },
  words: { flex: 1 },
  connected: { alignItems: 'center', gap: 14, paddingBottom: space.sm },
  check: {
    width: 52,
    height: 52,
    alignItems: 'center',
    justifyContent: 'center',
    borderRadius: 26,
    borderWidth: 1,
    borderColor: colors.borderStrong,
    backgroundColor: colors.surface
  },
  centered: { textAlign: 'center' }
}))
