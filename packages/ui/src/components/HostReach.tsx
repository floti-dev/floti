import { useState, type JSX } from 'react'
import { REACH_SSH_PORT, settingEntry, settingHint, type AppSettings } from '@floti/core/types'
import { Checkbox } from './Checkbox'
import { Action, NumberField, Row, useDraft, Verdict } from './SettingsKit'

type ReachSettings = Pick<AppSettings, 'reachAnywhere' | 'reachSshPort' | 'reachRelay'>

/** How a host's computer is reached from anywhere, as that host keeps it. */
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

const labelOf = (key: keyof ReachSettings): string => settingEntry(key).label

/**
 * The switch that lets a phone reach a host's computer from anywhere, and,
 * while it is on, how that stands, a new address, and where the way in ends
 * and through which relay it goes.
 */
export function HostReachSettings({ name, reach }: { name: string; reach: HostReach }): JSX.Element {
  const [refused, setRefused] = useState<string | null>(null)
  const [asking, setAsking] = useState(false)
  const ask = (change: Promise<string | null>): void => {
    setAsking(true)
    void change.then((why) => {
      setRefused(why)
      setAsking(false)
    })
  }
  const write = (patch: Partial<ReachSettings>): void => ask(reach.onChange(patch))
  return (
    <div data-settings-reach={reach.anywhere ? 'on' : 'off'} className="mt-1">
      <Row label={labelOf('reachAnywhere')} hint={settingHint('reachAnywhere')}>
        <Checkbox
          checked={reach.anywhere}
          onChange={() => write({ reachAnywhere: !reach.anywhere })}
          label={`${labelOf('reachAnywhere')}, on ${name}`}
        />
      </Row>
      {reach.anywhere && (
        <>
          <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-1.5">
            <div className="min-w-[220px] flex-1">
              <Verdict
                tone={reach.problem !== null ? 'warn' : reach.joined ? 'ok' : 'todo'}
                text={reach.problem ?? (reach.joined ? 'Connected to a relay' : 'Connecting to a relay…')}
              />
              <p className="mt-1 text-[11px] leading-[1.5] text-fg-subtle">
                A connected phone gets the address by itself. A new address ends the old one for every phone.
              </p>
            </div>
            <Action data-settings-reach-new disabled={asking} onClick={() => ask(reach.onNewAddress())}>
              New address
            </Action>
          </div>
          <Row label={labelOf('reachRelay')} hint={settingHint('reachRelay')}>
            <RelayField
              value={reach.relay}
              label={`${labelOf('reachRelay')}, on ${name}`}
              onCommit={(reachRelay) => write({ reachRelay })}
            />
          </Row>
          <Row label={labelOf('reachSshPort')} hint={settingHint('reachSshPort')}>
            <NumberField
              value={reach.sshPort}
              min={REACH_SSH_PORT.min}
              max={REACH_SSH_PORT.max}
              label={`${labelOf('reachSshPort')}, on ${name}`}
              onCommit={(reachSshPort) => write({ reachSshPort })}
            />
          </Row>
        </>
      )}
      {refused !== null && (
        <p role="alert" data-settings-reach-refused className="py-1.5 text-[11.5px] leading-[1.5] text-danger">
          The change was not kept: {refused}
        </p>
      )}
    </div>
  )
}

/** A relay's address, committed on blur or Enter. Empty is the public relays. */
function RelayField({
  value,
  label,
  onCommit
}: {
  value: string
  label: string
  onCommit: (value: string) => void
}): JSX.Element {
  const [draft, setDraft, reset] = useDraft(value)
  const commit = (): void => {
    const next = draft.trim()
    if (next !== value) onCommit(next)
  }
  return (
    <input
      type="text"
      spellCheck={false}
      aria-label={label}
      placeholder="Public relays"
      value={draft}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit()
        if (event.key === 'Escape') reset()
      }}
      data-settings-reach-relay
      className="h-[30px] w-[220px] rounded-well border border-border bg-surface-sunken px-2.5 font-mono text-[11.5px] text-fg select-text placeholder:text-fg-subtle focus:border-accent focus:outline-none"
    />
  )
}
