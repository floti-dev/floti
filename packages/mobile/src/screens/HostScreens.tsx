import { useState } from 'react'
import { View } from 'react-native'
import { Anywhere } from '../components/Anywhere'
import { Button, Buttons } from '../components/Button'
import { CopyButton } from '../components/CopyBlock'
import { Details } from '../components/Details'
import { HostFacts, Key } from '../components/HostFacts'
import { Island } from '../components/Island'
import { KeyInstall } from '../components/KeyInstall'
import { HostRing } from '../components/Marks'
import { MenuItem } from '../components/MenuItem'
import { PageBody } from '../components/Page'
import { PageHeader } from '../components/PageHeader'
import { ProblemCard } from '../components/ProblemCard'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useRetrying } from '../components/TryAgain'
import { useHost, useHostDetails, useHosts, useRelayed, useStore } from '../hosts'
import { targetOf } from '../hosts/address'
import { awayOf, isLive } from '../hosts/home'
import type { InstallWay } from '../hosts/install'
import type { PageProps } from '../navigation/types'
import { needsNewCode } from '../runtime/retries'
import type { HostRuntime } from '../runtime/types'
import { control, makeStyles, space } from '../theme'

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
        <View>
          <Retry host={host} />
          <MenuItem icon="pencil" label="Edit host" onPress={() => navigation.navigate('EditHost', { hostId })} />
          <MenuItem icon="trash" tone="danger" label="Remove host" onPress={() => navigation.navigate('RemoveHost', { hostId })} />
        </View>
      </PageBody>
    </>
  )
}

/** Tries a computer that is away, or says that it is being tried. */
function Retry({ host }: { host: HostRuntime }) {
  const state = useStore(host.state)
  const { trying, retry } = useRetrying(state, () => host.retry())
  const away = awayOf(state)
  if (!away || needsNewCode(away)) return null
  return <MenuItem icon="refresh" label={trying ? 'Reconnecting…' : 'Try again'} off={trying} onPress={retry} />
}

function Standing({ host }: { host: HostRuntime }) {
  const styles = useStyles()
  const state = useStore(host.state)
  const details = useStore(host.host)
  const sessions = useStore(host.sessions)
  const relayed = useRelayed(host)
  const away = awayOf(state)
  if (away) {
    return <ProblemCard problem={away} host={details} />
  }
  const running = sessions.list.filter(({ command }) => command === null).length
  const title = state.state === 'online' ? 'Connected' : host.facts.get() ? 'Reconnecting…' : 'Connecting…'
  return (
    <Island>
      <View style={styles.standing} accessibilityLiveRegion="polite">
        <View style={styles.lead}>
          <HostRing state={state} />
        </View>
        <View style={styles.words}>
          <Text>{title}</Text>
          {state.state === 'online' && (
            <Text size="small" tone="fgMuted">
              {!isLive({ state, sessions })
                ? 'Loading sessions…'
                : running === 1
                  ? '1 session running'
                  : `${running} sessions running`}
            </Text>
          )}
        </View>
        {state.state === 'online' && (
          <Text size="value" tone="fgMuted">
            {relayed ? 'Through a relay' : 'Direct'}
          </Text>
        )}
      </View>
    </Island>
  )
}

/** Asks before a host is removed. */
export function RemoveHostSheet({ navigation, route }: PageProps<'RemoveHost'>) {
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
    <Sheet title={`Remove ${name} from this phone?`}>
      <Text size="secondary" tone="fgMuted">
        Its sessions keep running.
      </Text>
      {failure !== null && (
        <>
          <Text tone="danger">Couldn’t remove the host</Text>
          <Details>{failure}</Details>
        </>
      )}
      <Buttons>
        <Button kind="danger" label="Remove host" onPress={remove} />
        <Button kind="quiet" label="Cancel" onPress={() => navigation.goBack()} />
      </Buttons>
    </Sheet>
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
              <Key label="Fingerprint" value={fingerprint} />
              <Buttons>
                <CopyButton main text={line} label="Copy key only" />
              </Buttons>
            </>
          )}
        </KeyInstall>
      </PageBody>
    </>
  )
}

const useStyles = makeStyles(() => ({
  standing: {
    minHeight: control.tallRow,
    flexDirection: 'row',
    alignItems: 'center',
    gap: control.leadGap,
    paddingHorizontal: space.xl
  },
  lead: { width: control.lead, alignItems: 'center' },
  words: { flex: 1 }
}))
