import { useIsFocused } from '@react-navigation/native'
import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Keyboard } from 'react-native'
import { useArtifactList, useHostArtifacts } from '../artifacts'
import { Empty } from '../components/Empty'
import { IconButton } from '../components/IconButton'
import { PageHeader } from '../components/PageHeader'
import { Past } from '../history/PastPage'
import { useHost, useHostDetails, useHostState, useStore } from '../hosts'
import { type PageProps, type RootParams, useAppNavigation } from '../navigation/types'
import type { Host, HostRuntime, HostState } from '../runtime/types'
import { PlainTerminal } from '../terminals/TerminalScreen'
import { ArtifactPage } from './ArtifactPage'
import { FilesHostContext } from './chat/folder'
import { FilePage } from './FilePage'
import { type GoTo, GoToContext } from './goTo'
import { LinkPage } from './LinkPage'
import { Pager } from './Pager'
import { groupPanels, isBorrowed, type Panel, panelsOf, sessionKey } from './panels'
import { type Kept, keptOf, SessionPage } from './SessionPage'
import { linkTo } from './shares'
import { useLatest } from './since'
import { useShares } from './useShares'
import { begin, follow, settle } from './walk'

/** The pages of a group, or one session with its child sessions, its commands and what they made, each a page. */
export function SessionScreen({ route, navigation }: PageProps<'Session'>) {
  const { hostId, past } = route.params
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  const state = useHostState(runtime)
  if (!runtime || !host || !state) {
    return (
      <>
        <PageHeader title="Session" />
        <Empty title="This computer was removed" />
      </>
    )
  }
  return (
    <FilesHostContext value={hostId}>
      {past ? (
        <Past
          key={`${hostId}/${past.conversationId}`}
          runtime={runtime}
          host={host}
          state={state}
          past={past}
          onResumed={(sessionId) => navigation.setParams({ sessionId, past: undefined })}
        />
      ) : (
        <Pages key={hostId} runtime={runtime} host={host} state={state} asked={route.params} />
      )}
    </FilesHostContext>
  )
}

interface PagesProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  /** Whose pages they are, and which is on show: `panel`, or the session itself. Another each time something goes to one. */
  asked: RootParams['Session']
}

function Pages({ runtime, host, state, asked }: PagesProps) {
  const { sessionId, group, version } = asked
  const navigation = useAppNavigation()
  // A page over this one leaves it mounted.
  const focused = useIsFocused()
  const panels = usePanels(runtime, group, sessionId)
  const keys = panels.map(({ key }) => key)
  const own = sessionId === null ? null : sessionKey(sessionId)
  // One that has gone leaves its session on show, or the first there is.
  const on = [asked.panel, own].find((key) => key != null && keys.includes(key)) ?? keys[0] ?? NOTHING
  const [walk, setWalk] = useState(() => begin(keys, on))
  const now = follow(walk, keys, on)
  if (now !== walk) setWalk(now)
  // The page left stays mounted, and its message box would go on taking what is typed.
  const typedOn = useRef(now.on)
  useLayoutEffect(() => {
    if (typedOn.current === now.on) return
    typedOn.current = now.on
    Keyboard.dismiss()
  }, [now.on])
  const shown = focused ? panels.find(({ key }) => key === now.on) : undefined
  const session = shown?.kind === 'session' ? shown.id : null
  // Before the pages begin to follow anything, which they do in effects.
  useLayoutEffect(() => (session === null ? undefined : runtime.show(session)), [runtime, session])
  /** What each page is left at, for as long as the session is open. */
  const [kept] = useState(() => new Map<string, Kept>())

  const goTo = useCallback<GoTo>(
    (key, version) => {
      const panel = panels.find((each) => each.key === key)
      if (!panel) return false
      if (panel.kind === 'session') runtime.opened.tapped(panel.id)
      navigation.setParams(
        // One that is put beside the session has its page among that one's.
        panel.kind === 'session' && !isBorrowed(panel)
          ? { sessionId: panel.id, panel: undefined, version: undefined, view: undefined }
          : // One of an older version is opened as such, and otherwise the newest is followed.
            { panel: key, version: panel.kind === 'artifact' && version !== panel.artifact.version ? version : undefined, view: undefined }
      )
      return true
    },
    [runtime, navigation, panels]
  )
  const groups = useStore(runtime.panels).groups
  const found = groups?.find(({ id }) => id === group)
  const seen = useLatest(found ?? null)
  const groupName = group === undefined ? null : (seen?.name ?? 'Group')
  if (seen !== null && groups !== null && !found) {
    return (
      <>
        <PageHeader title={seen.name} />
        <Empty title="This group was removed" />
      </>
    )
  }
  if (groupName !== null && panels.length === 0) {
    return (
      <>
        <PageHeader title={groupName}>
          {seen !== null && (
            <IconButton icon="more" label="Group menu" onPress={() => navigation.navigate('GroupMenu', { hostId: host.id, group: seen.id })} />
          )}
        </PageHeader>
        <Empty title="No sessions in this group" />
      </>
    )
  }
  const page = (key: string) => {
    const panel = panels.find((each) => each.key === key)
    // It went while the row still moves away from it.
    if (!panel) return null
    const of = { runtime, host, state, panel, panels, goTo, showing: focused && key === now.on }
    switch (panel.kind) {
      case 'artifact':
        return <ArtifactPage {...of} panel={panel} page={{ sessionId, group }} version={key === on ? version : undefined} />
      case 'file':
        return <FilePage {...of} panel={panel} />
      case 'link':
        return <LinkPage {...of} panel={panel} />
      case 'terminal':
        return (
          <PlainTerminal
            runtime={runtime}
            host={host}
            state={state}
            asked={{ hostId: host.id, terminalId: panel.id, startedAtMs: panel.startedAtMs }}
            strip={{ host: runtime, panels, on: key, tasks: [], goTo }}
            showing={of.showing}
          />
        )
      case 'session':
        break
    }
    return (
      <SessionPage
        {...of}
        panel={panel}
        group={groupName}
        asked={key === on ? asked : null}
        kept={keptOf(kept, runtime, panel.id)}
        // The conversation goes on in another session, whose page this is from then on.
        onResumed={(id, view) =>
          navigation.setParams({
            ...(isBorrowed(panel) ? { panel: sessionKey(id) } : { sessionId: id, panel: undefined }),
            version: undefined,
            view: view === 'terminal' ? view : undefined
          })
        }
      />
    )
  }
  return (
    <GoToContext value={goTo}>
      <Pager walk={now} onTurn={goTo} onRest={() => setWalk(settle)}>
        {page}
      </Pager>
    </GoToContext>
  )
}

/** What is on show where there is no page. */
const NOTHING = ''

/** The pages of `group`, or of the session `anchor` is in. */
function usePanels(host: HostRuntime, group: string | undefined, anchor: number | null): readonly Panel[] {
  const { list, crashed } = useStore(host.sessions)
  const kept = useStore(host.panels)
  const terminals = useStore(host.terminals).list
  const shares = useShares(host)
  const { artifacts } = useArtifactList(useHostArtifacts(host.id))
  // The last list it was in says who is over it once it has ended.
  const [known, setKnown] = useState(list)
  const isNewer = list !== known && list.some(({ id }) => id === anchor)
  if (isNewer) setKnown(list)
  const last = isNewer ? list : known
  return useMemo(() => {
    const seen = last.some(({ id }) => id === anchor) ? last : [...last, ...(crashed ?? []).filter(({ id }) => id === anchor)]
    const has = { list, known: seen, artifacts: artifacts ?? [], kept, terminals, linkTo: (address: string) => linkTo(shares, address) }
    if (group !== undefined) return groupPanels(has, group, anchor)
    return anchor === null ? [] : panelsOf(has, anchor)
  }, [list, last, crashed, artifacts, kept, terminals, shares, group, anchor])
}
