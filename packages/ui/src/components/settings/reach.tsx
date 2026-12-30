import { useState, type JSX } from 'react'
import { REACH_SSH_PORT, type AppSettings } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { TextInput } from '../Field'
import { GlobeIcon, TerminalIcon, WarnIcon } from '../icons'
import { NumberField, Row, UnknownValue, useDraft } from '../SettingsKit'
import { Switch } from '../Switch'
import { hostOf, isUnknown, type SettingsPaneProps } from './data'
import { hintOf, labelOf, type SettingRow } from './rows'

type ReachSettings = Pick<AppSettings, 'reachAnywhere' | 'reachSshPort' | 'reachRelay'>

/** How a computer is reached from anywhere, as its host keeps it. */
export interface HostReach {
  /** `reachAnywhere`: the switch. */
  anywhere: boolean
  /** `reachSshPort`: where the way in ends on that computer. */
  sshPort: number
  /** `reachRelay`: a relay of the user's own, or empty for the public ones. */
  relay: string
  /** Whether the host is joined to its relay now. */
  joined: boolean
  /** Why it cannot be reached, or null. */
  problem: string | null
  /** Changes that host's settings; resolves with why it refused, or null. */
  onChange: (patch: Partial<ReachSettings>) => Promise<string | null>
  /** Gives the host another address; resolves with why it refused, or null. */
  onNewAddress: () => Promise<string | null>
}

/** A change a computer's host answers: why it refused the last one, and whether one is on its way. */
export function useAsk(): { refused: string | null; asking: boolean; ask: (change: Promise<string | null>) => void } {
  const [refused, setRefused] = useState<string | null>(null)
  const [asking, setAsking] = useState(false)
  const ask = (change: Promise<string | null>): void => {
    setAsking(true)
    void change.then((why) => {
      setRefused(why)
      setAsking(false)
    })
  }
  return { refused, asking, ask }
}

export function Refused({ why }: { why: string | null }): JSX.Element | null {
  return why === null ? null : (
    <p role="alert" data-settings-refused className="pb-1.5 text-secondary text-danger">
      Couldn’t save this change. {why}
    </p>
  )
}

export const REACH_ROWS: readonly SettingRow[] = [
  reachRow('reachAnywhere', ['Reach this computer from anywhere', 'remote access', 'any network'], GlobeIcon, 'Phones', AnywhereRow),
  reachRow('reachRelay', ['relay server', 'connection'], GlobeIcon, 'Connection', RelayRow),
  reachRow('reachSshPort', ['port', 'connection'], TerminalIcon, 'Connection', SshPortRow)
]

/** A row of how the picked computer is reached: Unknown while it is away, and none where its host does not say. */
function reachRow(key: keyof ReachSettings, names: readonly string[], icon: NonNullable<SettingRow['icon']>, group: string, Draw: (props: { reach: HostReach }) => JSX.Element): SettingRow {
  return {
    id: key,
    keys: [key],
    page: 'computers',
    group,
    label: labelOf(key),
    names,
    icon,
    draw: (data: SettingsPaneProps) =>
      isUnknown(data) ? (
        <Row label={labelOf(key)}>
          <UnknownValue />
        </Row>
      ) : data.reach == null ? null : (
        <Draw key={hostOf(data).id} reach={data.reach} />
      )
  }
}

function AnywhereRow({ reach }: { reach: HostReach }): JSX.Element {
  const { refused, ask } = useAsk()
  return (
    <>
      <Row label={labelOf('reachAnywhere')} hint={hintOf('reachAnywhere')}>
        <span data-settings-reach={reach.anywhere ? 'on' : 'off'} className="flex">
          <Switch on={reach.anywhere} onChange={(reachAnywhere) => ask(reach.onChange({ reachAnywhere }))} label={labelOf('reachAnywhere')} />
        </span>
      </Row>
      <Refused why={refused} />
    </>
  )
}

function SshPortRow({ reach }: { reach: HostReach }): JSX.Element {
  const { refused, ask } = useAsk()
  return (
    <>
      <Row label={labelOf('reachSshPort')} hint={hintOf('reachSshPort')}>
        <NumberField
          value={reach.sshPort}
          min={REACH_SSH_PORT.min}
          max={REACH_SSH_PORT.max}
          label={labelOf('reachSshPort')}
          onCommit={(reachSshPort) => ask(reach.onChange({ reachSshPort }))}
        />
      </Row>
      <Refused why={refused} />
    </>
  )
}

/** A relay's address, committed on blur or Enter. Empty is the public relays. */
function RelayRow({ reach }: { reach: HostReach }): JSX.Element {
  const { refused, ask } = useAsk()
  const [draft, setDraft, reset] = useDraft(reach.relay)
  const commit = (): void => {
    const next = draft.trim()
    if (next !== reach.relay) ask(reach.onChange({ reachRelay: next }))
  }
  return (
    <>
      <Row label={labelOf('reachRelay')} hint={hintOf('reachRelay')}>
        <TextInput
          mono
          spellCheck={false}
          aria-label={labelOf('reachRelay')}
          title="Custom relay URL (https://)"
          placeholder="Public relays"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          onBlur={commit}
          onKeyDown={(event) => {
            if (event.key === 'Enter') commit()
            if (event.key === 'Escape') reset()
          }}
          data-settings-reach-relay
          className="h-[30px] w-[220px] placeholder:font-sans"
        />
      </Row>
      <Refused why={refused} />
    </>
  )
}

/** Where the way in from anywhere stands, while it is on, and another address for it. */
export function RelayState({ reach }: { reach: HostReach }): JSX.Element {
  const { refused, asking, ask } = useAsk()
  const { problem, joined } = reach
  return (
    <>
      <div className="flex min-h-[38px] flex-wrap items-center gap-x-2">
        <span role="status" data-settings-reach-state className={cn('flex min-w-[180px] flex-1 items-center gap-2 text-body', problem === null ? 'text-fg-muted' : 'text-warn')}>
          {problem !== null && <WarnIcon width={14} height={14} className="shrink-0" />}
          {problem ?? (joined ? 'Relay connected' : 'Connecting…')}
        </span>
        <Button kind="quiet" className="-mr-2" data-settings-reach-new disabled={asking} onClick={() => ask(reach.onNewAddress())}>
          New address
        </Button>
      </div>
      <Refused why={refused} />
    </>
  )
}
