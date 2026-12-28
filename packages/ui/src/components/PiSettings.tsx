import type { JSX, ReactNode } from 'react'
import { useState } from 'react'
import {
  piExtensionName,
  type ListedModels,
  type PiFile,
  type PiProbed,
  type PiProbeRequest,
  type PiProvider,
  type PiRun,
  type PiServer,
  type PiServerDraft,
  type PiSettingsPatch,
  type PiSetup
} from '@floti/core/types'
import { Button } from './Button'
import { Checkbox } from './Checkbox'
import { TextInput } from './Field'
import { PlusIcon } from './icons'
import { ModelsPicker } from './ModelPicker'
import { PiServerDialog } from './PiServerDialog'
import { Action, Group, HostLine, ReachNotice, Row, SettingsPage, Verdict } from './SettingsKit'
import { Switch } from './Switch'

/**
 * Settings > Programs > Pi: what Pi itself keeps in its folder on the picked
 * host, so Floti and `pi` in a terminal stay in step. Providers, the user's
 * own servers, the models Pi switches between, its packages and its built-in
 * extensions, in that order.
 */
export interface PiPageProps {
  hostName: string
  /** The host cannot be reached. */
  away?: boolean | undefined
  onShowHosts?: (() => void) | undefined
  /** Null until it is read. */
  setup: PiSetup | null
  /** Null until Pi has said. */
  providers: readonly PiProvider[] | null
  /** Pi's models as a launch offers them, for the favorites. */
  models: ListedModels | null
  /** Why the last thing asked for was not done, or why nothing could be read. */
  problem: string | null
  /** What is running with no terminal to watch, by its command. */
  running: PiRun['command'] | null
  onRun: (run: PiRun) => void
  onChange: (patch: PiSettingsPatch) => void
  onProbe: (request: PiProbeRequest) => Promise<PiProbed | string>
  onSaveServer: (draft: PiServerDraft) => Promise<string | null>
  onRemoveServer: (server: PiServer) => void
  /** Opens one of Pi's files at a line. */
  onOpenFile: (path: string, line: number | null) => void
}

export function PiPage(props: PiPageProps): JSX.Element {
  const { hostName, away = false, onShowHosts, setup, problem } = props
  return (
    <SettingsPage data-settings-section="pi" title="Pi" onHost={<HostLine name={hostName} />} sole={false}>
      {away ? (
        <ReachNotice name={hostName} onShowHosts={onShowHosts} />
      ) : (
        <>
          {problem !== null && (
            <div className="mt-4" role="alert">
              <Verdict tone="warn" text={problem} data-pi-problem />
            </div>
          )}
          {setup === null ? problem === null && <p className="mt-6 text-secondary text-fg-muted">Loading…</p> : <PiGroups {...props} setup={setup} />}
        </>
      )}
    </SettingsPage>
  )
}

/** Pi's provider for the user's own llama.cpp, which is set up by its address: there is nothing to sign in to. */
const LLAMA_CPP = 'llama.cpp'

/** What is said of a provider, and what its button does. */
const signInWords = (provider: PiProvider): { state: string; button: string; label: string } => {
  const own = provider.id === LLAMA_CPP
  const [on, off] = own ? ['Set up', 'Not set up'] : ['Signed in', 'Not signed in']
  return {
    state: provider.signedIn === null ? 'Unknown' : provider.signedIn ? on : off,
    button: own ? 'Set up' : 'Sign in',
    label: own ? `Set up ${provider.name}` : `Sign in to ${provider.name}`
  }
}

function PiGroups({
  setup,
  providers,
  models,
  running,
  onRun,
  onChange,
  onProbe,
  onSaveServer,
  onRemoveServer,
  onOpenFile
}: PiPageProps & { setup: PiSetup }): JSX.Element {
  const [allProviders, setAllProviders] = useState(false)
  /** The server its form is open for; `null` adds one. */
  const [editing, setEditing] = useState<PiServer | null | undefined>(undefined)
  const [source, setSource] = useState('')
  const settingsRead = setup.settingsFile.problem === null
  const serversRead = setup.modelsFile.problem === null

  const shown = (providers ?? []).filter((provider) => allProviders || provider.common || provider.signedIn === true)
  const hidden = (providers?.length ?? 0) - shown.length

  const install = (): void => {
    const named = source.trim()
    if (named === '') return
    onRun({ command: 'install', source: named })
    setSource('')
  }

  return (
    <>
      <Group name="pi-providers" title="Providers">
        {providers === null ? (
          <p className="text-secondary text-fg-muted">Asking Pi…</p>
        ) : (
          shown.map((provider) => (
            <Line key={provider.id} mark={{ 'data-pi-provider': provider.id }} name={provider.name}>
              <span data-pi-signed-in={String(provider.signedIn)} className={provider.signedIn === true ? 'text-meta text-fg-muted' : 'text-meta text-fg-subtle'}>
                {signInWords(provider).state}
              </span>
              {provider.signedIn !== true && (
                <Button data-pi-sign-in aria-label={signInWords(provider).label} onClick={() => onRun({ command: 'signIn', provider: provider.id })}>
                  {signInWords(provider).button}
                </Button>
              )}
            </Line>
          ))
        )}
        {(hidden > 0 || allProviders) && (
          <Button kind="quiet" className="-ml-2.5" data-pi-all-providers onClick={() => setAllProviders((all) => !all)}>
            {allProviders ? 'Fewer providers' : 'All providers'}
          </Button>
        )}
      </Group>

      <Group name="pi-servers" title="Local servers">
        <Ignored file={setup.modelsFile} name="models.json" onOpen={onOpenFile} />
        {serversRead && (
          <>
            {setup.servers.map((server) => (
              <Line key={server.id} mark={{ 'data-pi-server': server.id }} name={server.name} detail={server.baseUrl}>
                <span className="text-meta text-fg-subtle">
                  {server.models.length === 1 ? '1 model' : `${String(server.models.length)} models`}
                </span>
                <Button data-pi-edit-server aria-label={`Change ${server.name}`} onClick={() => setEditing(server)}>
                  Change
                </Button>
                <Button kind="quiet" data-pi-remove-server aria-label={`Remove ${server.name}`} onClick={() => onRemoveServer(server)}>
                  Remove
                </Button>
              </Line>
            ))}
            <Action data-pi-add-server onClick={() => setEditing(null)}>
              <span className="flex items-center gap-1.5">
                <PlusIcon width={11} height={11} />
                Add a server
              </span>
            </Action>
          </>
        )}
      </Group>

      <Group name="pi-favorites" title="Favorite models">
        <Ignored file={setup.settingsFile} name="settings.json" onOpen={onOpenFile} />
        <div className="flex flex-wrap items-center gap-2">
          {settingsRead && (
            <ModelsPicker
              label="Favorite models"
              program={models}
              value={setup.favorites}
              onChange={(favorites) => onChange({ favorites })}
              className="min-w-[220px] flex-1"
            />
          )}
          <Action data-pi-refresh-models disabled={running === 'refreshModels'} onClick={() => onRun({ command: 'refreshModels' })}>
            {running === 'refreshModels' ? 'Refreshing…' : 'Refresh models'}
          </Action>
        </div>
      </Group>

      {settingsRead && (
        <>
          <Group name="pi-packages" title="Packages">
            {setup.packages.map((each) => (
              <Line key={each} mark={{ 'data-pi-package': each }} name={each} mono>
                <Button kind="quiet" data-pi-remove-package aria-label={`Remove ${each}`} disabled={running !== null} onClick={() => onRun({ command: 'remove', source: each })}>
                  Remove
                </Button>
              </Line>
            ))}
            <form
              className="flex flex-wrap items-center gap-2 pt-1"
              onSubmit={(event) => {
                event.preventDefault()
                install()
              }}
            >
              <TextInput
                mono
                spellCheck={false}
                aria-label="Package to install"
                placeholder="npm:name, git:host/repository or a folder"
                data-pi-package-source
                className="w-auto min-w-[220px] flex-1 placeholder:font-sans"
                value={source}
                onChange={(event) => setSource(event.target.value)}
              />
              <Action data-pi-install disabled={source.trim() === ''} onClick={install}>
                Install
              </Action>
              {setup.packages.length > 0 && (
                <Action data-pi-update-packages onClick={() => onRun({ command: 'updatePackages' })}>
                  Update all
                </Action>
              )}
            </form>
          </Group>

          <Group name="pi-extensions" title="Built-in extensions">
            {setup.extensions.map(({ id, on }) => (
              <Row key={id} label={piExtensionName(id)} hint={id === 'mcp' ? 'Floti’s tools reach Pi through it.' : undefined}>
                <Switch label={piExtensionName(id)} on={on} mark={`data-pi-extension-${id.replace('.', '-')}`} onChange={(next) => onChange({ extensions: [{ id, on: next }] })} />
              </Row>
            ))}
            <div role="group" aria-label="Default tools" className="flex items-start gap-x-4 py-1.5">
              <span className="w-[110px] shrink-0 text-body text-fg">Default tools</span>
              <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-4 gap-y-1.5 pt-0.5">
              {setup.tools.map(({ id, on }) => (
                <label key={id} className="flex items-center gap-1.5 font-mono text-meta text-fg">
                  <Checkbox checked={on} label={id} mark="data-pi-tool" onChange={() => onChange({ tools: [{ id, on: !on }] })} />
                  {id}
                </label>
              ))}
              </div>
            </div>
          </Group>
        </>
      )}
      {editing !== undefined && (
        <PiServerDialog
          server={editing}
          presets={setup.presets}
          onProbe={onProbe}
          onSave={onSaveServer}
          onClose={() => setEditing(undefined)}
        />
      )}
    </>
  )
}

/** One thing of a list: its name, and what is said and done about it. */
function Line({
  name,
  detail,
  mono = false,
  mark,
  children
}: {
  name: string
  detail?: string | undefined
  mono?: boolean | undefined
  mark: Record<`data-${string}`, string>
  children: ReactNode
}): JSX.Element {
  return (
    <div {...mark} className="flex flex-wrap items-center gap-x-3 gap-y-1 py-1.5">
      <div className="min-w-[160px] flex-1">
        <p className={mono ? 'truncate font-mono text-code text-fg' : 'truncate text-body text-fg'} title={name}>
          {name}
        </p>
        {detail !== undefined && (
          <p className="truncate font-mono text-meta text-fg-subtle" title={detail}>
            {detail}
          </p>
        )}
      </div>
      <div className="flex min-h-[28px] shrink-0 items-center gap-2">{children}</div>
    </div>
  )
}

/** A file Pi ignores: which line is wrong, and the way to it. */
function Ignored({
  file,
  name,
  onOpen
}: {
  file: PiFile
  name: string
  onOpen: (path: string, line: number | null) => void
}): JSX.Element | null {
  if (file.problem === null) return null
  const { line, message } = file.problem
  return (
    <div data-pi-ignored={name} role="alert" className="flex flex-wrap items-center gap-x-3 gap-y-2 pb-2">
      <div className="min-w-[220px] flex-1">
        <Verdict tone="warn" text={`Pi ignores ${name}.`} />
        <p className="pl-6 text-meta text-fg-muted">
          {line === null ? '' : `Line ${String(line)}: `}
          {message}
        </p>
      </div>
      <Button data-pi-open-file onClick={() => onOpen(file.path, line)}>
        Open {name}
      </Button>
    </div>
  )
}
