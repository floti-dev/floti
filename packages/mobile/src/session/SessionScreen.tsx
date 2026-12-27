import { useIsFocused } from '@react-navigation/native'
import { useCallback, useMemo, useState } from 'react'
import { useArtifactList, useHostArtifacts } from '../artifacts'
import { Empty } from '../components/Empty'
import { PageHeader } from '../components/PageHeader'
import { Past } from '../history/PastPage'
import { useHost, useHostDetails, useHostState, useStore } from '../hosts'
import { type PageProps, type RootParams, useAppNavigation } from '../navigation/types'
import type { Host, HostRuntime, HostState } from '../runtime/types'
import { ArtifactPage } from './ArtifactPage'
import { type GoTo, GoToContext } from './goTo'
import { Pager } from './Pager'
import { type Panel, panelsOf, sessionKey } from './panels'
import { type Kept, keptOf, SessionPage } from './SessionPage'
import { begin, follow, settle } from './walk'

/** One session with its child sessions, its commands and what they made, each a page. */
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
  if (past) {
    return (
      <Past
        key={`${hostId}/${past.conversationId}`}
        runtime={runtime}
        host={host}
        state={state}
        past={past}
        onResumed={(sessionId) => navigation.setParams({ sessionId, past: undefined })}
      />
    )
  }
  return <Pages key={hostId} runtime={runtime} host={host} state={state} asked={route.params} />
}

interface PagesProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  /** Which page is on show: `panel`, or the session itself. Another each time something goes to one. */
  asked: RootParams['Session']
}

function Pages({ runtime, host, state, asked }: PagesProps) {
  const { sessionId, version } = asked
  const navigation = useAppNavigation()
  // A page over this one leaves it mounted.
  const focused = useIsFocused()
  const panels = usePanels(runtime, sessionId)
  const keys = panels.map(({ key }) => key)
  const wanted = asked.panel ?? sessionKey(sessionId)
  // One that has gone leaves its session on show.
  const on = keys.includes(wanted) ? wanted : sessionKey(sessionId)
  const [walk, setWalk] = useState(() => begin(keys, on))
  const now = follow(walk, keys, on)
  if (now !== walk) setWalk(now)
  /** What each page is left at, for as long as the session is open. */
  const [kept] = useState(() => new Map<string, Kept>())

  const goTo = useCallback<GoTo>(
    (key, version) => {
      const panel = panels.find((each) => each.key === key)
      if (!panel) return false
      navigation.setParams(
        panel.kind === 'session'
          ? { sessionId: panel.id, panel: undefined, version: undefined, view: undefined }
          : // One of an older version is opened as such, and otherwise the newest is followed.
            { panel: key, version: version === panel.artifact.version ? undefined : version, view: undefined }
      )
      return true
    },
    [navigation, panels]
  )
  const page = (key: string) => {
    const panel = panels.find((each) => each.key === key)
    // It went while the row still moves away from it.
    if (!panel) return null
    const of = { runtime, host, state, panel, panels, goTo, showing: focused && key === now.on }
    if (panel.kind === 'artifact') return <ArtifactPage {...of} panel={panel} sessionId={sessionId} version={key === on ? version : undefined} />
    return (
      <SessionPage
        {...of}
        panel={panel}
        asked={panel.id === sessionId ? asked : null}
        kept={keptOf(kept, runtime, panel.id)}
        // The conversation goes on in another session, whose page this is from then on.
        onResumed={(id, view) =>
          navigation.setParams({ sessionId: id, panel: undefined, version: undefined, view: view === 'terminal' ? view : undefined })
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

/** The pages of the session `anchor` is in. */
function usePanels(host: HostRuntime, anchor: number): readonly Panel[] {
  const { list, crashed } = useStore(host.sessions)
  const { artifacts } = useArtifactList(useHostArtifacts(host.id))
  // The last list it was in says who is over it once it has ended.
  const [known, setKnown] = useState(list)
  const isNewer = list !== known && list.some(({ id }) => id === anchor)
  if (isNewer) setKnown(list)
  const last = isNewer ? list : known
  return useMemo(() => {
    const seen = last.some(({ id }) => id === anchor) ? last : [...last, ...(crashed ?? []).filter(({ id }) => id === anchor)]
    return panelsOf({ list, known: seen, artifacts: artifacts ?? [], anchor })
  }, [list, last, crashed, artifacts, anchor])
}
