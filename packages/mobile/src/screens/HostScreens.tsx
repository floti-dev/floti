import { useState } from 'react'
import { View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Anywhere } from '../components/Anywhere'
import { Button } from '../components/Button'
import { CopyButton } from '../components/CopyBlock'
import { Details } from '../components/Details'
import { HostFacts, Key } from '../components/HostFacts'
import { Island } from '../components/Island'
import { KeyInstall } from '../components/KeyInstall'
import { HostRing } from '../components/Marks'
import { PageBody } from '../components/Page'
import { PageHeader } from '../components/PageHeader'
import { ProblemCard } from '../components/ProblemCard'
import { Text } from '../components/Text'
import { TryAgain } from '../components/TryAgain'
import { useHost, useHostDetails, useHosts, useRelayed, useStore } from '../hosts'
import { targetOf } from '../hosts/address'
import { awayOf, isLive } from '../hosts/home'
import type { InstallWay } from '../hosts/install'
import type { PageProps } from '../navigation/types'
import { needsNewCode } from '../runtime/retries'
import type { HostRuntime } from '../runtime/types'
import { makeStyles, space } from '../theme'

/** One host: how it is connected, what it is held to, and removing it. */
export function HostScreen({ navigation, route }: PageProps<'Host'>) {
  const { hostId } = route.params
  const host = useHost(hostId)
  const details = useHostDetails(host)
  if (!host || !details) return null
  return (
    <>
      <PageHeader title={details.name} detail={details.address && targetOf(details.address)} />
      <PageBody>
        <Standing host={host} />
        <Anywhere host={host} />
        <HostFacts host={host} />
        <View style={{ gap: 10 }}>
          <Button icon="pencil" label="Edit host" onPress={() => navigation.navigate('EditHost', { hostId })} />
          <Button kind="danger" label="Remove host" onPress={() => navigation.navigate('RemoveHost', { hostId })} />
        </View>
      </PageBody>
    </>
  )
}

function Standing({ host }: { host: HostRuntime }) {
  const styles = useStyles()
  const state = useStore(host.state)
  const details = useStore(host.host)
  const sessions = useStore(host.sessions)
  const relayed = useRelayed(host)
  const away = awayOf(state)
  if (away) {
    return (
      <ProblemCard problem={away} host={details}>
        {!needsNewCode(away) && <TryAgain state={state} onPress={() => host.retry()} />}
      </ProblemCard>
    )
  }
  const running = sessions.list.filter(({ command }) => command === null).length
  const title = state.state === 'online' ? 'Connected' : host.facts.get() ? 'Reconnecting…' : 'Connecting…'
  return (
    <Island>
      <View style={styles.standing} accessibilityLiveRegion="polite">
        <HostRing state={state} size={9} />
        <View style={styles.words}>
          <Text>{title}</Text>
          {state.state === 'online' && (
            <Text size="small" tone="fgSubtle">
              {!isLive({ state, sessions })
                ? 'Loading sessions…'
                : running === 1
                  ? '1 session running'
                  : `${running} sessions running`}
            </Text>
          )}
        </View>
        {state.state === 'online' && (
          <Text size="small" tone="fgSubtle">
            {relayed ? 'Through a relay' : 'Direct'}
          </Text>
        )}
      </View>
    </Island>
  )
}

/** Asks before a host is removed. */
export function RemoveHostSheet({ navigation, route }: PageProps<'RemoveHost'>) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  const hosts = useHosts()
  const details = useHostDetails(useHost(route.params.hostId))
  // The name stays while the sheet closes over a host that is gone.
  const [name] = useState(details?.name ?? '')
  const [failure, setFailure] = useState<string | null>(null)
  const remove = () => {
    hosts.remove(route.params.hostId).then(
      () => navigation.popTo('Tabs'),
      (error: unknown) => setFailure(error instanceof Error ? error.message : String(error))
    )
  }
  return (
    <View style={[styles.sheet, { paddingBottom: Math.max(space.xl, bottom + space.md) }]}>
      <Text size="heading" accessibilityRole="header">
        {`Remove ${name} from this phone?`}
      </Text>
      <Text size="secondary" tone="fgMuted">
        Its sessions keep running.
      </Text>
      {failure !== null && (
        <>
          <Text tone="danger">Couldn’t remove the host</Text>
          <Details>{failure}</Details>
        </>
      )}
      <View style={styles.actions}>
        <Button kind="danger" label="Remove host" onPress={remove} />
        <Button label="Cancel" onPress={() => navigation.goBack()} />
      </View>
    </View>
  )
}

export function KeyScreen() {
  const [way, setWay] = useState<InstallWay['id']>('unix')
  return (
    <>
      <PageHeader title="SSH key" />
      <PageBody>
        <KeyInstall on="the computer" chosen={way} onChoose={setWay}>
          {({ line, fingerprint }) => (
            <>
              <CopyButton text={line} label="Copy key only" />
              <Key label="Fingerprint" value={fingerprint} />
            </>
          )}
        </KeyInstall>
      </PageBody>
    </>
  )
}

const useStyles = makeStyles(() => ({
  standing: { flexDirection: 'row', alignItems: 'center', gap: space.md, paddingHorizontal: space.xl, paddingVertical: 14 },
  words: { flex: 1, gap: 2 },
  sheet: { gap: space.md, paddingHorizontal: space.xl, paddingTop: space.xl },
  actions: { gap: 10, paddingTop: space.xs }
}))
