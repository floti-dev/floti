import { useIsFocused } from '@react-navigation/native'
import { useEffect, useState } from 'react'
import { Empty } from '../components/Empty'
import { IconButton } from '../components/IconButton'
import { PageHeader } from '../components/PageHeader'
import { ReportedPlace } from '../components/ReportedPlace'
import { useHost, useHostDetails, useHostState, useStore } from '../hosts'
import { folderName } from '../hosts/home'
import { type PageProps, type RootParams, useAppNavigation } from '../navigation/types'
import { Links } from '../pages'
import type { Host, HostRuntime, HostState } from '../runtime/types'
import { Away } from '../session/Away'
import { Pinned } from '../session/Pager'
import type { Strip } from '../session/Strip'
import { screenSince, useAwaySince, useLatest } from '../session/since'
import { forgetTerminal } from '../session/terminal/live'
import type { Held } from '../session/terminal/size'
import { Terminal } from '../session/terminal/Terminal'
import { makeStyles } from '../theme'
import { terminalName } from './name'
import { reportedIn } from './reported'
import { listedAs, standingOf } from './standing'

/** One plain terminal of a computer. */
export function TerminalScreen({ route }: PageProps<'Terminal'>) {
  const { hostId, terminalId, startedAtMs } = route.params
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  const state = useHostState(runtime)
  if (!runtime || !host || !state) {
    return (
      <>
        <PageHeader title="Terminal" />
        <Empty title="This computer was removed" />
      </>
    )
  }
  const key = `${hostId}/${terminalId}/${startedAtMs}`
  return <PlainTerminal key={key} runtime={runtime} host={host} state={state} asked={route.params} />
}

interface PlainTerminalProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  asked: RootParams['Terminal']
  /** The strip of the session it is a page of. */
  strip?: Strip | null
  /** Whether it is the page on show. */
  showing?: boolean
}

/** A plain terminal's page, by itself or among a session's. */
export function PlainTerminal({ runtime, host, state, asked: { terminalId: id, startedAtMs: asked }, strip = null, showing = true }: PlainTerminalProps) {
  const terminals = useStore(runtime.terminals)
  const [startedAtMs, setStartedAtMs] = useState(asked)
  const [openedOn] = useState(() => (asked === undefined && state.state === 'online' ? state.welcome : null))
  const which = { id, startedAtMs, openedOn }
  const standing = standingOf(state, terminals, which)
  const now = standing === 'open' || startedAtMs !== undefined ? listedAs(terminals, which) : null
  if (startedAtMs === undefined && now) setStartedAtMs(now.startedAtMs)
  const terminal = useLatest(now)
  useState(() => takeNumber(runtime, id, asked))
  useEffect(() => {
    if (startedAtMs !== undefined) numbers.get(runtime)?.set(id, startedAtMs)
  }, [runtime, id, startedAtMs])
  // Held by which it is, and not by what is said of it, which the runtime keeps up.
  const known = terminal !== null
  useEffect(() => {
    const held = known ? listedAs(runtime.terminals.get(), { id, startedAtMs }) : null
    return held ? runtime.holdTerminal(held) : undefined
  }, [runtime, id, startedAtMs, known])

  const styles = useStyles()
  const focused = useIsFocused()
  const awaySince = useAwaySince(state)
  const [screen, setScreen] = useState<Held | null>(null)
  const live = standing === 'open' || standing === 'opening'
  const reported = now && standing === 'open' ? reportedIn(now) : null
  const place = [terminal && folderName(terminal.folder), host.name].filter(Boolean).join(' · ')
  return (
    <>
      <Pinned style={styles.head}>
      <PageHeader
        title={terminal ? terminalName(terminal) : 'Terminal'}
        detail={
          reported ? (
            <ReportedPlace state={reported.state} says={reported.says}>
              {place}
            </ReportedPlace>
          ) : (
            place
          )
        }
      >
        {terminal && standing !== 'closed' && <MenuButton hostId={host.id} terminalId={id} startedAtMs={terminal.startedAtMs} />}
      </PageHeader>
      </Pinned>
      {state.state !== 'online' && (
        <Away host={host} state={state} asOf={screenSince(screen, awaySince)} onRetry={() => runtime.retry()} />
      )}
      <Links host={runtime} sessionId={null}>
        <Terminal
          host={runtime}
          terminal={{ kind: 'plain', id }}
          live={live}
          gone={standing === 'closed'}
          // Its number may be another terminal's until the host has said that it is not.
          showing={live && focused && showing}
          strip={strip}
          messageBox={null}
          onHeld={setScreen}
        />
      </Links>
    </>
  )
}

function MenuButton(which: RootParams['TerminalMenu']) {
  const navigation = useAppNavigation()
  return <IconButton icon="more" label="Terminal menu" onPress={() => navigation.navigate('TerminalMenu', which)} />
}

// The line between two pages ends under it.
const useStyles = makeStyles(({ colors }) => ({ head: { backgroundColor: colors.bg } }))

/** When the terminal last shown under each number of a host started. */
const numbers = new WeakMap<HostRuntime, Map<number, number | null>>()

/** Lets go what is kept of another terminal that had this one's number. */
function takeNumber(runtime: HostRuntime, id: number, startedAtMs: number | null | undefined): void {
  const shown = numbers.get(runtime) ?? new Map<number, number | null>()
  numbers.set(runtime, shown)
  if (!shown.has(id) || shown.get(id) === startedAtMs) return
  shown.delete(id)
  forgetTerminal(runtime, { kind: 'plain', id })
}
