import { useState, type JSX, type ReactNode } from 'react'
import { Chip } from './Chip'
import { Action, Divider, Group } from './SettingsKit'

/**
 * Settings > Devices: each host this window is connected to now, This PC
 * first, under its name, with the devices attached to it now: each one's
 * name, key fingerprint, whether it is on that host's computer or another,
 * and since when. The list is the host's own, live: a device appears when it
 * attaches and goes when its last connection there closes, and a device with
 * several connections is one row.
 *
 * Whatever reaches a host's socket through the user's own login and
 * completes the handshake is served in full: the login is the access.
 * Disconnect beside a device closes every one of its
 * connections to that host at once and ends none of its sessions; keeping a
 * lost device out for good is the user's login's job (its SSH key). This
 * device's own row is marked and has no Disconnect.
 *
 * A phone added by a code is let in by the host itself, so it stays on the list
 * while it is away, with when it was last there, and has Remove. Add a phone
 * opens the code's dialog, on a host that knows such phones.
 */

/** A device attached to a host now. */
export interface SettingsAttachedDevice {
  fingerprint: string
  name: string
  /** Whether it is connected from another computer than the host's. */
  away: boolean
  /** When its first open connection there was welcomed, as RFC 3339 text. */
  since: string
}

/** A phone a host lets in because it was added by a code. */
export interface SettingsPhone {
  /** Its fingerprint, the one it is attached under while it is connected. */
  id: string
  name: string
  /** When it was last connected, as RFC 3339 text. */
  lastSeen: string
}

/** One host as Settings > Devices draws it. */
export interface SettingsDevicesHost {
  id: string
  name: string
  /** Whether the host runs on this computer: This PC's. */
  thisComputer: boolean
  /** This device's fingerprint there, from the host's welcome; its row is marked. */
  thisDevice: string | null
  /** Who is attached now; null until the host has said. */
  attached: readonly SettingsAttachedDevice[] | null
  /** The phones added there by a code; null on a host that knows none, or has not said. */
  phones: readonly SettingsPhone[] | null
  /** Why who is attached cannot be shown. */
  error: string | null
}

export interface DevicesSettingsProps {
  /** Each host connected now, This PC first. */
  hosts: readonly SettingsDevicesHost[]
  /** Closes every connection of `device` to host `host`; answers the sentence to show when it could not. */
  onDisconnect: (host: string, device: SettingsAttachedDevice) => Promise<string | null>
  /** Takes the phone `id` off host `host`'s list; answers the sentence to show when it could not. */
  onRemovePhone: (host: string, id: string) => Promise<string | null>
  /** The dialog that adds a phone to host `host`, mounted while it is open. */
  renderAddPhone: (host: string, onClose: () => void) => ReactNode
}

type HostActions = Omit<DevicesSettingsProps, 'hosts'>

/** A moment as this computer writes dates, to the minute. */
function when(text: string): string {
  const date = new Date(text)
  if (Number.isNaN(date.getTime())) return text
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short'
  }).format(date)
}

/** Where a device is, from the host's side. */
function whereFrom(away: boolean, host: SettingsDevicesHost): string {
  if (away) return 'From another computer'
  return host.thisComputer ? 'On this PC' : 'On the host’s computer'
}

export function DevicesSettings({ hosts, ...actions }: DevicesSettingsProps): JSX.Element {
  return (
    <Group name="devices" title="Devices">
      {hosts.length === 0 && (
        <p data-settings-devices-none className="py-1.5 text-[12px] text-fg-muted">
          No host is connected.
        </p>
      )}
      {hosts.map((host, index) => (
        <div key={host.id}>
          {index > 0 && <Divider />}
          <HostDevices host={host} {...actions} />
        </div>
      ))}
    </Group>
  )
}

function HostDevices({
  host,
  onDisconnect,
  onRemovePhone,
  renderAddPhone
}: { host: SettingsDevicesHost } & HostActions): JSX.Element {
  const [adding, setAdding] = useState(false)
  const phones = host.phones ?? []
  const attached = host.attached ?? []
  const away = phones.filter((phone) => !attached.some((device) => device.fingerprint === phone.id))
  const remove = (id: string) => () => onRemovePhone(host.id, id)
  return (
    <section data-settings-devices-host={host.id} aria-label={host.name} className="py-2">
      <div className="flex min-w-0 items-center justify-between gap-2.5">
        <h3 className="min-w-0 truncate font-mono text-[12.5px] text-fg">{host.name}</h3>
        {host.phones !== null && (
          <Action data-settings-add-phone={host.id} onClick={() => setAdding(true)}>
            Add a phone
          </Action>
        )}
      </div>
      {adding && renderAddPhone(host.id, () => setAdding(false))}
      {host.error !== null ? (
        <p data-settings-devices-error className="mt-1 text-[12px] text-fg-muted">
          {host.error}
        </p>
      ) : host.attached === null ? (
        <p className="mt-1 text-[12px] text-fg-muted">Looking…</p>
      ) : (
        <ul data-settings-attached-list={host.id} className="mt-1 flex flex-col">
          {attached.map((device) => {
            const mine = device.fingerprint === host.thisDevice
            return (
              <DeviceRow
                key={device.fingerprint}
                name={device.name}
                fingerprint={device.fingerprint}
                mine={mine}
                since={`Since ${when(device.since)}`}
                where={whereFrom(device.away, host)}
                onDisconnect={mine ? null : () => onDisconnect(host.id, device)}
                onRemove={phones.some((phone) => phone.id === device.fingerprint) ? remove(device.fingerprint) : null}
              />
            )
          })}
          {away.map((phone) => (
            <DeviceRow
              key={phone.id}
              name={phone.name}
              fingerprint={phone.id}
              mine={false}
              since={`Last seen ${when(phone.lastSeen)}`}
              where={null}
              onDisconnect={null}
              onRemove={remove(phone.id)}
            />
          ))}
        </ul>
      )}
    </section>
  )
}

/** A device attached now, or a phone that was added and is away. */
function DeviceRow({
  name,
  fingerprint,
  mine,
  since,
  where,
  onDisconnect,
  onRemove
}: {
  name: string
  fingerprint: string
  mine: boolean
  since: string
  where: string | null
  /** Null for this device's own row, and for a phone that is away. */
  onDisconnect: (() => Promise<string | null>) | null
  /** Null for a device that was not added by a code. */
  onRemove: (() => Promise<string | null>) | null
}): JSX.Element {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const run = (action: () => Promise<string | null>) => (): void => {
    setBusy(true)
    setError(null)
    void action().then((problem) => {
      setBusy(false)
      setError(problem)
    })
  }
  return (
    <li
      data-settings-attached={fingerprint}
      data-settings-attached-mine={mine ? 'true' : undefined}
      aria-label={name}
      className="py-1.5"
    >
      <div className="flex min-w-0 items-center gap-2.5">
        <span className="min-w-0 truncate text-[12.5px] text-fg">{name}</span>
        {mine && <Chip tone="accent">This device</Chip>}
        <span className="flex-1" />
        <span data-settings-attached-since className="text-[11.5px] text-fg-subtle">
          {since}
        </span>
        {onDisconnect !== null && (
          <Action data-settings-attached-disconnect={fingerprint} disabled={busy} onClick={run(onDisconnect)}>
            Disconnect
          </Action>
        )}
        {onRemove !== null && (
          <Action data-settings-phone-remove={fingerprint} disabled={busy} onClick={run(onRemove)}>
            Remove
          </Action>
        )}
      </div>
      <p className="mt-0.5 flex min-w-0 flex-wrap items-center gap-x-2 text-[11px] text-fg-subtle">
        {where !== null && <span data-settings-attached-where>{where}</span>}
        <span data-settings-attached-fingerprint className="font-mono select-text">
          {fingerprint}
        </span>
      </p>
      {error !== null && (
        <p role="alert" data-settings-attached-error className="mt-1 text-[12px] text-danger">
          {error}
        </p>
      )}
    </li>
  )
}
