import { useIsFocused } from '@react-navigation/native'
import { memo, useCallback, useEffect, useMemo, useState } from 'react'
import { Keyboard, Pressable, SectionList, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Button } from '../components/Button'
import { Empty } from '../components/Empty'
import { BackendMark } from '../components/Icon'
import { Loading } from '../components/Loading'
import { WIDEST } from '../components/Page'
import { PageHeader } from '../components/PageHeader'
import { Search } from '../components/Search'
import { Spinner } from '../components/Spinner'
import { Text } from '../components/Text'
import { useHosts, useHostsNow, useNow, useStore } from '../hosts'
import { awayOf, folderName, type HostNow } from '../hosts/home'
import { listed } from '../launch/ending'
import { useAppNavigation } from '../navigation/types'
import type { HostId } from '../runtime/types'
import { clock } from '../session/clock'
import { control, makeStyles, radius, space, type } from '../theme'
import { HistoryList, type HistoryView } from './list'
import { agoOf, byDay, type PastSession, piecesOf } from './past'

/** In place of a host's number for a session, which it gives from 1, where it has none. */
const NO_SESSION = 0

/** How often the ages on the page move. */
const TICK = 60_000

/** The past sessions of every computer that can be resumed, and a search over what was said in them. */
export function HistoryScreen() {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  const hosts = useHosts()
  const hostsNow = useHostsNow()
  const focused = useIsFocused()
  const now = useNow(TICK)
  const [history] = useState(() => new HistoryList(hosts.hosts, clock))
  const view = useStore(history.view)
  const [typed, setTyped] = useState('')
  useEffect(() => history.open(), [history])
  useEffect(() => history.show(focused), [history, focused])
  const days = useMemo(() => byDay(view.sessions, now), [view.sessions, now])
  // One that is away has none in the list.
  const names = useMemo(() => {
    const there = hostsNow.filter(({ state }) => awayOf(state) === null)
    return new Map(there.length > 1 ? there.map(({ host }) => [host.id, host.name]) : [])
  }, [hostsNow])
  const navigation = useAppNavigation()
  const open = useCallback(
    (session: PastSession) => {
      // The search's keyboard would stay up over what opens.
      Keyboard.dismiss()
      navigation.navigate('Session', { hostId: session.hostId, sessionId: session.sessionId ?? NO_SESSION, past: session })
    },
    [navigation]
  )
  return (
    <>
      <PageHeader title="History" />
      <View style={styles.find}>
        <Search
          placeholder="Find session"
          value={typed}
          onChange={(next) => {
            setTyped(next)
            history.type(next)
          }}
        />
      </View>
      <SectionList
        // Another search begins at its top.
        key={view.search}
        style={styles.list}
        contentContainerStyle={[styles.content, { paddingBottom: Math.max(space.lg, bottom + space.sm) }]}
        sections={days}
        keyExtractor={({ hostId, conversationId }) => `${hostId}/${conversationId}`}
        renderSectionHeader={({ section }) => (
          <Text size="label" tone="fgMuted" accessibilityRole="header" style={styles.day}>
            {section.title}
          </Text>
        )}
        renderItem={({ item }) => (
          <PastRow session={item} hostName={names.get(item.hostId) ?? null} age={agoOf(item.at, now)} search={view.search} onOpen={open} />
        )}
        stickySectionHeadersEnabled={false}
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode="on-drag"
        onEndReached={() => history.more()}
        // Half a screen: the first answer is longer than that, so nothing more is asked for until the list is scrolled.
        onEndReachedThreshold={0.5}
        ListHeaderComponent={
          view.failed.length > 0 && days.length > 0 ? (
            <Failed names={namesOf(view.failed, hostsNow)} onRetry={() => history.retry()} />
          ) : undefined
        }
        ListEmptyComponent={<Nothing view={view} hosts={hostsNow} onRetry={() => history.retry()} />}
        ListFooterComponent={view.loadingMore ? <Spinner /> : undefined}
        ListFooterComponentStyle={styles.foot}
      />
    </>
  )
}

/** In place of the list while it has nothing, saying which of the reasons it is. */
function Nothing({ view, hosts, onRetry }: { view: HistoryView; hosts: readonly HostNow[]; onRetry: () => void }) {
  if (view.failed.length > 0) {
    return <Empty title={cannotRead(namesOf(view.failed, hosts))} action={<Button small label="Try again" onPress={onRetry} />} />
  }
  if (view.loading) return <Loading />
  const away = namesOf(view.away, hosts)
  if (away.length > 0 && away.length === hosts.length) return <Empty title="Not connected" />
  const title = view.search === '' ? 'No past sessions' : 'No matches'
  // What is on a computer that is away nobody knows.
  return <Empty title={title}>{away.length > 0 ? `${listed(away)} ${away.length > 1 ? 'are' : 'is'} offline` : undefined}</Empty>
}

function Failed({ names, onRetry }: { names: readonly string[]; onRetry: () => void }) {
  const styles = useStyles()
  return (
    <View style={styles.failed} accessibilityLiveRegion="polite">
      <Text size="small" tone="fgMuted" style={styles.why}>
        {cannotRead(names)}
      </Text>
      <Button small label="Try again" onPress={onRetry} />
    </View>
  )
}

const cannotRead = (names: readonly string[]) => `Can’t read history on ${listed(names)}`

const namesOf = (ids: readonly HostId[], hosts: readonly HostNow[]) =>
  hosts.filter(({ host }) => ids.includes(host.id)).map(({ host }) => host.name)

interface PastRowProps {
  session: PastSession
  /** Its computer, where there is more than one. */
  hostName: string | null
  age: string
  search: string
  onOpen: (session: PastSession) => void
}

const PastRow = memo(function PastRow({ session, hostName, age, search, onOpen }: PastRowProps) {
  const styles = useStyles()
  const { name, backend, folder, line } = session
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={[name, folderName(folder), hostName, age, line].filter(Boolean).join(', ')}
      onPress={() => onOpen(session)}
      style={({ pressed }) => [styles.row, pressed && styles.pressed]}
    >
      <View style={styles.mark}>
        <BackendMark backend={backend} size={18} />
      </View>
      <View style={styles.text}>
        <Text size="strong" numberOfLines={1}>
          {name}
        </Text>
        <View style={styles.where}>
          <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.place}>
            {folderName(folder)}
            {hostName !== null && (
              <Text size="small" tone="fgSubtle">
                {` · ${hostName}`}
              </Text>
            )}
          </Text>
          <Text size="small" tone="fgSubtle">
            {age}
          </Text>
        </View>
        {line !== null && (
          <Text size="secondary" tone="fgMuted" numberOfLines={1} style={styles.line}>
            {piecesOf(line, search).map(({ text, found }, index) =>
              found ? (
                <Text key={index} size="secondary" style={styles.found}>
                  {text}
                </Text>
              ) : (
                text
              )
            )}
          </Text>
        )}
      </View>
    </Pressable>
  )
})

const useStyles = makeStyles(({ colors, fills }) => ({
  find: { width: '100%', maxWidth: WIDEST, alignSelf: 'center', paddingHorizontal: space.xl, paddingTop: 9 },
  list: { flex: 1 },
  content: { width: '100%', maxWidth: WIDEST, alignSelf: 'center' },
  day: { paddingHorizontal: space.xl, paddingTop: 19, paddingBottom: 6 },
  row: { minHeight: control.tallRow, flexDirection: 'row', gap: control.leadGap, paddingHorizontal: space.xl, paddingVertical: space.sm },
  pressed: { backgroundColor: fills.plain },
  mark: { width: control.lead, height: type.strong.lineHeight, alignItems: 'center', justifyContent: 'center' },
  text: { flex: 1, minWidth: 0, gap: 2 },
  where: { flexDirection: 'row', gap: space.sm },
  place: { flex: 1, minWidth: 0 },
  line: { marginTop: 3 },
  found: { fontWeight: 500, backgroundColor: colors.accentSoft, borderRadius: radius.segment },
  failed: { flexDirection: 'row', alignItems: 'center', gap: space.md, paddingHorizontal: space.xl, paddingTop: space.lg },
  why: { flex: 1, minWidth: 0 },
  foot: { alignItems: 'center', paddingVertical: space.md }
}))
