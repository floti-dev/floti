import { useEffect, useRef, useState, type JSX, type ReactNode } from 'react'
import { downloadedOf, downloadSize } from '@floti/core/speech'
import {
  areModelServers,
  installedMemory,
  LOCAL_MODEL_FIT,
  LOCAL_MODEL_FOLDERS_MAX,
  LOCAL_MODEL_KEEP_MINUTES,
  LOCAL_MODEL_MEMORY,
  LOCAL_MODEL_SERVERS_MAX,
  isSameServer,
  localModelSize,
  modelServerAddress,
  type LocalModel,
  type LocalModelOptions,
  type LocalModelPreset,
  type LocalModelServer,
  type LocalModelsState
} from '@floti/core/types'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { TextInput } from '../Field'
import { BackIcon, CheckIcon, FolderIcon, PlusIcon, ServerIcon } from '../icons'
import { Menu } from '../Menu'
import { Group, Row, SettingsSheet, Stepper, useDraft, Verdict } from '../SettingsKit'
import { Switch } from '../Switch'
import { hostOf, type SettingsPaneProps } from './data'
import { HostedPage } from './HostedPage'
import type { LocalModelsData } from './localModelsData'
import { count, labelOf } from './rows'
import { TypedPathField } from './TypedPathField'

/**
 * Settings > Programs > Local models, of the picked computer: llama.cpp, the
 * computer it runs on, the models found, the folders they are looked for in and
 * the model servers the user runs.
 * A model's options take the page's place.
 */
export function LocalModelsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const host = hostOf(data)
  // A computer out of reach shows nothing it said before.
  const models = host.unknown === null ? data.localModels : undefined
  const [opened, setOpened] = useState<string | null>(null)
  /** The model whose options were left, whose button takes the keyboard back. */
  const [left, setLeft] = useState<string | null>(null)
  const model = models?.state.models.find((each) => each.id === opened)

  const onLook = useRef(models?.onLook)
  useEffect(() => {
    onLook.current = models?.onLook
  })
  const reached = models !== undefined
  // Files come and go while nobody looks.
  useEffect(() => {
    if (reached) onLook.current?.()
  }, [reached, host.id])

  if (models !== undefined && model !== undefined) {
    return (
      <ModelOptionsPage
        key={`${host.id} ${model.id}`}
        model={model}
        problem={models.problem}
        onSet={(options) => models.onSetOptions(model.id, options)}
        onBack={() => {
          setLeft(model.id)
          setOpened(null)
        }}
      />
    )
  }
  return (
    <HostedPage data={data} section="local-models">
      {models !== undefined && (
        <Overview
          models={models}
          hostName={host.name}
          returning={left}
          onReturned={() => setLeft(null)}
          onOptions={setOpened}
        />
      )}
    </HostedPage>
  )
}

interface OverviewProps {
  models: LocalModelsData
  hostName: string
  returning: string | null
  onReturned: () => void
  onOptions: (id: string) => void
}

/** Whether nothing is known yet: the host's first look is not done. */
const isFirstLook = ({ looking, models, folders, servers }: LocalModelsState): boolean =>
  looking && models.length === 0 && folders.length === 0 && (servers ?? []).length === 0

function Overview({ models, hostName, returning, onReturned, onOptions }: OverviewProps): JSX.Element {
  const { state, problem } = models
  const ready = state.program.standing.kind === 'ready'
  // A server's are run there: here it only says how many it has.
  const files = state.models.filter((model) => model.server === undefined)
  return (
    <>
      {problem !== null && <Problem text={problem} />}
      {isFirstLook(state) ? (
        <p data-local-looking role="status" className="text-body text-fg-muted">
          Looking…
        </p>
      ) : (
        <>
          {ready ? <Computer models={models} /> : <Download models={models} />}
          <Group name="local-found" title={ready ? 'Models' : 'Models found'}>
            {files.length === 0 ? (
              <p data-local-no-models className="flex min-h-[38px] items-center text-body text-fg-muted">
                No models found. Add a folder that has GGUF files.
              </p>
            ) : (
              <ul aria-label="Models" className="@container m-0 list-none p-0">
                {files.map((model) => (
                  <ModelRow
                    key={model.id}
                    model={model}
                    ready={ready}
                    takesKeyboard={returning === model.id}
                    onTookKeyboard={onReturned}
                    onOptions={() => onOptions(model.id)}
                    onUnload={() => models.onUnload(model.id)}
                  />
                ))}
              </ul>
            )}
            {state.partial && <p className="text-secondary text-fg-muted">Too many files. Some models may be missing.</p>}
          </Group>
          <Folders models={models} hostName={hostName} />
          {state.servers !== undefined && <Servers models={models} servers={state.servers} />}
        </>
      )}
    </>
  )
}

function Problem({ text }: { text: string }): JSX.Element {
  return (
    <div className="mb-3" role="alert">
      <Verdict tone="warn" text={text} data-local-problem />
    </div>
  )
}

/**
 * Locate, for a llama.cpp the user already has: the button, and what stands
 * under its row - the field where a path is typed, and why the last one was
 * refused. The folder is picked on this computer and typed for another.
 */
function useLocate({ onLocate, onChooseFolder }: LocalModelsData): { button: JSX.Element; below: ReactNode } {
  const [typing, setTyping] = useState(false)
  const [checking, setChecking] = useState(false)
  const [refused, setRefused] = useState<string | null>(null)
  const locate = (): void => {
    if (onChooseFolder === undefined) return setTyping((now) => !now)
    void onChooseFolder('llama.cpp folder').then(async (path) => {
      if (path === null) return
      setRefused(null)
      setChecking(true)
      setRefused(await onLocate(path))
      setChecking(false)
    })
  }
  return {
    button: (
      <Button kind="quiet" data-local-locate disabled={checking} aria-expanded={onChooseFolder === undefined ? typing : undefined} onClick={locate}>
        Locate
      </Button>
    ),
    below: (
      <>
        {typing && (
          <div className="pb-2">
            <TypedPathField label={labelOf('localModelProgram')} placeholder="Full folder path" action="Use" mark="data-local-program" onPath={onLocate} />
          </div>
        )}
        {refused !== null && (
          <p role="alert" data-local-locate-refused className="pb-2 text-meta break-words text-danger select-text">
            {refused}
          </p>
        )}
      </>
    )
  }
}

/** llama.cpp while it is not there: the download, how far it is, where it goes, and Locate. */
function Download({ models }: { models: LocalModelsData }): JSX.Element {
  const { state, onDownload, onStopDownload } = models
  const { standing, bytes, here, lost } = state.program
  const unavailable = standing.kind === 'unavailable'
  const downloading = standing.kind === 'downloading'
  const locate = useLocate(models)
  const gone = lost && <span className="block text-warn">llama.cpp is no longer at that place.</span>
  return (
    <Group name="local-program" title="llama.cpp" untitled>
      <Row
        label="llama.cpp"
        hint={
          unavailable ? (
            <>
              {gone}
              No download for this computer.
            </>
          ) : (
            <>
              {gone}
              <span className="flex flex-wrap items-center gap-x-3">
                <span>Needed to run model files.</span>
                {downloading ? (
                  <span className="flex items-center gap-2.5 tabular-nums">
                    <span
                      role="progressbar"
                      aria-label="llama.cpp download"
                      aria-valuemin={0}
                      aria-valuemax={bytes}
                      aria-valuenow={here}
                      className="flex h-0.5 w-[120px] overflow-hidden rounded-full bg-fill-strong"
                    >
                      <i className="rounded-full bg-fg" style={{ width: `${String(bytes === 0 ? 0 : (100 * here) / bytes)}%` }} />
                    </span>
                    {downloadedOf(here, bytes)}
                  </span>
                ) : (
                  bytes > 0 && <span className="tabular-nums">{here > 0 ? downloadedOf(here, bytes) : downloadSize(bytes)}</span>
                )}
              </span>
              {standing.kind === 'failed' && (
                <span role="alert" className="block break-words text-danger">
                  {standing.why}
                </span>
              )}
            </>
          )
        }
      >
        {downloading ? (
          <Button kind="quiet" className="-mr-2" onClick={onStopDownload}>
            Stop
          </Button>
        ) : (
          <>
            {locate.button}
            {!unavailable && (
              <Button kind="main" data-local-download onClick={onDownload}>
                {standing.kind === 'failed' ? 'Try again' : 'Download'}
              </Button>
            )}
          </>
        )}
      </Row>
      {!downloading && locate.below}
      {!unavailable && <ProgramFolder models={models} />}
    </Group>
  )
}

/** Where llama.cpp is downloaded to, and another folder for it. */
function ProgramFolder({ models }: { models: LocalModelsData }): JSX.Element {
  const { state, values, onChange, onChooseFolder } = models
  const [typing, setTyping] = useState(false)
  const busy = state.program.standing.kind === 'downloading'
  const change = (): void => {
    if (onChooseFolder === undefined) return setTyping((now) => !now)
    void onChooseFolder('llama.cpp folder').then((path) => {
      if (path !== null) void onChange({ localModelProgramFolder: path })
    })
  }
  return (
    <>
      <Row label="Download to">
        <span title={state.program.folder} className="min-w-0 truncate font-mono text-code text-fg-muted">
          {state.program.folder}
        </span>
        {!busy && values.localModelProgramFolder !== null && (
          <Button kind="quiet" onClick={() => void onChange({ localModelProgramFolder: null })}>
            Use default
          </Button>
        )}
        {!busy && (
          <Button kind="quiet" className="-mr-2" aria-label="Change download folder" aria-expanded={onChooseFolder === undefined ? typing : undefined} onClick={change}>
            Change
          </Button>
        )}
      </Row>
      {typing && !busy && (
        <div className="pb-2">
          <TypedPathField
            label={labelOf('localModelProgramFolder')}
            placeholder="Full folder path"
            action="Use"
            mark="data-local-program-folder"
            onPath={(path) =>
              onChange({ localModelProgramFolder: path }).then((refused) => {
                if (refused === null) setTyping(false)
                return refused
              })
            }
          />
        </div>
      )}
    </>
  )
}

/** The card and the memory models run on, and the llama.cpp they run with, unless it is one found on the `PATH`. */
function Computer({ models }: { models: LocalModelsData }): JSX.Element {
  const { program, preset } = models.state
  return (
    <Group name="local-computer" title="This computer">
      <CardRow models={models} />
      <MemoryRow models={models} />
      {program.located ? <LocatedRow models={models} /> : !program.own && <DownloadedRow models={models} />}
      {preset !== undefined && preset !== null && <PresetRow models={models} preset={preset} />}
    </Group>
  )
}

/** The preset file the user has for llama.cpp: chosen here, or named by that computer's environment. */
function PresetRow({ models, preset }: { models: LocalModelsData; preset: LocalModelPreset }): JSX.Element {
  const { onChange, onChooseFile } = models
  const [typing, setTyping] = useState(false)
  const use = async (path: string): Promise<string | null> => {
    const refused = await onChange({ localModelPreset: path })
    if (refused === null) setTyping(false)
    return refused
  }
  const choose = (): void => {
    if (onChooseFile === undefined) return setTyping((now) => !now)
    void onChooseFile('Preset file').then((path) => {
      if (path !== null) void use(path)
    })
  }
  return (
    <>
      <Row
        label={labelOf('localModelPreset')}
        hint={
          preset.problem === null ? undefined : (
            <span data-local-preset-problem className="break-words text-warn select-text">
              {preset.problem}
            </span>
          )
        }
      >
        {preset.path !== null && (
          <span data-local-preset title={preset.path} className="max-w-[320px] min-w-0 truncate font-mono text-code text-fg-muted">
            {preset.path}
          </span>
        )}
        {preset.own ? (
          <Button kind="quiet" className="-mr-2" aria-label="Stop using the preset file" onClick={() => void onChange({ localModelPreset: null })}>
            Stop using
          </Button>
        ) : (
          <Button kind="quiet" className="-mr-2" aria-label="Choose preset file" aria-expanded={onChooseFile === undefined ? typing : undefined} onClick={choose}>
            Choose
          </Button>
        )}
      </Row>
      {typing && !preset.own && (
        <div className="pb-2">
          <TypedPathField label={labelOf('localModelPreset')} placeholder="Full file path" action="Use" mark="data-local-preset-file" onPath={use} />
        </div>
      )}
    </>
  )
}

function LocatedRow({ models }: { models: LocalModelsData }): JSX.Element {
  const { state, onChange } = models
  const { version, folder } = state.program
  return (
    <Row label="llama.cpp">
      {version !== null && <span className="shrink-0 font-mono text-code text-fg-muted">{version}</span>}
      <span data-local-program-place title={folder} className="max-w-[320px] min-w-0 truncate font-mono text-code text-fg-muted">
        {folder}
      </span>
      <Button kind="quiet" className="-mr-2" onClick={() => void onChange({ localModelProgram: null })}>
        Stop using
      </Button>
    </Row>
  )
}

function DownloadedRow({ models }: { models: LocalModelsData }): JSX.Element {
  const { state, onRemoveProgram } = models
  const { version } = state.program
  const locate = useLocate(models)
  return (
    <>
      <Row label="llama.cpp">
        {version !== null && <span className="font-mono text-code text-fg-muted">{version}</span>}
        {locate.button}
        <Button kind="quiet-danger" className="-mr-2" aria-label="Remove llama.cpp" onClick={onRemoveProgram}>
          Remove
        </Button>
      </Row>
      {locate.below}
    </>
  )
}

function CardRow({ models }: { models: LocalModelsData }): JSX.Element {
  const { state, values, onChange } = models
  const { cards, card, cardKnown } = state.computer
  const [at, setAt] = useState<DOMRect | null>(null)
  const button = useRef<HTMLButtonElement>(null)
  const used = cards.find((each) => each.id === card)
  const chosen = values.localModelCard
  const said = !cardKnown ? 'Couldn’t check' : used !== undefined ? used.name : cards.length === 0 ? 'None found' : 'Processor only'
  const changes = cards.length > 0 || chosen !== 'automatic'
  return (
    <Row label={labelOf('localModelCard')}>
      <span data-local-card className="min-w-0 truncate text-body text-fg-muted">
        {said}
      </span>
      {used !== undefined && used.bytes !== null && <span className="ml-3 font-mono text-code text-fg-muted">{installedMemory(used.bytes)}</span>}
      {changes && (
        <Button
          ref={button}
          kind="quiet"
          className="-mr-2"
          aria-label="Change graphics card"
          aria-haspopup="listbox"
          aria-expanded={at !== null}
          onClick={(event) => setAt(at === null ? event.currentTarget.getBoundingClientRect() : null)}
        >
          Change
        </Button>
      )}
      {at !== null && (
        <Menu
          label={labelOf('localModelCard')}
          role="listbox"
          at={{ below: at }}
          anchorRef={button}
          entries={[
            { id: 'automatic', name: 'Automatic', memory: null },
            ...cards.map((each) => ({ id: each.id, name: each.name, memory: each.bytes })),
            { id: 'none', name: 'Processor only', memory: null }
          ].map(({ id, name, memory }) => ({
            kind: 'item' as const,
            id,
            label: name,
            checked: id === chosen,
            ...(memory !== null && { hint: installedMemory(memory) })
          }))}
          onSelect={(id) => {
            setAt(null)
            if (id !== chosen) void onChange({ localModelCard: id })
          }}
          onDismiss={() => setAt(null)}
        />
      )}
    </Row>
  )
}

function MemoryRow({ models }: { models: LocalModelsData }): JSX.Element {
  const { state, values, onChange } = models
  const { memory } = state.computer
  const limit = values.localModelMemoryLimit
  const [editing, setEditing] = useState(false)
  return (
    <>
      <Row label="Memory">
        <span data-local-memory className="font-mono text-code text-fg-muted">
          {memory === null ? 'Unknown' : installedMemory(memory)}
        </span>
        {limit !== null && <span className="text-secondary text-fg-muted">Limit {installedMemory(limit)}</span>}
        <Button kind="quiet" className="-mr-2" aria-label="Change memory limit" aria-expanded={editing} onClick={() => setEditing((now) => !now)}>
          Change
        </Button>
      </Row>
      {editing && (
        <Row label={labelOf('localModelMemoryLimit')}>
          <GigabytesField
            label={labelOf('localModelMemoryLimit')}
            value={limit}
            autoFocus
            onCommit={(next) => void onChange({ localModelMemoryLimit: next })}
          />
        </Row>
      )}
    </>
  )
}

const MODEL_COLUMNS = {
  ready: 'grid-cols-[minmax(0,1fr)_auto] @[520px]:grid-cols-[minmax(0,1fr)_60px_112px_72px] @[600px]:grid-cols-[minmax(0,1fr)_72px_126px_72px]',
  found: 'grid-cols-[minmax(0,1fr)_auto] @[520px]:grid-cols-[minmax(0,1fr)_60px_112px] @[600px]:grid-cols-[minmax(0,1fr)_72px_126px]'
}

function ModelRow({
  model,
  ready,
  takesKeyboard,
  onTookKeyboard,
  onOptions,
  onUnload
}: {
  model: LocalModel
  ready: boolean
  takesKeyboard: boolean
  onTookKeyboard: () => void
  onOptions: () => void
  onUnload: () => void
}): JSX.Element {
  const options = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (!takesKeyboard) return
    options.current?.focus()
    onTookKeyboard()
  }, [takesKeyboard, onTookKeyboard])
  return (
    <li data-local-model={model.id} className={cn('grid min-h-[38px] items-center gap-x-4', MODEL_COLUMNS[ready ? 'ready' : 'found'])}>
      <div className="flex min-w-0 flex-wrap items-center gap-x-3">
        <span title={model.name} className="truncate text-body text-fg">
          {model.name}
        </span>
        {model.standing === 'loaded' && (
          <>
            <span className="flex items-center gap-1.5 text-meta text-fg-muted">
              <CheckIcon width={12} height={12} className="text-fg" />
              Loaded
            </span>
            <Button kind="quiet" size="xs" aria-label={`Unload ${model.name}`} onClick={onUnload}>
              Unload
            </Button>
          </>
        )}
        {model.standing === 'loading' && (
          <span className="text-meta text-fg-muted tabular-nums">{model.progress === undefined ? 'Loading…' : `Loading ${String(model.progress)}%`}</span>
        )}
        {model.problem !== undefined && <span className="basis-full text-meta text-danger">{model.problem}</span>}
      </div>
      <span className="text-right font-mono text-code whitespace-nowrap text-fg-muted">{localModelSize(model.bytes)}</span>
      <span className="text-secondary text-fg-muted @[520px]:text-right">{LOCAL_MODEL_FIT[model.fit]}</span>
      {ready && (
        <Button ref={options} kind="quiet" className="-mr-2 justify-self-end" aria-label={`Options for ${model.name}`} onClick={onOptions}>
          Options
        </Button>
      )}
    </li>
  )
}

/** The folders looked in: those of other programs that are there, and every one the user added. */
function Folders({ models, hostName }: { models: LocalModelsData; hostName: string }): JSX.Element {
  const { state, values, onChange, onChooseFolder } = models
  const added = values.localModelFolders
  const full = added.length >= LOCAL_MODEL_FOLDERS_MAX
  const add = (path: string): Promise<string | null> =>
    added.some((each) => each.toLowerCase() === path.toLowerCase()) ? Promise.resolve(null) : onChange({ localModelFolders: [...added, path] })
  return (
    <Group
      name="local-folders"
      title={labelOf('localModelFolders')}
      aside={
        onChooseFolder !== undefined && (
          <Button
            kind="quiet"
            className="-mr-2"
            disabled={full}
            icon={<PlusIcon width={14} height={14} />}
            onClick={() =>
              void onChooseFolder('Add a model folder').then((path) => {
                if (path !== null) void add(path)
              })
            }
          >
            Add folder
          </Button>
        )
      }
    >
      {state.folders.length === 0 ? (
        <p className="flex min-h-[38px] items-center text-body text-fg-muted">No model folders.</p>
      ) : (
        <ul aria-label={labelOf('localModelFolders')} className="m-0 list-none p-0">
          {state.folders.map((folder) => (
            <li key={folder.path} data-local-folder={folder.path} className="flex min-h-[38px] items-center gap-2.5">
              <FolderIcon width={15} height={15} className="shrink-0 text-fg-muted" />
              <span title={folder.path} className="min-w-0 flex-1 truncate text-body text-fg">
                {folder.name}
              </span>
              {!folder.readable ? (
                <span className="text-secondary text-warn">Can’t be read</span>
              ) : (
                !folder.own && <span className="text-secondary text-fg-muted">{count(folder.models, 'model')}</span>
              )}
              {folder.own && (
                <Button
                  kind="quiet"
                  className="-mr-2"
                  aria-label={`Remove ${folder.name}`}
                  onClick={() => void onChange({ localModelFolders: added.filter((each) => each !== folder.path) })}
                >
                  Remove
                </Button>
              )}
            </li>
          ))}
        </ul>
      )}
      {onChooseFolder === undefined && !full && (
        <div className="py-1.5">
          <TypedPathField label={`Model folder on ${hostName}`} placeholder="Full folder path" action="Add" mark="data-local-add-folder" onPath={add} />
        </div>
      )}
    </Group>
  )
}

const SERVER_STANDING = { looking: 'Looking…', silent: 'Doesn’t answer', wantsKey: 'Wants a key' } as const

/** The model servers the user runs: those found on this computer, and every one the user added. */
function Servers({ models, servers }: { models: LocalModelsData; servers: readonly LocalModelServer[] }): JSX.Element {
  const { values, onChange } = models
  const [typing, setTyping] = useState(false)
  const added = values.localModelServers
  const full = added.length >= LOCAL_MODEL_SERVERS_MAX
  const add = async (typed: string): Promise<string | null> => {
    const address = modelServerAddress(typed)
    if (!areModelServers([address])) return 'Type an address, such as http://localhost:8000.'
    const refused = added.some((each) => isSameServer(each, address)) ? null : await onChange({ localModelServers: [...added, address] })
    if (refused === null) setTyping(false)
    return refused
  }
  return (
    <Group
      name="local-servers"
      title={labelOf('localModelServers')}
      aside={
        <Button
          kind="quiet"
          className="-mr-2"
          disabled={full}
          icon={<PlusIcon width={14} height={14} />}
          aria-expanded={typing}
          onClick={() => setTyping((now) => !now)}
        >
          Add server
        </Button>
      }
    >
      {servers.length > 0 && (
        <ul aria-label={labelOf('localModelServers')} className="m-0 list-none p-0">
          {servers.map(({ name, address, own, models: has, standing }) => (
            <li key={address} data-local-server={address} className="flex min-h-[38px] items-center gap-2.5">
              <ServerIcon width={15} height={15} className="shrink-0 text-fg-muted" />
              <span className="flex min-w-0 flex-1 items-baseline gap-3">
                <span title={name} className="min-w-0 truncate text-body text-fg">
                  {name}
                </span>
                {!address.replace(/\/+$/, '').endsWith(`//${name}`) && (
                  <span title={address} className="min-w-0 truncate font-mono text-code text-fg-muted">
                    {address}
                  </span>
                )}
              </span>
              {standing === 'answers' ? (
                <span className="shrink-0 text-secondary text-fg-muted">{count(has, 'model')}</span>
              ) : (
                <span className={`shrink-0 text-secondary ${standing === 'looking' ? 'text-fg-muted' : 'text-warn'}`}>
                  {SERVER_STANDING[standing]}
                </span>
              )}
              {own && (
                <Button
                  kind="quiet"
                  className="-mr-2"
                  aria-label={`Remove ${name}`}
                  onClick={() => void onChange({ localModelServers: added.filter((each) => each !== address) })}
                >
                  Remove
                </Button>
              )}
            </li>
          ))}
        </ul>
      )}
      {typing && !full && (
        <div className="py-1.5">
          <TypedPathField label="Server address" placeholder="http://localhost:8000" action="Add" mark="data-local-add-server" onPath={add} />
        </div>
      )}
    </Group>
  )
}

const AUTOMATIC: LocalModelOptions = { contextSize: null, cardLimit: null, memoryLimit: null, keepLoadedMinutes: null, extra: null }

/** The most minutes the stepper sets: a day. */
const KEEP_MOST = 24 * 60

const CONTEXT_MOST = 2 ** 32 - 1

/** How one model is run. Each setting left alone is the preset file's, else automatic. */
function ModelOptionsPage({
  model,
  problem,
  onSet,
  onBack
}: {
  model: LocalModel
  problem: string | null
  onSet: (options: LocalModelOptions | null) => void
  onBack: () => void
}): JSX.Element {
  const options = model.options ?? AUTOMATIC
  const set = (patch: Partial<LocalModelOptions>): void => {
    const next = { ...options, ...patch }
    onSet(Object.values(next).every((value) => value === null) ? null : next)
  }
  const back = useRef<HTMLButtonElement>(null)
  // The button that led here is gone, so the keyboard stands at the way back.
  useEffect(() => back.current?.focus(), [])
  const preset = model.preset ?? AUTOMATIC
  const usual = preset.keepLoadedMinutes ?? LOCAL_MODEL_KEEP_MINUTES
  const minutes = options.keepLoadedMinutes ?? usual
  const keeps = minutes > 0
  return (
    <SettingsSheet
      data-settings-section="local-models"
      data-local-options={model.id}
      title={model.name}
      above={
        <Button ref={back} kind="quiet" size="sm" icon={<BackIcon width={14} height={14} />} className="mb-1 -ml-2" onClick={onBack}>
          Local models
        </Button>
      }
      aside={
        <Button kind="quiet" className="-mr-2" disabled={model.options === null} onClick={() => onSet(null)}>
          Reset to defaults
        </Button>
      }
    >
      {problem !== null && <Problem text={problem} />}
      {model.problem !== undefined && <Problem text={model.problem} />}
      <Group name="local-option-memory" title="Memory" close>
        <Row label="Context size">
          <ContextField value={options.contextSize} unset={preset.contextSize} most={model.contextMax ?? CONTEXT_MOST} onCommit={(contextSize) => set({ contextSize })} />
        </Row>
        <LimitRow label="Graphics card limit" value={options.cardLimit} onCommit={(cardLimit) => set({ cardLimit })} />
        <LimitRow label="Memory limit" value={options.memoryLimit} onCommit={(memoryLimit) => set({ memoryLimit })} />
      </Group>
      <Group name="local-option-keep" title="After the last session">
        <Row label="Keep loaded">
          <Switch label="Keep loaded" on={keeps} onChange={(on) => set({ keepLoadedMinutes: !on ? (usual === 0 ? null : 0) : usual === 0 ? LOCAL_MODEL_KEEP_MINUTES : null })} />
        </Row>
        {keeps && (
          <Row label="Minutes">
            <Stepper
              label="Minutes"
              value={minutes}
              min={1}
              max={Math.max(KEEP_MOST, minutes)}
              onChange={(next) => set({ keepLoadedMinutes: next === usual ? null : next })}
            />
          </Row>
        )}
      </Group>
      <Group name="local-option-program" title="llama.cpp">
        <Row
          label="Extra options"
          hint={
            preset.extra === null ? undefined : (
              <span data-local-preset-extra className="break-words select-text">
                Preset file: <span className="font-mono text-code">{written(preset.extra)}</span>
              </span>
            )
          }
        >
          <ExtraField value={options.extra} onCommit={(extra) => set({ extra })} />
        </Row>
      </Group>
    </SettingsSheet>
  )
}

const FIELD_SMALL = 'h-[30px] text-right tabular-nums placeholder:font-sans'

/** A field written in, committed when it is left or on Enter; Escape puts back what it held. */
function CommitField({
  label,
  value,
  onCommit,
  onLeft,
  autoFocus,
  placeholder,
  className
}: {
  label: string
  value: string
  onCommit: (written: string) => void
  onLeft?: (() => void) | undefined
  autoFocus?: boolean | undefined
  placeholder?: string | undefined
  className: string
}): JSX.Element {
  const [draft, setDraft, reset] = useDraft(value)
  const commit = (): void => {
    if (draft !== value) {
      reset()
      onCommit(draft.trim())
    }
  }
  return (
    <TextInput
      mono
      aria-label={label}
      autoFocus={autoFocus}
      placeholder={placeholder}
      spellCheck={false}
      value={draft}
      className={className}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={() => {
        commit()
        onLeft?.()
      }}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit()
        if (event.key === 'Escape') reset()
      }}
    />
  )
}

/** Tokens; empty is `unset`, which the preset file gives, or automatic. */
function ContextField({ value, unset, most, onCommit }: { value: number | null; unset: number | null; most: number; onCommit: (value: number | null) => void }): JSX.Element {
  return (
    <CommitField
      label="Context size"
      placeholder={unset === null ? 'Automatic' : unset.toLocaleString('en-US')}
      value={value === null ? '' : value.toLocaleString('en-US')}
      className={cn(FIELD_SMALL, 'w-[110px]')}
      onCommit={(written) => {
        const tokens = Number(written.replaceAll(/[\s,]/g, ''))
        if (written === '') onCommit(null)
        else if (Number.isInteger(tokens) && tokens > 0) onCommit(Math.min(tokens, most))
      }}
    />
  )
}

/** A memory limit in gigabytes; empty is automatic. */
function GigabytesField({
  label,
  value,
  autoFocus,
  onCommit,
  onLeft
}: {
  label: string
  value: number | null
  autoFocus?: boolean | undefined
  onCommit: (bytes: number | null) => void
  onLeft?: (() => void) | undefined
}): JSX.Element {
  return (
    <span className="flex items-center gap-2">
      <CommitField
        label={`${label} in GB`}
        placeholder="Automatic"
        autoFocus={autoFocus}
        value={value === null ? '' : String(Math.round((value / 1024 ** 3) * 10) / 10)}
        className={cn(FIELD_SMALL, 'w-[92px]')}
        onLeft={onLeft}
        onCommit={(written) => {
          const gigabytes = Number(written)
          if (written === '') onCommit(null)
          else if (Number.isFinite(gigabytes) && gigabytes > 0) {
            onCommit(Math.min(LOCAL_MODEL_MEMORY.max, Math.max(LOCAL_MODEL_MEMORY.min, Math.round(gigabytes * 1024 ** 3))))
          }
        }}
      />
      <span className="text-body text-fg-muted">GB</span>
    </span>
  )
}

/** A limit that reads Automatic until it is pressed. */
function LimitRow({ label, value, onCommit }: { label: string; value: number | null; onCommit: (bytes: number | null) => void }): JSX.Element {
  const [editing, setEditing] = useState(false)
  let control: ReactNode
  if (value === null && !editing) {
    control = (
      <Button kind="quiet" className="-mr-2" aria-label={`${label}: Automatic`} onClick={() => setEditing(true)}>
        Automatic
      </Button>
    )
  } else {
    control = <GigabytesField label={label} value={value} autoFocus={editing} onCommit={onCommit} onLeft={() => setEditing(false)} />
  }
  return <Row label={label}>{control}</Row>
}

const WORD = /"([^"]*)"|(\S+)/g

/** llama.cpp's own options, word for word; quotes keep a space inside a word. */
const wordsOf = (written: string): string[] => [...written.matchAll(WORD)].map(([, quoted, plain]) => quoted ?? plain!)

const written = (words: readonly string[]): string => words.map((word) => (/\s/.test(word) || word === '' ? `"${word}"` : word)).join(' ')

function ExtraField({ value, onCommit }: { value: string[] | null; onCommit: (words: string[] | null) => void }): JSX.Element {
  return (
    <CommitField
      label="Extra options"
      placeholder="None"
      value={value === null ? '' : written(value)}
      className="h-[30px] w-[220px] placeholder:font-sans"
      onCommit={(text) => {
        const words = wordsOf(text)
        onCommit(words.length === 0 ? null : words)
      }}
    />
  )
}
