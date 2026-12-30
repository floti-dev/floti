import type { JSX } from 'react'
import { useState } from 'react'
import {
  PI_APIS,
  type PiPreset,
  type PiProbed,
  type PiProbeRequest,
  type PiServer,
  type PiServerDraft,
  type PiServerModel
} from '@floti/core/types'
import { Button } from './Button'
import { Checkbox } from './Checkbox'
import { DialogFooter, DialogHeader, DialogProblem } from './DialogParts'
import { Field, TextInput } from './Field'
import { ServerIcon } from './icons'
import { Overlay } from './Overlay'
import { Picker } from './Picker'

type KeyKind = 'none' | 'variable' | 'command' | 'keep'

/** One model of the form: ticked ones are the server's. */
interface ModelRow {
  id: string
  on: boolean
  context: string
  output: string
  reasoning: boolean
}

export interface PiServerDialogProps {
  /** The server being changed; null for a new one. */
  server: PiServer | null
  presets: readonly PiPreset[]
  /** Asks the server for its models, from the host: them, or why there are none. */
  onProbe: (request: PiProbeRequest) => Promise<PiProbed | string>
  /** Saves it: null once it is, else why not. */
  onSave: (draft: PiServerDraft) => Promise<string | null>
  onClose: () => void
}

const rowOf = (model: PiServerModel, on: boolean): ModelRow => ({
  id: model.id,
  on,
  context: model.contextWindow === null ? '' : String(model.contextWindow),
  output: model.maxTokens === null ? '' : String(model.maxTokens),
  reasoning: model.reasoning
})

const isTokens = (typed: string): boolean => typed === '' || (/^\d{1,9}$/.test(typed) && Number(typed) > 0)

const tokensOf = (typed: string): number | null => (typed === '' ? null : Number(typed))

/**
 * The rows with what a server said of its models: a window it knows fills an
 * empty one, and never one that was typed.
 */
function withFound(rows: readonly ModelRow[], found: readonly PiServerModel[], on: boolean): ModelRow[] {
  const known = rows.map((row) => {
    const model = found.find(({ id }) => id === row.id)
    return row.context === '' && model?.contextWindow != null ? { ...row, context: String(model.contextWindow) } : row
  })
  return [...known, ...found.filter(({ id }) => !rows.some((row) => row.id === id)).map((model) => rowOf(model, on))]
}

/**
 * Adding a server to Pi, or changing one. Its key is never typed here: a
 * variable or a command gives it, and one written in Pi's own file is only
 * said to be there.
 */
export function PiServerDialog({ server, presets, onProbe, onSave, onClose }: PiServerDialogProps): JSX.Element {
  const [preset, setPreset] = useState<PiPreset | null>(server === null ? (presets[0] ?? null) : null)
  const [name, setName] = useState(server?.name ?? preset?.name ?? '')
  const [baseUrl, setBaseUrl] = useState(server?.baseUrl ?? preset?.baseUrl ?? '')
  const [api, setApi] = useState(server?.api ?? preset?.api ?? '')
  const had = server?.key ?? { kind: 'none' }
  const [keyKind, setKeyKind] = useState<KeyKind>(had.kind === 'set' || had.kind === 'command' ? 'keep' : had.kind)
  const [variable, setVariable] = useState(had.kind === 'variable' ? had.name : '')
  const [command, setCommand] = useState('')
  const [developerRole, setDeveloperRole] = useState(server?.developerRole ?? preset?.developerRole ?? false)
  const [reasoningEffort, setReasoningEffort] = useState(server?.reasoningEffort ?? preset?.reasoningEffort ?? false)
  const [rows, setRows] = useState<ModelRow[]>(() => (server?.models ?? []).map((model) => rowOf(model, true)))
  const [typed, setTyped] = useState('')
  const [busy, setBusy] = useState<'asking' | 'saving' | null>(null)
  const [problem, setProblem] = useState<string | null>(null)

  const choosePreset = (id: string): void => {
    const next = presets.find((each) => each.id === id)
    if (next === undefined) return
    // What was typed over the last one's stays.
    if (name === '' || name === preset?.name) setName(next.id === 'other' ? '' : next.name)
    if (baseUrl === '' || baseUrl === preset?.baseUrl) setBaseUrl(next.baseUrl)
    setApi(next.api)
    setDeveloperRole(next.developerRole)
    setReasoningEffort(next.reasoningEffort)
    setPreset(next)
  }

  /** Null leaves it as it is, also where a server has none. */
  const key =
    keyKind === 'keep' || (server !== null && keyKind === 'none' && had.kind === 'none') ? null : keyKind === 'variable' ? `$${variable.trim().replace(/^\$/, '')}` : keyKind === 'command' ? `!${command.trim().replace(/^!/, '')}` : ''
  const hasKey = keyKind === 'variable' ? key !== '$' : keyKind === 'command' ? key !== '!' : true
  const id = server?.id ?? null

  const find = async (): Promise<void> => {
    setBusy('asking')
    setProblem(null)
    const answer = await onProbe({ id, baseUrl, api, key })
    setBusy(null)
    if (typeof answer === 'string') {
      setProblem(answer)
      return
    }
    // An address that is shown without its password is left as it is.
    if (server === null) setBaseUrl(answer.baseUrl)
    if (answer.models.length === 0) setProblem('No models on this server.')
    setRows((current) => withFound(current, answer.models, server === null))
  }

  const change = (at: number, patch: Partial<ModelRow>): void =>
    setRows((current) => current.map((row, index) => (index === at ? { ...row, ...patch } : row)))

  const addTyped = (): void => {
    const model = typed.trim()
    if (model === '') return
    setRows((current) =>
      withFound(current, [{ id: model, contextWindow: null, maxTokens: null, reasoning: false }], true).map((row) =>
        row.id === model ? { ...row, on: true } : row
      )
    )
    setTyped('')
  }

  const tokensRight = rows.every((row) => !row.on || (isTokens(row.context) && isTokens(row.output)))
  const ready = busy === null && name.trim() !== '' && baseUrl.trim() !== '' && hasKey && tokensRight

  const save = async (): Promise<void> => {
    if (!ready) return
    setBusy('saving')
    setProblem(null)
    const refused = await onSave({
      id,
      name,
      baseUrl,
      api,
      key,
      developerRole,
      reasoningEffort,
      models: rows
        .filter((row) => row.on)
        .map((row) => ({
          id: row.id,
          contextWindow: tokensOf(row.context),
          maxTokens: tokensOf(row.output),
          reasoning: row.reasoning
        }))
    })
    setBusy(null)
    if (refused === null) onClose()
    else setProblem(refused)
  }

  const title = server === null ? 'Add server' : `Edit ${server.name}`
  const apis = PI_APIS.some((each) => each.id === api) || api === '' ? PI_APIS : [...PI_APIS, { id: api, name: api }]

  return (
    <Overlay aria-label={title} data-pi-server-dialog className="max-w-[620px]" onDismiss={onClose}>
      <DialogHeader icon={<ServerIcon width={14} height={14} />} title={title} onClose={onClose} />
      <div className="min-h-0 flex-1 overflow-y-auto px-[22px] pt-4 pb-1">
        <div className="grid gap-x-4 gap-y-[14px] min-[560px]:grid-cols-2">
          {server === null && (
            <Field label="Server type">
              {(control) => (
                <Picker {...control} value={preset?.id ?? ''} onChange={choosePreset} data-pi-preset>
                  {presets.map((each) => (
                    <option key={each.id} value={each.id}>
                      {each.name}
                    </option>
                  ))}
                </Picker>
              )}
            </Field>
          )}
          <Field label="Name">
            {(control) => (
              <TextInput {...control} data-pi-server-name value={name} onChange={(event) => setName(event.target.value)} />
            )}
          </Field>
          <Field label="Address">
            {(control) => (
              <TextInput
                {...control}
                mono
                spellCheck={false}
                data-pi-server-address
                placeholder="http://localhost:8000/v1"
                value={baseUrl}
                onChange={(event) => setBaseUrl(event.target.value)}
              />
            )}
          </Field>
          <Field label="API">
            {(control) => (
              <Picker {...control} value={api} onChange={setApi} data-pi-server-api>
                {server?.api === '' && <option value="">Default</option>}
                {apis.map((each) => (
                  <option key={each.id} value={each.id}>
                    {each.name}
                  </option>
                ))}
              </Picker>
            )}
          </Field>
          <Field label="API key">
            {(control) => (
              <Picker {...control} value={keyKind} onChange={(kind) => setKeyKind(kind as KeyKind)} data-pi-server-key>
                <option value="none">None</option>
                {(had.kind === 'set' || had.kind === 'command') && (
                  <option value="keep">{had.kind === 'set' ? 'Keep saved key' : 'Keep current command'}</option>
                )}
                <option value="variable">Environment variable</option>
                <option value="command">{had.kind === 'command' ? 'Change command' : 'Command'}</option>
              </Picker>
            )}
          </Field>
          {keyKind === 'variable' && (
            <Field label="Variable name">
              {(control) => (
                <TextInput
                  {...control}
                  mono
                  spellCheck={false}
                  data-pi-server-variable
                  placeholder="LAB_API_KEY"
                  value={variable}
                  onChange={(event) => setVariable(event.target.value)}
                />
              )}
            </Field>
          )}
          {keyKind === 'command' && (
            <Field label="Command that prints the key">
              {(control) => (
                <TextInput
                  {...control}
                  mono
                  spellCheck={false}
                  data-pi-server-command
                  placeholder="pass show lab"
                  value={command}
                  onChange={(event) => setCommand(event.target.value)}
                />
              )}
            </Field>
          )}
        </div>

        <fieldset className="mt-5">
          <legend className="sr-only">Models</legend>
          <div className="flex items-center gap-2 pb-1.5">
            <span className="flex-1 text-label text-fg-muted">Models</span>
            <Button data-pi-find-models disabled={busy !== null || baseUrl.trim() === '' || !hasKey} onClick={() => void find()}>
              {busy === 'asking' ? 'Looking for models…' : 'Find models'}
            </Button>
          </div>
          {rows.length > 0 && (
            <div className="grid max-h-[260px] grid-cols-[minmax(0,1fr)_84px_84px_64px] items-center gap-x-2 gap-y-1 overflow-y-auto">
              <span />
              <span className="text-meta text-fg-subtle">Context</span>
              <span className="text-meta text-fg-subtle">Output</span>
              <span className="text-center text-meta text-fg-subtle">Reasoning</span>
              {rows.map((row, at) => (
                <div key={row.id} className="contents" data-pi-model={row.id}>
                  <label className="flex min-w-0 items-center gap-2 py-1">
                    <Checkbox checked={row.on} onChange={() => change(at, { on: !row.on })} label={row.id} mark="data-pi-model-on" />
                    <span className="min-w-0 truncate font-mono text-meta text-fg" title={row.id}>
                      {row.id}
                    </span>
                  </label>
                  <Tokens label={`Context of ${row.id}`} default="128000" value={row.context} disabled={!row.on} onChange={(context) => change(at, { context })} />
                  <Tokens label={`Output of ${row.id}`} default="16384" value={row.output} disabled={!row.on} onChange={(output) => change(at, { output })} />
                  <span className="grid justify-items-center">
                    <Checkbox
                      checked={row.reasoning}
                      disabled={!row.on}
                      onChange={() => change(at, { reasoning: !row.reasoning })}
                      label={`Reasoning of ${row.id}`}
                      mark="data-pi-model-reasoning"
                    />
                  </span>
                </div>
              ))}
            </div>
          )}
          <TextInput
            mono
            spellCheck={false}
            aria-label="Add model by ID"
            placeholder="Add model by ID"
            data-pi-add-model
            className="mt-1.5 placeholder:font-sans"
            value={typed}
            onChange={(event) => setTyped(event.target.value)}
            onBlur={addTyped}
            onKeyDown={(event) => {
              if (event.key !== 'Enter') return
              event.preventDefault()
              addTyped()
            }}
          />
        </fieldset>

        {api !== 'anthropic-messages' && (
          <fieldset className="mt-4">
            <legend className="mb-1 text-label text-fg-muted">Supported features</legend>
            <label className="flex items-center gap-2 py-1 text-secondary text-fg">
              <Checkbox checked={developerRole} onChange={() => setDeveloperRole((on) => !on)} label="Developer role" mark="data-pi-developer-role" />
              Developer role
            </label>
            <label className="flex items-center gap-2 py-1 text-secondary text-fg">
              <Checkbox checked={reasoningEffort} onChange={() => setReasoningEffort((on) => !on)} label="Reasoning effort" mark="data-pi-reasoning-effort" />
              Reasoning effort
            </label>
          </fieldset>
        )}
        {problem !== null && <DialogProblem>{problem}</DialogProblem>}
      </div>
      <DialogFooter>
        <Button kind="quiet" onClick={onClose}>
          Cancel
        </Button>
        <Button kind="main" data-pi-server-save disabled={!ready} onClick={() => void save()}>
          {server === null ? 'Add' : 'Save'}
        </Button>
      </DialogFooter>
    </Overlay>
  )
}

function Tokens({
  label,
  default: byDefault,
  value,
  disabled,
  onChange
}: {
  label: string
  default: string
  value: string
  disabled: boolean
  onChange: (typed: string) => void
}): JSX.Element {
  return (
    <TextInput
      mono
      inputMode="numeric"
      aria-label={label}
      aria-invalid={isTokens(value) ? undefined : true}
      placeholder={byDefault}
      value={value}
      disabled={disabled}
      onChange={(event) => onChange(event.target.value.trim())}
      className="h-7 px-1.5 text-right text-meta"
    />
  )
}
