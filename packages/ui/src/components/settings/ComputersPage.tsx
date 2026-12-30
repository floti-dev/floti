import { useEffect, useEffectEvent, useState, type JSX, type ReactNode } from 'react'
import { describeHostSystem, LOCAL_HOST_KEY, LOCAL_HOST_LABEL, describeTransport, type RemoteHostConnection } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { useCopyFeedback, copyPathLabel } from '../../lib/copyFeedback'
import { hostOs } from '../../lib/platform'
import { formatWhen } from '../../lib/time'
import { Button } from '../Button'
import { Facts } from '../Facts'
import { CopyIcon, MonitorIcon, PhoneIcon, PlusIcon, ShareIcon, StopIcon } from '../icons'
import type { MenuEntry } from '../Menu'
import { MoreButton } from '../MoreButton'
import { Fact, Group, Marked, Row, RowPlace, SettingsPage, UnknownValue, useArrival } from '../SettingsKit'
import { hostOf, isUnknown, type SettingsPaneProps } from './data'
import type { DevicesSettingsProps, SettingsAttachedDevice, SettingsDevicesHost, SettingsPhone } from './devices'
import { ConnectionDetail, useInstallFlow, type SettingsHost } from './HostInstall'
import { REACH_ROWS, RelayState } from './reach'
import { drawerOf, type SettingRow } from './rows'

type Tone = 'ok' | 'warn' | 'danger' | 'none'

const CONNECTION: Record<RemoteHostConnection['state'], { tone: Tone; label: string }> = {
  connected: { tone: 'ok', label: 'Connected' },
  retrying: { tone: 'warn', label: 'Reconnecting…' },
  keyChanged: { tone: 'danger', label: 'Key changed' },
  failed: { tone: 'danger', label: 'Can’t connect' },
  missing: { tone: 'warn', label: 'Host missing' },
  tooOld: { tone: 'warn', label: 'Host needs an update' },
  newer: { tone: 'warn', label: 'Desktop app needs an update' },
  startsAtSignIn: { tone: 'none', label: 'Starts at next sign-in' }
}
const UPDATE_AVAILABLE = { tone: 'warn', label: 'Update available' } as const

const OS_NAMES = { win32: 'Windows', darwin: 'macOS', linux: 'Linux' }

/**
 * Settings > Computers & phones: this PC and the other computers this device
 * reaches, each with where its link stands, and the picked one's phones, the
 * other devices on it, its way in from any network, and its web sharing.
 * Picking a row picks the computer for every page.
 *
 * The user's login is the access: adding a computer is connecting to it
 * through that login, and its first connection pins the key it proves. One
 * that later proves another key says so until it is removed and added again.
 * Removing one forgets it on this device and ends nothing on it.
 *
 * One whose floti is too old or missing offers to update or install it, and so
 * does a connected one older than this desktop's. `floti update` there runs at
 * once; an install says first what it does and how many sessions it ends, and
 * is done only after a yes. A link that cannot connect says why, with the last
 * line written there, unedited. This PC's host is stopped or restarted only
 * once the user has agreed to what that ends.
 *
 * Who is attached is the host's own list, live. A phone added by a code stays
 * on it while it is away, until it is removed. Disconnecting a device closes
 * its connections and ends none of its sessions.
 */
export function ComputersPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { hosts, reach } = data
  const host = hostOf(data)
  const unknown = isUnknown(data)
  const draw = drawerOf([...REACH_ROWS, SHARING_ROW], data)
  const name = <Name name={host.name} remote={host.remote} />
  const relay = draw('reachRelay')
  return (
    <SettingsPage
      section="computers"
      aside={
        <AddComputer kind="main" data={data} />
      }
    >
      <Group name="computers" title="Computers" untitled>
        <ul className="m-0 list-none p-0">
          <ThisPcRow data={data} picked={!host.remote} />
          {hosts.map((entry) => (
            <ComputerRow key={entry.host.id} data={data} entry={entry} picked={host.id === entry.host.id} />
          ))}
        </ul>
        {hosts.length === 0 && (
          <p data-settings-hosts-empty className="text-secondary text-fg-muted">
            Add a computer to run sessions there.
          </p>
        )}
      </Group>
      <Reached key={host.id} data={data} name={name} />
      <Group name="access" title="Access" untitled>
        {draw('reachAnywhere')}
        {draw('sharing')}
      </Group>
      {relay !== null && (
        <Group name="connection" title="Connection">
          {!unknown && reach != null && reach.anywhere && <RelayState key={host.id} reach={reach} />}
          {relay}
          {draw('reachSshPort')}
        </Group>
      )}
    </SettingsPage>
  )
}

const AddComputer = ({ kind, data }: { kind?: 'main'; data: SettingsPaneProps }): JSX.Element => (
  <Button kind={kind} data-settings-add-host icon={<PlusIcon width={14} height={14} />} onClick={data.onAddHost}>
    Add computer
  </Button>
)

const SHARING_ROW: SettingRow = {
  id: 'sharing',
  keys: [],
  page: 'computers',
  group: 'Access',
  label: 'Web sharing',
  names: ['Share web pages', 'links'],
  icon: ShareIcon,
  opens: 'sharing',
  draw: (data) => {
    const { sharing, onShowSection } = data
    const { name, remote } = hostOf(data)
    return (
      <Row
        label={
          <>
            <Marked text="Web sharing on" /> <Name name={name} remote={remote} />
          </>
        }
      >
        {isUnknown(data) ? (
          <UnknownValue />
        ) : (
          <span data-settings-sharing-state className="text-body text-fg-muted">
            {sharing == null ? 'Unavailable' : sharing.on ? 'On' : 'Off'}
          </span>
        )}
        <Button
          kind="quiet"
          className="-mr-2"
          aria-label="Manage web sharing"
          data-settings-open="sharing"
          icon={<ShareIcon width={14} height={14} />}
          onClick={() => onShowSection?.('sharing')}
        >
          Manage
        </Button>
      </Row>
    )
  }
}

/** Its host as the devices' lists have it; undefined while it cannot be read. */
const devicesOf = (data: SettingsPaneProps): SettingsDevicesHost | undefined =>
  isUnknown(data) ? undefined : data.devices.hosts.find(({ id }) => id === hostOf(data).id)

/** The page's rows, which are there by what there is: its computers, the picked one's phones and devices, and what can be done. */
export function computerRows(data: SettingsPaneProps): SettingRow[] {
  const picked = hostOf(data)
  const host = devicesOf(data)
  const attached = host?.attached ?? []
  const phones = host?.phones ?? []
  const row = (id: string, label: string, more: Partial<SettingRow>): SettingRow => ({ id, label, keys: [], page: 'computers', group: 'Computers', ...more })
  const list = (drawn: JSX.Element): JSX.Element => <ul className="m-0 list-none p-0">{drawn}</ul>
  const known = host !== undefined && host.error === null && host.attached !== null
  const arePhonesKnown = known && host.phones !== null
  return [
    row(`computer:${LOCAL_HOST_KEY}`, LOCAL_HOST_LABEL, {
      names: ['computer', 'host log'],
      isOfPicked: false,
      draw: () => list(<ThisPcRow data={data} picked={!picked.remote} />)
    }),
    ...data.hosts.map((entry) =>
      row(`computer:${entry.host.id}`, entry.host.name, {
        names: ['computer', 'reconnect', 'remove computer', 'update host'],
        isOfPicked: false,
        draw: () => list(<ComputerRow data={data} entry={entry} picked={picked.id === entry.host.id} />)
      })
    ),
    row('addComputer', 'Add computer', {
      names: ['Add a host', 'connect', 'SSH', 'WSL'],
      icon: PlusIcon,
      draw: () => (
        <Row label="Add computer">
          <AddComputer data={data} />
        </Row>
      )
    }),
    row('stopHost', 'Stop host', {
      names: ['shut down', 'quit'],
      icon: StopIcon,
      place: `computer:${LOCAL_HOST_KEY}`,
      draw: () => (
        <Row label="Stop host">
          <Button data-settings-stop-host onClick={data.onStopHost}>
            Stop host
          </Button>
        </Row>
      )
    }),
    row('phones', `Phones on ${picked.name}`, {
      names: ['devices'],
      icon: PhoneIcon,
      value: () =>
        !arePhonesKnown ? null : phones.length === 0 ? 'No phones' : `${String(phones.filter(({ id }) => attached.some((device) => device.fingerprint === id)).length)} connected`
    }),
    ...(host !== undefined && host.phones !== null
      ? [
          row('addPhone', 'Add phone', {
            names: ['pair', 'code'],
            icon: PlusIcon,
            place: 'phones',
            draw: () => (
              <Row label="Add phone">
                <AddPhoneButton host={host} actions={data.devices} />
              </Row>
            )
          })
        ]
      : []),
    ...(host === undefined || !known
      ? []
      : [
          ...phones.map((phone) =>
            row(`device:${phone.id}`, phone.name, {
              names: ['phone', 'device', 'remove phone', 'disconnect'],
              place: 'phones',
              draw: () =>
                list(<DeviceRow host={host} phone={phone} device={attached.find((device) => device.fingerprint === phone.id)} actions={data.devices} />)
            })
          ),
          ...attached
            .filter((device) => device.fingerprint !== host.thisDevice && !phones.some((phone) => phone.id === device.fingerprint))
            .map((device) =>
              row(`device:${device.fingerprint}`, device.name, {
                names: ['device', 'disconnect'],
                place: 'phones',
                draw: () => list(<DeviceRow host={host} device={device} actions={data.devices} />)
              })
            )
        ]),
    ...REACH_ROWS,
    SHARING_ROW
  ]
}

/** Adds a phone to `host`, in its dialog. */
function AddPhoneButton({ host, actions, className }: { host: SettingsDevicesHost; actions: DevicesSettingsProps; className?: string }): JSX.Element {
  const [adding, setAdding] = useState(false)
  return (
    <>
      <Button kind="quiet" className={className} data-settings-add-phone={host.id} icon={<PlusIcon width={14} height={14} />} onClick={() => setAdding(true)}>
        Add phone
      </Button>
      {adding && actions.renderAddPhone(host.id, () => setAdding(false))}
    </>
  )
}

/** A computer's name: another's is machine data. */
const Name = ({ name, remote }: { name: string; remote: boolean }): JSX.Element => (
  <span className={cn(remote && 'font-mono text-code font-normal')}>{name}</span>
)

/** One row of the page's lists: what it is, its name, where it stands, a fact at the right and its menu. */
function ThingRow({
  icon,
  name,
  mono = false,
  state,
  fact,
  picked,
  onPick,
  menu,
  place,
  children,
  ...rest
}: {
  icon: ReactNode
  name: string
  mono?: boolean | undefined
  state: { tone: Tone; label: string } | null
  fact?: string | undefined
  /** For a row that can be picked. */
  picked?: boolean | undefined
  onPick?: (() => void) | undefined
  menu?: { entries: readonly MenuEntry[]; disabled?: boolean | undefined; onSelect: (id: string) => void } | undefined
  /** Its id as a setting's place on the page. */
  place?: string | undefined
  /** What is said under it. */
  children?: ReactNode
} & Record<`data-${string}`, string | undefined>): JSX.Element {
  const line = (
    <>
      <span className="flex w-[17px] shrink-0 justify-center text-fg">{icon}</span>
      <span title={name} className={cn('w-[130px] shrink-0 truncate text-fg', mono ? 'font-mono text-code' : 'text-body')}>
        <Marked text={name} />
      </span>
      {state !== null && (
        <span data-settings-state={state.tone} className="flex min-w-0 items-center gap-2 text-body text-fg-muted">
          {state.tone !== 'none' && (
            <span
              aria-hidden
              className={cn(
                'size-[9px] shrink-0 rounded-full border-[1.6px]',
                state.tone === 'ok' ? 'border-success' : state.tone === 'warn' ? 'border-warn' : 'border-danger'
              )}
            />
          )}
          <span className="truncate">{state.label}</span>
        </span>
      )}
      <span className="flex-1" />
      {fact !== undefined && <span className="hidden shrink-0 text-body text-fg-muted @[520px]:inline">{fact}</span>}
    </>
  )
  const row = 'flex h-10 min-w-0 flex-1 items-center gap-2.5 text-left'
  return (
    <li
      ref={useArrival<HTMLLIElement>(place)}
      tabIndex={-1}
      {...rest}
      aria-label={name}
      className={cn('-mx-2.5 rounded-raised px-2.5 transition-colors focus:bg-chosen focus:outline-none', picked === true ? 'bg-chosen' : onPick !== undefined && 'hover:bg-fill-faint')}
    >
      <div className="flex items-center gap-2.5">
        {onPick === undefined ? (
          <div className={row}>{line}</div>
        ) : (
          <button type="button" aria-pressed={picked} onClick={onPick} className={row}>
            {line}
          </button>
        )}
        {menu !== undefined && <MoreButton label={`More for ${name}`} data-settings-more="" entries={menu.entries} disabled={menu.disabled} onSelect={menu.onSelect} />}
      </div>
      {children}
    </li>
  )
}

/** What is said under a row, in line with its name. */
const Under = ({ children }: { children: ReactNode }): JSX.Element => <div className="pb-2.5 pl-[27px]">{children}</div>

const item = (id: string, label: string): MenuEntry => ({ kind: 'item', id, label })

function ThisPcRow({ data, picked }: { data: SettingsPaneProps; picked: boolean }): JSX.Element {
  const { localHost = null, localAway = false, hostLogFile, onStopHost, onPickHost, onCopy } = data
  const [details, setDetails] = useState(false)
  const [copied, copy] = useCopyFeedback(() => onCopy(hostLogFile ?? ''))
  const older = localHost?.versions.older ?? null
  const state = older === 'host' ? UPDATE_AVAILABLE : older === 'desktop' ? CONNECTION.newer : localAway ? CONNECTION.failed : CONNECTION.connected
  return (
    <ThingRow
      data-settings-host={LOCAL_HOST_KEY}
      place={`computer:${LOCAL_HOST_KEY}`}
      data-settings-local-host={older ?? undefined}
      icon={<MonitorIcon width={17} height={17} />}
      name={LOCAL_HOST_LABEL}
      state={state}
      fact={OS_NAMES[hostOs()]}
      picked={picked}
      onPick={() => onPickHost(LOCAL_HOST_KEY)}
      menu={{
        entries: [
          item('details', details ? 'Hide details' : 'Details'),
          { kind: 'separator', id: 'line' },
          item('stop', 'Stop host')
        ],
        onSelect: (id) => (id === 'stop' ? onStopHost() : setDetails((open) => !open))
      }}
    >
      {localHost !== null && (
        <Under>
          <span data-settings-local-host-versions className="text-secondary text-fg-muted">
            <Facts facts={[`Desktop ${localHost.versions.desktop}`, `Host ${localHost.versions.host}`]} />
          </span>
          {older === 'host' && (
            <Button className="mt-2" data-settings-local-host-restart onClick={localHost.onRestart}>
              Restart host to update
            </Button>
          )}
        </Under>
      )}
      {details && (
        <Under>
          <dl>
            <Fact label="Log file">
              <span className="flex min-w-0 items-center gap-2">
                <span data-settings-host-log title={hostLogFile ?? undefined} className="truncate">
                  {hostLogFile ?? 'Unavailable'}
                </span>
                {hostLogFile !== null && (
                  <Button kind="quiet" size="sm" data-settings-host-log-copy icon={<CopyIcon width={14} height={14} />} onClick={copy}>
                    <span role="status">{copyPathLabel(copied)}</span>
                  </Button>
                )}
              </span>
            </Fact>
          </dl>
        </Under>
      )}
    </ThingRow>
  )
}

function ComputerRow({ data, entry, picked }: { data: SettingsPaneProps; entry: SettingsHost; picked: boolean }): JSX.Element {
  const { onReconnectHost: onReconnect, onRemoveHost, onHostInstalled, hostUpdateRequest = null, onPickHost } = data
  const { host, connection } = entry
  const [details, setDetails] = useState(false)
  const older = connection?.state === 'connected' && connection.olderThan !== undefined
  const flow = useInstallFlow(data.hostInstall)
  // A floti put at a new path is recorded, which connects to it; a floti
  // update in place records nothing, so the link tries at once rather than
  // after its wait.
  const startUpdate = (): void =>
    flow.start({ host: host.id }, host, ({ floti, system }) => {
      if (floti !== undefined) onHostInstalled(host.id, floti, system)
      else onReconnect?.(host.id)
    })
  const requested = useEffectEvent(() => {
    startUpdate()
    data.onHostUpdateStarted?.()
  })
  const updateRequest = hostUpdateRequest?.id === host.id ? hostUpdateRequest.nonce : null
  useEffect(() => {
    if (updateRequest !== null) requested()
  }, [updateRequest])
  const offersUpdate = older || connection?.state === 'tooOld' || connection?.state === 'missing'
  // A link that dropped or could not get in is waiting to try again: the user
  // may have just fixed what it needed, so it can try at once.
  const offersReconnect =
    onReconnect !== undefined && (connection?.state === 'retrying' || connection?.state === 'failed' || connection?.state === 'missing')
  // The offer says again which floti is there and which this Floti carries.
  const saysMore = connection !== null && !(older && flow.panel !== null)
  const state = connection === null ? null : older ? UPDATE_AVAILABLE : CONNECTION[connection.state]
  return (
    <ThingRow
      place={`computer:${host.id}`}
      data-settings-host={host.id}
      data-settings-host-connection={connection?.state ?? 'unknown'}
      icon={<MonitorIcon width={17} height={17} />}
      name={host.name}
      mono
      state={state}
      fact={host.system === undefined ? undefined : osName(host.system.os)}
      picked={picked}
      onPick={() => onPickHost(host.id)}
      menu={{
        entries: [
          ...(offersReconnect ? [item('reconnect', 'Reconnect')] : []),
          item('details', details ? 'Hide details' : 'Details'),
          { kind: 'separator', id: 'line' },
          item('remove', 'Remove computer')
        ],
        onSelect: (id) => {
          if (id === 'reconnect') onReconnect?.(host.id)
          else if (id === 'remove') onRemoveHost(host.id)
          else setDetails((open) => !open)
        }
      }}
    >
      {(offersUpdate || offersReconnect || flow.panel !== null || (saysMore && connection.state !== 'connected')) && (
        <Under>
          {saysMore && <ConnectionDetail connection={connection} host={host} />}
          {flow.panel !== null && <div className="mt-2">{flow.panel}</div>}
          {flow.panel === null && (offersUpdate || offersReconnect) && (
            <div className="mt-2 flex flex-wrap gap-2">
              {offersUpdate && (
                <Button data-settings-host-update={host.id} onClick={startUpdate}>
                  {connection?.state === 'missing' ? 'Install host' : 'Update host'}
                </Button>
              )}
              {offersReconnect && (
                <Button data-settings-host-reconnect={host.id} onClick={() => onReconnect(host.id)}>
                  Reconnect
                </Button>
              )}
            </div>
          )}
        </Under>
      )}
      {details && (
        <Under>
          <dl data-settings-host-details>
            <Fact label="Connection">{describeTransport(host.transport)}</Fact>
            <Fact label="Host version">{(connection?.state === 'connected' ? connection.version : undefined) ?? 'Unknown'}</Fact>
            <Fact label="System">{host.system === undefined ? 'Unknown' : describeHostSystem(host.system)}</Fact>
          </dl>
        </Under>
      )}
    </ThingRow>
  )
}

/** An OS as people name it: a Mac's own word for itself is its kernel's. */
const osName = (os: string): string => (/^(darwin|macos)$/i.test(os) ? 'macOS' : /^windows/i.test(os) ? 'Windows' : os)

/** The phones of the picked computer, and the other devices on it now. */
function Reached({ data, name }: { data: SettingsPaneProps; name: ReactNode }): JSX.Element {
  const { devices } = data
  const picked = hostOf(data)
  const host = devicesOf(data)
  const attached = host?.attached ?? []
  const phones = host?.phones ?? []
  const others = attached.filter((device) => !phones.some((phone) => phone.id === device.fingerprint))
  return (
    <>
      <Group
        name="phones"
        title={`Phones on ${picked.name}`}
        heading={<>Phones on {name}</>}
        aside={
          host != null &&
          host.phones !== null && (
            <AddPhoneButton host={host} actions={devices} className="-mr-2 text-fg" />
          )
        }
      >
        <RowPlace id="phones">
          {host === undefined ? (
            <p className="flex min-h-9 items-center">
              <UnknownValue />
            </p>
          ) : host.error !== null ? (
            <p data-settings-devices-error className="py-1.5 text-body text-fg-muted">
              {host.error}
            </p>
          ) : host.attached === null ? (
            <p className="flex min-h-9 items-center text-body text-fg-muted">Loading devices…</p>
          ) : phones.length === 0 ? (
            <p data-settings-phones-none className="flex min-h-9 items-center text-body text-fg-muted">
              {host.phones === null ? 'Update the host to add phones.' : 'No phones'}
            </p>
          ) : (
            <ul className="m-0 list-none p-0">
              {phones.map((phone) => (
                <DeviceRow
                  key={phone.id}
                  host={host}
                  phone={phone}
                  device={attached.find((device) => device.fingerprint === phone.id)}
                  actions={devices}
                />
              ))}
            </ul>
          )}
        </RowPlace>
      </Group>
      {host !== undefined && others.some((device) => device.fingerprint !== host.thisDevice) && (
        <Group name="devices" title="Connected devices">
          <ul data-settings-attached-list={host.id} className="m-0 list-none p-0">
            {others.map((device) => (
              <DeviceRow key={device.fingerprint} host={host} device={device} actions={devices} />
            ))}
          </ul>
        </Group>
      )}
    </>
  )
}

/** A phone that was added, connected or away, or another device attached now. */
function DeviceRow({
  host,
  phone,
  device,
  actions
}: {
  host: SettingsDevicesHost
  phone?: SettingsPhone | undefined
  device?: SettingsAttachedDevice | undefined
  actions: DevicesSettingsProps
}): JSX.Element {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [details, setDetails] = useState(false)
  const fingerprint = phone?.id ?? device?.fingerprint ?? ''
  const name = device?.name ?? phone?.name ?? ''
  const mine = fingerprint === host.thisDevice
  const at = device?.since ?? phone?.lastSeen ?? ''
  const run = (asked: Promise<string | null>): void => {
    setBusy(true)
    setError(null)
    void asked.then((problem) => {
      setBusy(false)
      setError(problem)
    })
  }
  return (
    <ThingRow
      data-settings-attached={fingerprint}
      data-settings-attached-mine={mine ? 'true' : undefined}
      icon={phone === undefined ? <MonitorIcon width={17} height={17} /> : <PhoneIcon width={17} height={17} />}
      name={name}
      state={device === undefined ? { tone: 'none', label: 'Offline' } : { tone: 'ok', label: mine ? 'This device' : 'Connected' }}
      fact={`${device === undefined ? 'Last seen' : 'Since'} ${formatWhen(Date.parse(at))}`}
      menu={{
        entries: [
          item('details', details ? 'Hide details' : 'Details'),
          ...(device !== undefined && !mine ? [item('disconnect', 'Disconnect')] : []),
          ...(phone !== undefined ? [{ kind: 'separator', id: 'line' } as const, item('remove', 'Remove phone')] : [])
        ],
        disabled: busy,
        onSelect: (id) => {
          if (id === 'details') setDetails((open) => !open)
          else if (id === 'remove') run(actions.onRemovePhone(host.id, fingerprint))
          else if (device !== undefined) run(actions.onDisconnect(host.id, device))
        }
      }}
    >
      {error !== null && (
        <Under>
          <p role="alert" data-settings-attached-error className="text-secondary text-danger">
            {error}
          </p>
        </Under>
      )}
      {details && (
        <Under>
          <dl>
            {device !== undefined && (
              <Fact label="From">
                <span data-settings-attached-where className="font-sans">
                  {device.away ? 'Remote' : `On ${host.thisComputer ? 'this PC' : host.name}`}
                </span>
              </Fact>
            )}
            <Fact label="Fingerprint">
              <span data-settings-attached-fingerprint title={fingerprint}>
                {fingerprint}
              </span>
            </Fact>
            <Fact label={device === undefined ? 'Last seen' : 'Since'}>
              <span className="font-sans">{exactly(at)}</span>
            </Fact>
          </dl>
        </Under>
      )}
    </ThingRow>
  )
}

/** A moment as this computer writes dates, to the minute. */
function exactly(text: string): string {
  const date = new Date(text)
  return Number.isNaN(date.getTime()) ? text : new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(date)
}
