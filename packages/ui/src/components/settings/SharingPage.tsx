import { Fragment, type JSX } from 'react'
import { Group, Row, UnknownValue, Verdict } from '../SettingsKit'
import { Switch } from '../Switch'
import { hostOf, isUnknown, type SettingsPaneProps } from './data'
import { HostedPage } from './HostedPage'
import { Refused, useAsk } from './reach'
import { drawerOf, hintOf, labelOf, type SettingRow } from './rows'

/** Whether a computer shares its sessions' web pages, as its host keeps it. */
export interface HostSharing {
  /** `sharePages`: the switch. */
  on: boolean
  /** Why it can share nothing, or null. */
  problem: string | null
  /** Changes that host's setting; resolves with why it refused, or null. */
  onChange: (on: boolean) => Promise<string | null>
}

const LABEL = labelOf('sharePages')

export const SHARING_ROWS: readonly SettingRow[] = [
  {
    id: 'sharePages',
    keys: ['sharePages'],
    page: 'sharing',
    group: 'Web sharing',
    label: LABEL,
    names: ['Share web pages', 'Tailscale', 'links', 'public link'],
    draw: (data) =>
      isUnknown(data) ? (
        <Row label={LABEL} hint={hintOf('sharePages')}>
          <UnknownValue />
        </Row>
      ) : data.sharing == null ? null : (
        <SharingRow key={hostOf(data).id} sharing={data.sharing} />
      )
  }
]

/** Settings > Computers & phones > Web sharing: links to the web pages the picked computer's sessions serve. */
export function SharingPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const draw = drawerOf(SHARING_ROWS, data)
  return (
    <HostedPage data={data} section="sharing">
      <Group name="sharing" title="Web sharing" untitled>
        {SHARING_ROWS.map((row) => (
          <Fragment key={row.id}>{draw(row.id)}</Fragment>
        ))}
        {!isUnknown(data) && data.sharing == null && <p className="text-body text-fg-muted">Update the host to share web pages.</p>}
      </Group>
    </HostedPage>
  )
}

/** The switch, and while it is on, what is in its way. */
function SharingRow({ sharing }: { sharing: HostSharing }): JSX.Element {
  const { refused, ask } = useAsk()
  return (
    <>
      <Row label={LABEL} hint={hintOf('sharePages')}>
        <span data-settings-sharing={sharing.on ? 'on' : 'off'} className="flex">
          <Switch on={sharing.on} onChange={(on) => ask(sharing.onChange(on))} label={LABEL} />
        </span>
      </Row>
      {sharing.on && sharing.problem !== null && <Verdict tone="warn" text={sharing.problem} />}
      <Refused why={refused} />
    </>
  )
}
