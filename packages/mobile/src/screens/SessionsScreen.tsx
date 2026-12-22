import { useMemo, useState } from 'react'
import { RefreshControl, View } from 'react-native'
import { Button, TryAgain } from '../components/Button'
import { Island, Section } from '../components/Island'
import { HostRing } from '../components/Marks'
import { TabPage } from '../components/Page'
import { Notice } from '../components/ProblemCard'
import { SessionRow } from '../components/SessionRow'
import { Text } from '../components/Text'
import { useHosts, useHostsNow, useNow } from '../hosts'
import { awayOf, clockTime, homeOf, isLive, type HomeRow, type HomeSection } from '../hosts/home'
import { explain } from '../hosts/problems'
import { onlyTheUserCanFix } from '../runtime/retries'
import type { HostState } from '../runtime/types'
import { makeStyles, space, useTheme } from '../theme'
import { useAppNavigation } from '../navigation/types'

/** How often the times on the page move. */
const TICK = 15_000

/** The home: every session on every host, those that need the user first. */
export function SessionsScreen() {
  const styles = useStyles()
  const { colors } = useTheme()
  const hosts = useHosts()
  const hostsNow = useHostsNow()
  const now = useNow(TICK)
  const home = useMemo(() => homeOf(hostsNow), [hostsNow])
  const [pulled, setPulled] = useState(false)
  const connecting = hostsNow.some(({ state }) => state.state === 'connecting')
  const names = useMemo(() => backendNames(hostsNow.map(({ state }) => state)), [hostsNow])
  const rows = (each: readonly HomeRow[], namesHost: boolean) =>
    each.map((row) => (
      <SessionRow
        key={`${row.host.id}/${row.session.id}`}
        row={row}
        backend={names.get(row.session.backend) ?? row.session.backend}
        now={now}
        namesHost={namesHost}
      />
    ))
  const reconnect = () => {
    // What is online is up to date already.
    for (const host of hosts.hosts.get()) host.retry()
    setPulled(true)
    setTimeout(() => setPulled(false), 800)
  }
  return (
    <TabPage
      title="Sessions"
      refreshControl={
        <RefreshControl
          refreshing={pulled && connecting}
          onRefresh={reconnect}
          colors={[colors.accent]}
          tintColor={colors.accent}
          progressBackgroundColor={colors.surface}
        />
      }
    >
      {home.noNetwork && (
        <Notice title="No connection">
          {home.asOf === null
            ? 'Floti connects when the network is back.'
            : `These are your sessions as they were at ${clockTime(home.asOf, now)}. Floti reconnects when the network is back.`}
        </Notice>
      )}
      {home.needsYou.length > 0 && (
        <Section title="Needs you" mark={<View style={[styles.needs, !home.needsYou.some(({ live }) => live) && styles.needed]} />}>
          <Island>{rows(home.needsYou, true)}</Island>
        </Section>
      )}
      {home.hosts.map((section) => (
        <Section
          key={section.now.host.id}
          title={section.now.host.name}
          mark={<HostRing state={section.now.state} />}
        >
          {!home.noNetwork && <Away section={section} now={now} />}
          <Sessions section={section}>{rows(section.rows, false)}</Sessions>
        </Section>
      ))}
    </TabPage>
  )
}

function Sessions({ section: { now, rows }, children }: { section: HomeSection; children: React.ReactNode }) {
  const styles = useStyles()
  if (rows.length > 0) return <Island>{children}</Island>
  // Not told on this connection: there may be some.
  if (!isLive(now)) return null
  const waiting = now.sessions.list.length > 0
  return (
    <Island>
      <Text size="secondary" tone="fgSubtle" style={styles.empty}>
        {waiting ? 'No other sessions running.' : 'No sessions running.'}
      </Text>
    </Island>
  )
}

/** Says once that a host's rows are not live, why, and from when they are. */
function Away({ section: { now: host }, now }: { section: HomeSection; now: number }) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const runtime = useHosts().get(host.host.id)
  const { state, sessions } = host
  if (isLive(host)) return null
  const at = sessions.asOf === null ? '' : clockTime(sessions.asOf, now)
  const none = sessions.list.length === 0
  const from = at && (none ? ` No sessions were running at ${at}.` : ` Its sessions are as they were at ${at}.`)
  const away = awayOf(state)
  if (!away) {
    const online = state.state === 'online'
    const comingBack = at ? (online ? 'Updating…' : 'Reconnecting…') : online ? 'Reading its sessions…' : 'Connecting…'
    return (
      <Text size="small" tone="fgMuted" style={styles.away}>
        {comingBack + from}
      </Text>
    )
  }
  const { title, todo } = explain(away.problem, host.host)
  return (
    <View style={styles.offline}>
      <Text size="small" tone="fgMuted" style={styles.away}>
        {`${title}.${from}${onlyTheUserCanFix(away.problem) ? ` ${todo}` : ''}`}
      </Text>
      <View style={styles.actions}>
        <TryAgain trying={away.trying} onPress={() => runtime?.retry()} />
        <Button small label="Details" onPress={() => navigation.navigate('Host', { hostId: host.host.id })} />
      </View>
    </View>
  )
}

function backendNames(states: readonly HostState[]): ReadonlyMap<string, string> {
  return new Map(
    states.flatMap((state) => (state.state === 'online' ? state.welcome.backends.map(({ id, name }) => [id, name]) : []))
  )
}

const useStyles = makeStyles(({ colors }) => ({
  needs: { width: 6, height: 6, borderRadius: 3, backgroundColor: colors.warn },
  needed: { opacity: 0.5 },
  empty: { padding: space.lg },
  away: { paddingHorizontal: space.xs },
  offline: { gap: 10, paddingBottom: space.xs },
  actions: { flexDirection: 'row', gap: 10, paddingHorizontal: space.xs }
}))
