import { Fragment, useMemo, useState } from 'react'
import { RefreshControl, View } from 'react-native'
import { Button } from '../components/Button'
import { GroupRow } from '../components/GroupRow'
import { IconButton } from '../components/IconButton'
import { Island, Section } from '../components/Island'
import { HostRing } from '../components/Marks'
import { TabPage } from '../components/Page'
import { Notice } from '../components/ProblemCard'
import { Search } from '../components/Search'
import { ScanCode } from '../components/ScanCode'
import { SessionRow } from '../components/SessionRow'
import { Text } from '../components/Text'
import { TerminalRow } from '../terminals/TerminalRow'
import { TryAgain } from '../components/TryAgain'
import { useHosts, useHostsNow, useNow } from '../hosts'
import { groupsOf } from '../hosts/groups'
import { awayOf, clockTime, finding, homeOf, isLive, type HomeRow, type HomeSection } from '../hosts/home'
import { commandInRow } from '../hosts/asking'
import { explain } from '../hosts/problems'
import { needsNewCode, onlyTheUserCanFix } from '../runtime/retries'
import type { HostRuntime } from '../runtime/types'
import { makeStyles, space, useTheme } from '../theme'
import { useAppNavigation } from '../navigation/types'

/** How often the times on the page move. */
const TICK = 15_000

/** The home: every session and plain terminal on every host, the sessions that need the user first. */
export function SessionsScreen() {
  const styles = useStyles()
  const { colors } = useTheme()
  const navigation = useAppNavigation()
  const hosts = useHosts()
  const hostsNow = useHostsNow()
  const now = useNow(TICK)
  const [typed, setTyped] = useState('')
  const searching = typed.trim() !== ''
  const all = useMemo(() => homeOf(hostsNow), [hostsNow])
  const home = useMemo(() => (searching ? homeOf(finding(hostsNow, typed)) : all), [hostsNow, typed, searching, all])
  // One whose only find is among those that need the user has nothing more to show.
  const shown = searching ? home.hosts.filter((section) => section.rows.length + section.terminals.length > 0) : home.hosts
  const any = hostsNow.some(({ sessions, terminals }) => sessions.list.length + (sessions.crashed?.length ?? 0) + terminals.list.length > 0)
  const groups = useMemo(() => groupsOf(hostsNow, typed), [hostsNow, typed])
  const hasGroups = hostsNow.some(({ panels }) => (panels.groups?.length ?? 0) > 0)
  // Where there is one that can be put in a group.
  const canGroup = !searching && hostsNow.some((now) => isLive(now) && now.panels.groups !== null && now.sessions.list.length > 0)
  const [pulled, setPulled] = useState(false)
  const connecting = hostsNow.some(({ state }) => state.state === 'connecting')
  const names = useMemo(() => backendNames(hosts.hosts.get()), [hosts, hostsNow])
  // Rows come over one that is being answered, and move it.
  let over = `${all.noNetwork} ${any} ${typed} ${groups.length} ${canGroup}`
  let first = true
  for (const group of groups) over += ` ${group.rows.length}`
  const rows = (each: readonly HomeRow[], needsYou: boolean) =>
    each.map((row) => {
      const asks = needsYou && { over, first }
      if (needsYou) {
        over += ` ${row.host.id}/${row.session.id}/${row.session.prompt?.id ?? ''}`
        if (row.live && commandInRow(row.session.prompt) !== null) first = false
      }
      return (
        <SessionRow
          key={`${row.host.id}/${row.session.id}`}
          row={row}
          backend={names.get(row.session.backend) ?? row.session.backend}
          now={now}
          namesHost={needsYou}
          {...asks}
        />
      )
    })
  const reconnect = () => {
    // What is online is up to date already.
    for (const host of hosts.hosts.get()) host.retry()
    setPulled(true)
    setTimeout(() => setPulled(false), 800)
  }
  return (
    <TabPage
      title="Sessions"
      action={<IconButton icon="history" label="History" size={24} onPress={() => navigation.navigate('History')} />}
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
      {(any || hasGroups || searching) && (
        <View style={styles.find}>
          <Search placeholder={hasGroups ? 'Find group or session' : 'Find session'} value={typed} onChange={setTyped} />
        </View>
      )}
      {all.noNetwork && (
        <Notice title="No network">
          {all.asOf === null ? undefined : `Last updated ${clockTime(all.asOf, now)}.`}
        </Notice>
      )}
      {(groups.length > 0 || canGroup) && (
        <Section
          title="Groups"
          {...(groups.length > 0 && { count: groups.length })}
          {...(canGroup && { action: <IconButton icon="plus" label="New group" onPress={() => navigation.navigate('NewGroup')} /> })}
        >
          {groups.length > 0 && (
            <Island>
              {groups.map((row) => (
                <Fragment key={`${row.host.id}/${row.group.id}`}>
                  <GroupRow row={row} namesHost={hostsNow.length > 1} />
                  {rows(row.rows, false)}
                </Fragment>
              ))}
            </Island>
          )}
        </Section>
      )}
      {home.needsYou.length + home.terminalsNeedYou.length > 0 && (
        <Section title="Needs you" count={home.needsYou.length + home.terminalsNeedYou.length}>
          <Island>
            {rows(home.needsYou, true)}
            {home.terminalsNeedYou.map((row) => (
              <TerminalRow key={`${row.host.id}/${row.terminal.id}/${row.terminal.startedAtMs}`} row={row} namesHost />
            ))}
          </Island>
        </Section>
      )}
      {searching && home.hosts.length + groups.length === 0 && (
        <Text size="secondary" tone="fgMuted">
          No match.
        </Text>
      )}
      {shown.map((section) => (
        <Section
          key={section.now.host.id}
          title={section.now.host.name}
          mark={<HostRing state={section.now.state} />}
        >
          {!all.noNetwork && <Away section={section} now={now} />}
          <Sessions section={section}>
            {rows(section.rows, false)}
            {section.terminals.map((row) => (
              <TerminalRow key={`${row.terminal.id}/${row.terminal.startedAtMs}`} row={row} />
            ))}
          </Sessions>
        </Section>
      ))}
    </TabPage>
  )
}

function Sessions({ section: { now, rows, terminals }, children }: { section: HomeSection; children: React.ReactNode }) {
  const styles = useStyles()
  if (rows.length + terminals.length > 0) return <Island>{children}</Island>
  // Not told on this connection: there may be some.
  if (!isLive(now)) return null
  const waiting = now.sessions.list.length + now.terminals.list.length > 0
  return (
    <Island>
      <Text size="secondary" tone="fgMuted" style={styles.empty}>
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
  const { state, sessions, terminals } = host
  if (isLive(host)) return null
  const known = sessions.asOf !== null
  // An empty list has nothing under it to date.
  const from = sessions.asOf === null || sessions.list.length + terminals.list.length === 0 ? '' : ` Last updated ${clockTime(sessions.asOf, now)}.`
  const away = awayOf(state)
  if (!away) {
    const online = state.state === 'online'
    const comingBack = known ? (online ? 'Updating…' : 'Reconnecting…') : online ? 'Loading sessions…' : 'Connecting…'
    return (
      <Text size="small" tone="fgMuted">
        {comingBack + from}
      </Text>
    )
  }
  const what = onlyTheUserCanFix(away) ? explain(away, host.host).title : 'Offline'
  return (
    <View style={styles.offline}>
      <Text size="small" tone="fgMuted">
        {`${what}.${from}`}
      </Text>
      <View style={styles.actions}>
        <Button small label="Details" onPress={() => navigation.navigate('Host', { hostId: host.host.id })} />
        {needsNewCode(away) ? <ScanCode /> : <TryAgain state={state} onPress={() => runtime?.retry()} />}
      </View>
    </View>
  )
}

/** What every host's agents are called, as each last said. */
function backendNames(hosts: readonly HostRuntime[]): ReadonlyMap<string, string> {
  return new Map(hosts.flatMap(({ facts }) => (facts.get()?.backends ?? []).map(({ id, name }) => [id, name] as const)))
}

const useStyles = makeStyles(() => ({
  // It belongs to the title more than to what is under it.
  find: { marginTop: -space.sm },
  empty: { paddingHorizontal: space.xl, paddingVertical: space.sm },
  offline: { gap: 10, paddingBottom: space.xs },
  actions: { flexDirection: 'row', gap: 10 }
}))
