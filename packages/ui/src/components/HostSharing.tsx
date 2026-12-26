import { useState, type JSX } from 'react'
import { settingEntry, settingHint } from '@floti/core/types'
import { Row, Verdict } from './SettingsKit'
import { Switch } from './Switch'

/** Whether a host shares its sessions' web pages, as that host keeps it. */
export interface HostSharing {
  /** `sharePages`: the switch. */
  on: boolean
  /** Why it can share nothing, or null. */
  problem: string | null
  /** Changes that host's setting; resolves with why it refused, or null. */
  onChange: (on: boolean) => Promise<string | null>
}

const LABEL = settingEntry('sharePages').label

/** The switch that shares a host's sessions' web pages, and, while it is on, what is in its way. */
export function HostSharingSettings({ name, sharing }: { name: string; sharing: HostSharing }): JSX.Element {
  const [refused, setRefused] = useState<string | null>(null)
  return (
    <div data-settings-sharing={sharing.on ? 'on' : 'off'}>
      <Row label={LABEL} hint={settingHint('sharePages')}>
        <Switch on={sharing.on} onChange={(on) => void sharing.onChange(on).then(setRefused)} label={`${LABEL}, on ${name}`} />
      </Row>
      {sharing.on && sharing.problem !== null && (
        <div className="py-1.5">
          <Verdict tone="warn" text={sharing.problem} />
        </div>
      )}
      {refused !== null && (
        <p role="alert" className="py-1.5 text-secondary text-danger">
          The change was not saved: {refused}
        </p>
      )}
    </div>
  )
}
