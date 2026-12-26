import { useState } from 'react'
import { View } from 'react-native'
import { programName, programsIn } from '../../../core/src/terminals/title'
import { Button, Buttons } from '../components/Button'
import { Fact, Island } from '../components/Island'
import { MenuItem } from '../components/MenuItem'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHostState, useStore } from '../hosts'
import { listed } from '../launch/ending'
import { whyAway, whyFailed } from '../launch/reasons'
import { pagesOfClosed } from '../navigation/ended'
import type { PageProps } from '../navigation/types'
import type { Host, HostRuntime, HostState, HostTerminal } from '../runtime/types'
import { terminalName } from './name'
import { listedAs, standingOf } from './standing'

/** What can be done with a plain terminal, from its page or its row in the list. */
export function TerminalMenuSheet({ navigation, route }: PageProps<'TerminalMenu'>) {
  const { hostId, terminalId, startedAtMs } = route.params
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  const state = useHostState(runtime)
  // It stays while the sheet closes over a terminal that is gone.
  const [terminal] = useState(() => runtime && listedAs(runtime.terminals.get(), { id: terminalId, startedAtMs }))
  if (!runtime || !host || !state || !terminal) {
    return (
      <Sheet title="This terminal has closed">
        <Buttons>
          <Button label="Close" onPress={() => navigation.goBack()} />
        </Buttons>
      </Sheet>
    )
  }
  return (
    <Menu
      runtime={runtime}
      host={host}
      state={state}
      first={terminal}
      onCancel={() => navigation.goBack()}
      onClosed={() => {
        if (navigation.isFocused()) navigation.pop(pagesOfClosed(navigation.getState().routes, hostId, terminalId))
      }}
    />
  )
}

interface MenuProps {
  runtime: HostRuntime
  host: Host
  state: HostState
  /** The terminal as the sheet opened over it. */
  first: HostTerminal
  onCancel: () => void
  onClosed: () => void
}

function Menu({ runtime, host, state, first, onCancel, onClosed }: MenuProps) {
  const terminals = useStore(runtime.terminals)
  const which = { id: first.id, startedAtMs: first.startedAtMs }
  const terminal = listedAs(terminals, which) ?? first
  const standing = standingOf(state, terminals, { ...which, openedOn: null })
  const [asking, setAsking] = useState(false)
  const [closing, setClosing] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const programs = programsIn(terminal)
  const name = terminalName(terminal)
  const off = closing || standing !== 'open'
  const why = closing
    ? null
    : standing === 'closed'
      ? 'This terminal has closed.'
      : (whyAway(state, host) ?? (standing === 'away' ? 'Updating…' : refusal))
  const problem = why !== null && (
    <Text size="secondary" tone={standing === 'open' ? 'danger' : 'warn'} accessibilityLiveRegion="polite" selectable>
      {why}
    </Text>
  )
  const close = () => {
    setClosing(true)
    setRefusal(null)
    runtime.closeTerminal(terminal).then(onClosed, (error: unknown) => {
      setClosing(false)
      setRefusal(whyFailed(error, host))
    })
  }
  if (asking) {
    return (
      <Sheet title={`Close “${name}”?`}>
        <Text size="secondary" tone="fgMuted">
          {programs.length === 0 ? 'What runs in it ends.' : `${listed(programs)} will end.`}
        </Text>
        {problem}
        <Buttons>
          <Button kind="danger" label={closing ? 'Closing…' : 'Close terminal'} disabled={off} onPress={close} />
          <Button kind="quiet" label="Cancel" onPress={onCancel} />
        </Buttons>
      </Sheet>
    )
  }
  // A host that has not looked at what runs in it may be closing something.
  const runs = programs.length > 0 || terminal.running === null
  return (
    <Sheet title={name}>
      <Island>
        <Fact label="Host" value={host.name} />
        <Fact label="Folder" value={terminal.folder} />
        <Fact label="Shell" value={programName(terminal.shell)} />
      </Island>
      <View>
        <MenuItem icon="stop" label="Close terminal" tone="danger" off={off} onPress={runs ? () => setAsking(true) : close} />
        {problem}
      </View>
    </Sheet>
  )
}
