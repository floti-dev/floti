import type { JSX } from 'react'
import { useLayoutEffect, useRef, useState } from 'react'
import type {
  PluginInfo,
  PluginLogLine,
  PluginMetrics,
  SecretInput,
  SecretsState
} from '@floti/core/types'
import { cn } from '../lib/cn'
import { formatBytes } from '../lib/time'
import { Checkbox } from './Checkbox'
import { Button, buttonClass } from './Button'
import { DialogFooter, DialogHeader, dangerButton } from './DialogParts'
import { EmptyState } from './EmptyState'
import { FIELD } from './Field'
import { KeyIcon, PlugIcon, PlusIcon, RefreshIcon, TrashIcon } from './icons'
import { Overlay } from './Overlay'
import { PluginIcon } from './PluginIcon'
import { SecretDialog, type SecretPluginChoice } from './SecretsSettings'
import { Action, Fact, Group, ReachNotice, Row, Select, SettingsPage, UnknownValue, Verdict, useDraft } from './SettingsKit'
import { pluginSection } from './SettingsSections'
import { Switch } from './Switch'

/**
 * Settings > Plugins, and a page for each plugin.
 *
 * A plugin is a folder on this computer, registered by its path. The list says
 * which are on and which failed to load; a plugin's own page is everything
 * Floti knows about it - its settings, the secrets and hosts and programs its
 * manifest asks for, the tools it offers sessions, what it is costing, and its
 * log - and the controls that switch it off, reload it and remove it.
 */

const ADD_HINT = 'Choose a folder containing floti-plugin.json.'

type SettingSpec = PluginInfo['settings'][number]
type SettingValue = PluginInfo['settingValues'][string]

export interface PluginsPageProps {
  /** Null while main has not answered, or could not say. */
  plugins: readonly PluginInfo[] | null
  /** Why main could not say which plugins there are, as a sentence; shown in place of the list. */
  unavailable?: string | null | undefined
  /** Why the last folder picked was not added, as a sentence. */
  addError: string | null
  /** Add a folder: picked on this PC with no `path`, or the path typed for a host on another computer. */
  onAdd: (path?: string) => void
  onOpen: (path: string) => void
  /** That computer cannot be reached: its plugins are Unknown. */
  away?: boolean | undefined
  /** How many secrets are stored there; null while that is not known. */
  secretCount?: number | null | undefined
  onSecrets?: (() => void) | undefined
  /**
   * The name of the host on another computer whose plugins these are, or
   * absent for this PC's. Its folder is typed, as the picker browses this PC
   * only.
   */
  remoteHost?: string | undefined
}

export function PluginsPage({
  plugins,
  unavailable = null,
  addError,
  onAdd,
  onOpen,
  away = false,
  secretCount = null,
  onSecrets,
  remoteHost
}: PluginsPageProps): JSX.Element {
  /** The folder typed for a host on another computer; null while the field is not open. */
  const [typing, setTyping] = useState<string | null>(null)
  // A switch to another host closes a field that was typing a path on the last one.
  const [typingOn, setTypingOn] = useState(remoteHost)
  if (typingOn !== remoteHost) {
    setTypingOn(remoteHost)
    setTyping(null)
  }
  // So does losing the computer: nothing can be added there.
  if (away && typing !== null) setTyping(null)
  const addTyped = (): void => {
    const path = (typing ?? '').trim()
    if (path === '') return
    onAdd(path)
    setTyping(null)
  }
  /** Add folder, and the empty state's Add a plugin: the folder picker here, the path field for another computer. */
  const startAdding = (): void => {
    if (remoteHost === undefined) onAdd()
    else setTyping((current) => current ?? '')
  }
  return (
    <SettingsPage
      section="plugins"
      aside={
        // With none, the empty page offers it in its own place.
        plugins !== null && plugins.length === 0 ? undefined : (
          <Button kind="main" icon={<PlusIcon width={14} height={14} />} disabled={away} title={ADD_HINT} onClick={startAdding} data-plugin-add>
            Add plugin
          </Button>
        )
      }
    >
      {away && <ReachNotice name={remoteHost ?? 'This PC'} />}
      <Group
        name="plugins"
        title="Plugins"
        untitled
      >
        {remoteHost !== undefined && typing !== null && (
          <form
            className="flex items-center gap-2 pb-3"
            data-plugin-add-path
            onSubmit={(event) => {
              event.preventDefault()
              addTyped()
            }}
          >
            <input
              type="text"
              autoFocus
              aria-label={`Plugin folder on ${remoteHost}`}
              placeholder="Full path to the folder containing floti-plugin.json"
              value={typing}
              spellCheck={false}
              onChange={(event) => setTyping(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Escape') setTyping(null)
              }}
              className={cn(FIELD, 'h-[30px] flex-1 font-mono text-code placeholder:font-sans')}
            />
            <Action primary onClick={addTyped} disabled={typing.trim() === ''} data-plugin-add-confirm>
              Add
            </Action>
            <Button kind="quiet" onClick={() => setTyping(null)}>Cancel</Button>
          </form>
        )}
        {addError !== null && (
          <div className="pb-3">
            <Verdict tone="warn" text={addError} data-plugin-add-error />
          </div>
        )}
        {away ? (
          <UnknownValue />
        ) : plugins === null && unavailable !== null ? (
          <EmptyState
            size="list"
            name="plugins-unavailable"
            icon={<PlugIcon width={18} height={18} />}
            title={`Couldn’t load plugins on ${remoteHost ?? 'this PC'}.`}
          >
            {unavailable}
          </EmptyState>
        ) : plugins !== null && plugins.length === 0 ? (
          <EmptyState
            size="list"
            name="plugins"
            icon={<PlugIcon width={18} height={18} />}
            title="No plugins yet"
            // Hidden while the path field is open: the field is the way on.
            action={typing === null ? { label: 'Add plugin', onClick: startAdding } : undefined}
          >
            {ADD_HINT}
          </EmptyState>
        ) : (
          <div className="-mx-2.5 flex flex-col gap-px">
            {(plugins ?? []).map((plugin) => (
              <button
                key={plugin.path}
                type="button"
                data-plugin-row={plugin.id ?? plugin.path}
                onClick={() => onOpen(plugin.path)}
                className="flex w-full items-center gap-3 rounded-field px-2.5 py-row text-left transition-colors hover:bg-fill-faint active:bg-fill"
              >
                <span className={cn('shrink-0', plugin.enabled && plugin.error === null ? 'text-fg-muted' : 'text-fg-subtle')}>
                  <PluginIcon url={plugin.icon} size={15} />
                </span>
                <span className="min-w-0 flex-1">
                  <span className="flex items-baseline gap-2">
                    <span className="truncate text-body text-fg">{plugin.name}</span>
                    {plugin.version !== null && (
                      <span className="shrink-0 font-mono text-meta text-fg-subtle">{plugin.version}</span>
                    )}
                  </span>
                  <span className="block truncate font-mono text-meta text-fg-subtle">{plugin.path}</span>
                </span>
                <PluginState plugin={plugin} />
              </button>
            ))}
          </div>
        )}
      </Group>
      {onSecrets !== undefined && (
        <Group name="plugin-secrets-link" title="Secrets" untitled>
          <Button kind="quiet" className="-ml-2 text-fg" data-settings-open="secrets" icon={<KeyIcon width={14} height={14} />} onClick={onSecrets}>
            Secrets
            {!away && secretCount !== null && <span className="text-fg-muted">{secretCount}</span>}
          </Button>
        </Group>
      )}
    </SettingsPage>
  )
}

/** Off, or failed: the one word that is the plugin's whole state. On says nothing. */
function PluginState({ plugin }: { plugin: PluginInfo }): JSX.Element | null {
  if (plugin.error !== null && plugin.enabled) {
    return (
      <span data-plugin-state="error" className="shrink-0 text-meta text-danger">
        Not loaded
      </span>
    )
  }
  if (!plugin.enabled) {
    return (
      <span data-plugin-state="off" className="shrink-0 text-meta text-fg-subtle">
        Off
      </span>
    )
  }
  return null
}

export interface PluginPageProps {
  plugin: PluginInfo
  /** Every plugin, for the plugins a secret may be shared with. */
  plugins: readonly PluginInfo[]
  /** Null: not measured yet, or the plugin is not running. */
  metrics: PluginMetrics | null
  /** Null while it is being read. */
  log: PluginLogLine[] | null
  secrets: SecretsState | null
  onSetEnabled: (enabled: boolean) => void
  /** Whether the sessions Floti starts are offered the plugin's tools. */
  onSetTools: (enabled: boolean) => void
  onReload: () => void
  /** The secrets only this plugin may use, for the remove dialog to offer. */
  ownSecrets: () => Promise<string[]>
  onRemove: (deleteSecrets: string[]) => void
  /** Resolves null when it was saved, or main's sentence when it was not. */
  onSetSetting: (key: string, value: SettingValue) => Promise<string | null>
  onSaveSecret: (input: SecretInput) => Promise<string | null>
  onRemoveSecret: (key: string) => Promise<string | null>
  /** The computer the plugin is on. */
  hostName?: string | undefined
  /** That computer cannot be reached: what was read of the plugin is no longer known, and nothing can be asked of it. */
  away?: boolean | undefined
}

/** A plugin's own page. While its computer is away it is Unknown, and a dialog that was open is gone. */
export function PluginPage({ away = false, ...props }: PluginPageProps): JSX.Element {
  if (!away) return <PluginDetails {...props} />
  const { plugin, hostName } = props
  return (
    <SettingsPage section={pluginSection(plugin.path)} data-plugin-page={plugin.id ?? plugin.path} title={plugin.name}>
      <ReachNotice name={hostName ?? 'This PC'} />
      <UnknownValue />
    </SettingsPage>
  )
}

function PluginDetails({
  plugin,
  plugins,
  metrics,
  log,
  secrets,
  onSetEnabled,
  onSetTools,
  onReload,
  ownSecrets,
  onRemove,
  onSetSetting,
  onSaveSecret,
  onRemoveSecret,
  hostName
}: Omit<PluginPageProps, 'away'>): JSX.Element {
  const [secretFor, setSecretFor] = useState<string | null>(null)
  const [removing, setRemoving] = useState<string[] | null>(null)
  const [settingProblem, setSettingProblem] = useState<string | null>(null)
  const loaded = plugin.error === null
  const live = loaded && plugin.enabled
  const secretState = new Map(plugin.secrets.map((entry) => [entry.key, entry.state]))
  const coveredBySetting = new Set(
    plugin.settings.flatMap((spec) => (spec.type === 'secret' ? [spec.secret] : []))
  )
  const looseSecrets = plugin.secrets.filter((entry) => !coveredBySetting.has(entry.key))
  const choices: SecretPluginChoice[] = plugins.flatMap((entry) =>
    entry.id === null || entry.error !== null
      ? []
      : [{ id: entry.id, name: entry.name, network: entry.network, secrets: entry.secrets.map((s) => s.key) }]
  )

  const setSetting = (key: string, value: SettingValue): void => {
    void onSetSetting(key, value).then(setSettingProblem)
  }

  const openRemove = (): void => {
    void ownSecrets().then(setRemoving, () => setRemoving([]))
  }

  return (
    <SettingsPage
      section={pluginSection(plugin.path)}
      data-plugin-page={plugin.id ?? plugin.path}
      title={plugin.name}
      hint={plugin.description ?? undefined}
      aside={
        <>
          <Button kind="quiet" icon={<RefreshIcon width={14} height={14} />} onClick={onReload} data-plugin-reload>
            Reload
          </Button>
          <Action primary={!plugin.enabled} onClick={() => onSetEnabled(!plugin.enabled)} data-plugin-toggle>
            {plugin.enabled ? 'Turn off' : 'Turn on'}
          </Action>
        </>
      }
    >
      <Group name="plugin-status" title="Status">
        <div className="pb-2">
          {plugin.error !== null ? (
            <Verdict tone="warn" text="Not loaded" data-plugin-verdict="error" />
          ) : !plugin.enabled ? (
            <Verdict tone="todo" text="Off" data-plugin-verdict="off" />
          ) : (
            <Verdict tone="ok" text="On" data-plugin-verdict="on" />
          )}
        </div>
        {plugin.error !== null && (
          <p data-plugin-error className="pb-2 pl-6 text-secondary text-warn">
            {plugin.error}
          </p>
        )}
        {plugin.secrets.length > 0 && secrets?.notice !== undefined && (
          <div className="pb-2">
            <Verdict tone="warn" text={secrets.notice} data-plugin-secrets-notice />
          </div>
        )}
        {plugin.warnings.length > 0 && (
          <ul className="mb-2 list-none pl-6 text-secondary text-warn" data-plugin-warnings>
            {plugin.warnings.map((warning) => (
              <li key={warning}>{warning}</li>
            ))}
          </ul>
        )}
        <dl className="flex flex-col gap-1.5 pt-1 pl-6">
          <Fact label="Folder">{plugin.path}</Fact>
          {plugin.id !== null && <Fact label="Plugin ID">{plugin.id}</Fact>}
          {plugin.version !== null && <Fact label="Version">{plugin.version}</Fact>}
          {plugin.background !== null && live && (
            <Fact label="Background">
              <span data-plugin-background={plugin.background.state} className="font-sans">
                {BACKGROUND_STATE[plugin.background.state]}
              </span>
            </Fact>
          )}
          {live && usage(metrics).map(([label, value]) => <Fact key={label} label={label}>{value}</Fact>)}
        </dl>
        {plugin.background?.state === 'crashed' && live && (
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <Verdict tone="warn" text="Background stopped" />
            {plugin.background.error !== null && <span className="min-w-0 text-secondary text-fg-muted">{plugin.background.error}</span>}
            <Button kind="quiet" data-plugin-background-reload onClick={onReload}>
              Reload plugin
            </Button>
          </div>
        )}
      </Group>

      {loaded && plugin.settings.length > 0 && (
        <Group name="plugin-settings" title="Settings">
          {plugin.settings.map((spec) => (
            <div key={spec.key}>
              <SettingRow
                spec={spec}
                value={plugin.settingValues[spec.key] ?? null}
                secretState={spec.type === 'secret' ? (secretState.get(spec.secret) ?? 'missing') : null}
                onChange={(value) => setSetting(spec.key, value)}
                onSecret={() => spec.type === 'secret' && setSecretFor(spec.secret)}
              />
            </div>
          ))}
          {settingProblem !== null && (
            <p role="alert" className="pt-2 text-meta text-danger" data-plugin-setting-problem>
              {settingProblem}
            </p>
          )}
        </Group>
      )}

      {loaded && looseSecrets.length > 0 && (
        <Group name="plugin-secrets" title="Secrets" hint="The plugin can use secrets in requests and programs, but its pages can’t read them.">
          {looseSecrets.map((entry) => (
            <div key={entry.key}>
              <SecretRow
                label={entry.key}
                mono
                state={entry.state}
                onEdit={() => setSecretFor(entry.key)}
              />
            </div>
          ))}
        </Group>
      )}

      {loaded && (
        <Group
          name="plugin-network"
          title="Allowed addresses"
        >
          {plugin.network.length === 0 ? (
            <p className="text-secondary text-fg-muted">None</p>
          ) : (
            <ul className="flex flex-col gap-1" data-plugin-network>
              {plugin.network.map((origin) => (
                <li key={origin} className="font-mono text-meta text-fg select-text">
                  {origin}
                </li>
              ))}
            </ul>
          )}
        </Group>
      )}

      {loaded && plugin.runsPrograms && (
        <Group name="plugin-programs" title="Programs">
          <div className="pb-2.5">
            <Verdict tone="warn" text={`Programs run with your account’s permissions on ${hostName ?? 'this PC'}.`} data-plugin-runs-programs />
          </div>
          <ul className="flex flex-col gap-1.5 pl-6" data-plugin-exec>
            {plugin.exec.map((program) => (
              <li key={program.name} className="flex min-w-0 items-baseline gap-3 font-mono text-meta select-text">
                <span className="shrink-0 text-fg">{program.name}</span>
                <span className="min-w-0 flex-1 truncate text-fg-muted" title={[program.command, ...program.args].join(' ')}>
                  {[program.command, ...program.args].join(' ')}
                </span>
              </li>
            ))}
          </ul>
          {plugin.service !== null && (
            <div className={cn('pl-6', plugin.exec.length > 0 && 'mt-3')} data-plugin-service={plugin.service.state}>
              <p className="text-body text-fg">
                Service{' '}
                <span className={cn('text-meta', serviceTone(plugin.service.state))}>{plugin.service.state}</span>
              </p>
              <dl className="mt-1.5 flex flex-col gap-1.5">
                <Fact label="Command">{plugin.service.command}</Fact>
                <Fact label="Starts">{plugin.service.start === 'enable' ? 'When enabled' : 'On first request'}</Fact>
                {plugin.service.pid !== null && <Fact label="Process ID">{plugin.service.pid}</Fact>}
                {plugin.service.port !== null && <Fact label="Port">{plugin.service.port}</Fact>}
                {plugin.service.restarts > 0 && <Fact label="Crashes">{plugin.service.restarts}</Fact>}
              </dl>
              {plugin.service.error !== null && (
                <p className="mt-1.5 text-meta text-danger">{plugin.service.error}</p>
              )}
            </div>
          )}
        </Group>
      )}

      {loaded && (plugin.startsSessions || plugin.seesSessions) && (
        <Group name="plugin-sessions" title="Session access">
          <div className="flex flex-col gap-2.5">
            {plugin.seesSessions && (
              <Verdict
                tone="warn"
                text="Can see session names, folders and status in Floti."
                data-plugin-sees-sessions
              />
            )}
            {plugin.startsSessions && (
              <Verdict
                tone="warn"
                text="You review the folder and first message before a plugin starts a session."
                data-plugin-starts-sessions
              />
            )}
          </div>
        </Group>
      )}

      {loaded && plugin.agent !== null && (
        <SessionTools agent={plugin.agent} onSetTools={onSetTools} />
      )}

      <Group name="plugin-log" title="Log" hint="Last 1,000 lines">
        <PluginLog log={log} />
      </Group>

      <Group name="plugin-remove" title="Remove plugin" untitled>
        <Button kind="danger" data-plugin-remove icon={<TrashIcon width={14} height={14} />} onClick={openRemove}>
          Remove plugin
        </Button>
      </Group>

      {secretFor !== null && (
        <SecretDialog
          existing={secrets?.secrets.find((entry) => entry.key === secretFor) ?? null}
          presetKey={secretFor}
          requester={plugin.id === null ? null : { id: plugin.id, name: plugin.name }}
          plugins={choices}
          hostName={hostName}
          available={secrets?.available ?? true}
          onSave={onSaveSecret}
          onRemove={onRemoveSecret}
          onClose={() => setSecretFor(null)}
        />
      )}
      {removing !== null && (
        <RemovePluginDialog
          name={plugin.name}
          ownSecrets={removing}
          onCancel={() => setRemoving(null)}
          onConfirm={(deleteSecrets) => {
            setRemoving(null)
            onRemove(deleteSecrets)
          }}
        />
      )}
    </SettingsPage>
  )
}

/** The tools the plugin offers the sessions Floti starts, and the switch for them. */
function SessionTools({
  agent,
  onSetTools
}: {
  agent: NonNullable<PluginInfo['agent']>
  onSetTools: (enabled: boolean) => void
}): JSX.Element {
  const hint = agent.tools.some((tool) => tool.readOnly)
    ? 'Only read-only tools run without asking.'
    : undefined
  return (
    <Group name="plugin-tools" title="Allow sessions to use these tools" untitled hint={hint}>
      <label className="flex items-center justify-between gap-4 py-1.5" data-plugin-tools-switch>
        <span className="min-w-[220px] flex-1">
          <span className="block text-body text-fg">Allow sessions to use these tools</span>
        </span>
        <Switch on={agent.enabled} onChange={onSetTools} label="Allow sessions to use these tools" />
      </label>
      <ul className="mt-2 flex flex-col gap-1.5 pl-6" data-plugin-tools>
        {agent.tools.map((tool) => (
          <li key={tool.name} className="flex min-w-0 items-baseline gap-3 text-meta select-text" data-plugin-tool={tool.name}>
            <span className="shrink-0 font-mono text-fg">{tool.name}</span>
            {tool.readOnly && (
              <span
                className="shrink-0 text-meta text-fg-subtle"
                title="Runs without asking"
                data-plugin-tool-read-only
              >
                Read-only
              </span>
            )}
            <span className="min-w-0 flex-1 truncate text-fg-muted" title={tool.description}>
              {tool.description}
            </span>
          </li>
        ))}
      </ul>
    </Group>
  )
}

const BACKGROUND_STATE: Record<NonNullable<PluginInfo['background']>['state'], string> = {
  running: 'Running',
  starting: 'Starting…',
  stopped: 'Stopped',
  crashed: 'Stopped'
}

/** What it costs now, each figure a fact of its own. */
function usage(metrics: PluginMetrics | null): [label: string, value: string][] {
  if (metrics === null || metrics.memoryKb === null || metrics.cpuPercent === null) return [['Processes', 'Unknown']]
  if (metrics.processes === 0) return [['Processes', 'Nothing running']]
  return [
    ['Memory', formatBytes(metrics.memoryKb * 1024)],
    ['CPU', `${metrics.cpuPercent.toFixed(1)}%`],
    ['Processes', String(metrics.processes)]
  ]
}

function serviceTone(state: NonNullable<PluginInfo['service']>['state']): string {
  switch (state) {
    case 'running':
      return 'text-success'
    case 'starting':
      return 'text-fg-muted'
    case 'crashed':
    case 'failed':
      return 'text-danger'
    case 'stopped':
      return 'text-fg-subtle'
  }
}

/** One setting from the manifest's schema, as a row with its control. */
function SettingRow({
  spec,
  value,
  secretState,
  onChange,
  onSecret
}: {
  spec: SettingSpec
  value: SettingValue
  secretState: 'ready' | 'missing' | 'not-allowed' | null
  onChange: (value: SettingValue) => void
  onSecret: () => void
}): JSX.Element {
  const hint = spec.description
  switch (spec.type) {
    case 'toggle':
      return (
        <label className="flex items-center justify-between gap-4 py-1.5" data-plugin-setting={spec.key}>
          <span className="min-w-[220px] flex-1">
            <span className="block text-body text-fg">{spec.label}</span>
            {hint !== undefined && <span className="mt-0.5 block text-meta leading-[1.5] text-fg-subtle">{hint}</span>}
          </span>
          <Switch on={value === true} onChange={onChange} label={spec.label} />
        </label>
      )
    case 'select':
      return (
        <Row label={spec.label} hint={hint}>
          <Select
            value={typeof value === 'string' ? value : ''}
            onChange={onChange}
            label={spec.label}
            data-plugin-setting={spec.key}
          >
            {value === null && <option value="">Not set</option>}
            {spec.options.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </Select>
        </Row>
      )
    case 'text':
      return (
        <Row label={spec.label} hint={hint}>
          <TextField
            value={typeof value === 'string' ? value : ''}
            placeholder={spec.placeholder}
            label={spec.label}
            setting={spec.key}
            onCommit={(next) => onChange(next === '' ? null : next)}
          />
        </Row>
      )
    case 'number':
      return (
        <Row label={spec.label} hint={hint}>
          <NumberSetting
            value={typeof value === 'number' ? value : null}
            min={spec.min}
            max={spec.max}
            label={spec.label}
            setting={spec.key}
            onCommit={onChange}
          />
        </Row>
      )
    case 'secret':
      return <SecretRow label={spec.label} hint={hint} state={secretState ?? 'missing'} onEdit={onSecret} />
  }
}

function SecretRow({
  label,
  hint,
  mono = false,
  state,
  onEdit
}: {
  label: string
  hint?: string | undefined
  mono?: boolean
  state: 'ready' | 'missing' | 'not-allowed'
  onEdit: () => void
}): JSX.Element {
  const said =
    state === 'ready' ? 'Saved' : state === 'missing' ? 'Missing' : 'Saved without access for this plugin'
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-1.5" data-plugin-secret={label}>
      <div className="min-w-[220px] flex-1">
        <p className={cn('text-body text-fg', mono && 'font-mono text-code')}>{label}</p>
        <p className={cn('mt-0.5 text-meta leading-[1.5]', state === 'ready' ? 'text-fg-subtle' : 'text-warn')}>
          {hint === undefined ? said : `${said}. ${hint}`}
        </p>
      </div>
      <Action primary={state !== 'ready'} onClick={onEdit} data-plugin-secret-edit={label}>
        {state === 'missing' ? 'Add value' : 'Edit'}
      </Action>
    </div>
  )
}

const fieldClass = cn(FIELD, 'h-[30px]')

/** Text committed on blur or Enter: one write per edit, not per keystroke. */
function TextField({
  value,
  placeholder,
  label,
  setting,
  onCommit
}: {
  value: string
  placeholder: string | undefined
  label: string
  setting: string
  onCommit: (value: string) => void
}): JSX.Element {
  const [draft, setDraft, reset] = useDraft(value)
  const commit = (): void => {
    if (draft !== value) onCommit(draft)
  }
  return (
    <input
      value={draft}
      placeholder={placeholder}
      aria-label={label}
      data-plugin-setting={setting}
      spellCheck={false}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit()
        if (event.key === 'Escape') reset()
      }}
      className={cn(fieldClass, 'w-[260px]')}
    />
  )
}

/** A number of any size or precision the manifest allows, clamped to its bounds, committed on blur or Enter. */
function NumberSetting({
  value,
  min,
  max,
  label,
  setting,
  onCommit
}: {
  value: number | null
  min: number | undefined
  max: number | undefined
  label: string
  setting: string
  onCommit: (value: number | null) => void
}): JSX.Element {
  const [draft, setDraft, reset] = useDraft(value === null ? '' : String(value))
  const commit = (): void => {
    if (draft.trim() === '') {
      if (value !== null) onCommit(null)
      return
    }
    const parsed = Number(draft)
    if (!Number.isFinite(parsed)) {
      reset()
      return
    }
    const clamped = Math.min(max ?? Infinity, Math.max(min ?? -Infinity, parsed))
    setDraft(String(clamped))
    if (clamped !== value) onCommit(clamped)
  }
  return (
    <input
      type="text"
      inputMode="decimal"
      value={draft}
      aria-label={label}
      data-plugin-setting={setting}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit()
        if (event.key === 'Escape') reset()
      }}
      className={cn(fieldClass, 'w-[120px] text-right font-mono text-meta tabular-nums')}
    />
  )
}

/** The log, newest at the bottom, kept scrolled there unless somebody has scrolled up to read. */
function PluginLog({ log }: { log: PluginLogLine[] | null }): JSX.Element {
  const box = useRef<HTMLDivElement>(null)
  const pinned = useRef(true)
  useLayoutEffect(() => {
    const element = box.current
    if (element !== null && pinned.current) element.scrollTop = element.scrollHeight
  }, [log])
  if (log === null) return <p className="text-secondary text-fg-subtle">Loading…</p>
  if (log.length === 0) return <p className="text-secondary text-fg-muted">No entries</p>
  return (
    <div
      ref={box}
      data-plugin-log
      onScroll={(event) => {
        const element = event.currentTarget
        pinned.current = element.scrollHeight - element.scrollTop - element.clientHeight < 8
      }}
      className="max-h-[280px] overflow-y-auto rounded-field bg-field px-3 py-2 font-mono text-meta select-text"
    >
      {log.map((line, index) => (
        <div key={`${line.at}:${String(index)}`} className="flex gap-3 whitespace-pre-wrap break-words">
          <span className="shrink-0 text-fg-subtle tabular-nums">{clock(line.at)}</span>
          <span
            className={cn(
              'min-w-0 flex-1',
              // What Floti noted recedes; what the plugin printed is the log.
              line.stream === 'err' ? 'text-danger' : line.stream === 'floti' ? 'text-fg-subtle' : 'text-fg-muted'
            )}
          >
            {line.text}
          </span>
        </div>
      ))}
    </div>
  )
}

function clock(at: string): string {
  const date = new Date(at)
  return Number.isNaN(date.getTime()) ? '' : date.toLocaleTimeString([], { hour12: false })
}

/** Removing forgets the folder; the secrets only it could use are offered for deletion, unticked. */
function RemovePluginDialog({
  name,
  ownSecrets,
  onCancel,
  onConfirm
}: {
  name: string
  ownSecrets: readonly string[]
  onCancel: () => void
  onConfirm: (deleteSecrets: string[]) => void
}): JSX.Element {
  const [chosen, setChosen] = useState<string[]>([])
  const cancelRef = useRef<HTMLButtonElement>(null)
  // In the commit that draws the dialog, so nothing - a key, a test - can find
  // it on screen with the focus still behind it.
  useLayoutEffect(() => {
    cancelRef.current?.focus()
  }, [])
  return (
    <Overlay role="alertdialog" aria-label={`Remove ${name}`} data-plugin-remove-dialog className="max-w-[440px]" onDismiss={onCancel}>
      <DialogHeader icon={<TrashIcon width={13} height={13} />} title={`Remove ${name}?`} onClose={onCancel} />
      <div className="px-[22px] pt-2 pb-1">
        <p className="text-secondary text-fg-muted">
          Removing the plugin closes its panels and keeps its folder.
        </p>
        {ownSecrets.length > 0 && (
          <fieldset className="mt-4">
            <legend className="mb-1.5 text-meta text-fg">Also delete these secrets used only by {name}</legend>
            <div className="flex flex-col gap-1">
              {ownSecrets.map((key) => (
                <label key={key} className="flex items-center gap-2.5 py-0.5">
                  <Checkbox
                    checked={chosen.includes(key)}
                    onChange={() =>
                      setChosen((current) => (current.includes(key) ? current.filter((entry) => entry !== key) : [...current, key]))
                    }
                    label={key}
                    mark="data-plugin-remove-secret"
                  />
                  <span className="font-mono text-meta text-fg">{key}</span>
                </label>
              ))}
            </div>
          </fieldset>
        )}
      </div>
      <DialogFooter>
        <button
          ref={cancelRef}
          type="button"
          onClick={onCancel}
          className={cn(buttonClass('quiet'), 'focus:outline-2 focus:outline-offset-2 focus:outline-accent')}
        >
          Cancel
        </button>
        <button
          type="button"
          data-plugin-remove-confirm
          onClick={() => onConfirm(chosen)}
          className={dangerButton}
        >
          Remove
        </button>
      </DialogFooter>
    </Overlay>
  )
}

