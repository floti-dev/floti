import { useState, type JSX, type ReactNode } from 'react'
import { listedPiTools, piToolState, withPiTool, type AgentProblem, type InstalledBackend } from '@floti/core/types'
import { cn } from '../lib/cn'
import { Button } from './Button'
import { FIELD, FIELD_LABEL, TextInput } from './Field'
import { CaretIcon, PlusIcon } from './icons'
import { ListWell } from './ListWell'
import { ModelsPicker } from './ModelPicker'
import { SectionLabel } from './SectionLabel'

type List = 'extensions' | 'tools' | 'models'

export interface PiOptionFieldsProps {
  /** Pi as the host has it, for its models and installed packages; null where the host has not said. */
  program: InstalledBackend | null
  extensions: readonly string[]
  /** `+name` and `-name`, as they are saved; the form never shows the signs. */
  tools: readonly string[]
  models: readonly string[]
  onExtensions: (extensions: string[]) => void
  onTools: (tools: string[]) => void
  onModels: (models: string[]) => void
  /** What the host refused in a role's file. */
  problems?: Readonly<Record<List, readonly AgentProblem[]>> | undefined
  readOnly?: boolean | undefined
}

/**
 * Pi's own options in a profile's form and a role's: what its launches load
 * beside the user's extensions, the tools they turn on or off, and the models
 * they cycle through. Only a form whose program is Pi shows them, folded
 * under one label until one is set: most people never set any. Setting one
 * from elsewhere, a role's source say, unfolds them too, and a problem with
 * one keeps them in sight.
 */
export function PiOptionFields({
  program,
  extensions,
  tools,
  models,
  onExtensions,
  onTools,
  onModels,
  problems,
  readOnly = false
}: PiOptionFieldsProps): JSX.Element {
  const suggested = readOnly ? [] : (program?.packages ?? []).filter((each) => !extensions.includes(each))
  const set = extensions.length + tools.length + models.length > 0
  const [wasSet, setWasSet] = useState(set)
  const [unfolded, setUnfolded] = useState(set)
  if (set !== wasSet) {
    setWasSet(set)
    if (set) setUnfolded(true)
  }
  const open = unfolded || Object.values(problems ?? {}).some((each) => each.length > 0)
  return (
    <div data-pi-options role="group" aria-label="Pi options" className="flex min-w-0 flex-col gap-1.5">
      <SectionLabel fold={{ folded: !open, onToggle: () => setUnfolded(!open) }} className="px-0">
        Pi options
      </SectionLabel>
      {open && (
        <div className="flex flex-col gap-4">
          <Part label="Extensions" problems={problems?.extensions}>
            <ListWell
              data-agent-field="pi_extensions"
              label="Add an extension"
              placeholder="Path, npm: or git:"
              items={extensions}
              onChange={onExtensions}
              readOnly={readOnly}
              invalid={(problems?.extensions.length ?? 0) > 0}
            />
            {suggested.length > 0 && (
              <div role="group" aria-label="Installed packages" className="-mx-1 mt-1.5 flex max-h-[76px] flex-wrap gap-1 overflow-y-auto">
                {suggested.map((each) => (
                  <Button
                    key={each}
                    kind="quiet"
                    size="xs"
                    icon={<PlusIcon width={10} height={10} className="shrink-0" />}
                    title={each}
                    aria-label={`Add ${each}`}
                    onClick={() => onExtensions([...extensions, each])}
                    className="max-w-full font-mono"
                  >
                    <span className="min-w-0 truncate">{each}</span>
                  </Button>
                ))}
              </div>
            )}
          </Part>
          <Part label="Tools" problems={problems?.tools}>
            <Tools tools={tools} onChange={onTools} readOnly={readOnly} />
          </Part>
          <Part label="Models to cycle" problems={problems?.models}>
            <ModelsPicker
              label="Models to cycle"
              program={program}
              value={models}
              onChange={onModels}
              disabled={readOnly}
              invalid={(problems?.models.length ?? 0) > 0}
            />
            {models.length > 1 && (
              <ol aria-label="Models, in order" className="mt-1.5 flex flex-col gap-0.5 font-mono text-meta text-fg-muted">
                {models.map((model) => (
                  <li key={model} className="truncate" title={model}>
                    {model}
                  </li>
                ))}
              </ol>
            )}
          </Part>
        </div>
      )}
    </div>
  )
}

function Part({
  label,
  problems = [],
  children
}: {
  label: string
  problems?: readonly AgentProblem[] | undefined
  children: ReactNode
}): JSX.Element {
  return (
    <div role="group" aria-label={label} className="min-w-0">
      <span className={cn(FIELD_LABEL, 'mb-1.5')}>{label}</span>
      {children}
      {problems.map((problem) => (
        <span key={`${String(problem.line ?? '')}${problem.message}`} data-field-problem className="mt-[5px] block text-meta text-danger">
          {problem.message}
        </span>
      ))}
    </div>
  )
}

/** Each tool on, off or as Pi has it, and a place to name one of an extension's. */
function Tools({
  tools,
  onChange,
  readOnly
}: {
  tools: readonly string[]
  onChange: (tools: string[]) => void
  readOnly: boolean
}): JSX.Element {
  const [typed, setTyped] = useState('')
  const add = (): void => {
    // A sign typed from habit says what it says to Pi.
    const [, sign, name] = /^([+-]?)([^\s,+-][^\s,]*)$/.exec(typed.trim()) ?? []
    if (name === undefined) return
    onChange(withPiTool(tools, name, sign === '-' ? 'off' : 'on'))
    setTyped('')
  }
  return (
    <div className="grid grid-cols-2 gap-x-6 gap-y-1">
      {listedPiTools(tools).map((name) => (
        <div key={name} data-pi-tool={name} className="flex h-7 min-w-0 items-center gap-2">
          <span title={name} className="min-w-0 flex-1 truncate font-mono text-meta text-fg">
            {name}
          </span>
          <span className="relative w-[92px] shrink-0">
            <select
              aria-label={`Tool ${name}`}
              value={piToolState(tools, name) ?? ''}
              disabled={readOnly}
              onChange={(e) => {
                const state = e.target.value
                onChange(withPiTool(tools, name, state === 'on' || state === 'off' ? state : null))
              }}
              className={cn(FIELD, 'h-7 appearance-none pr-6 pl-2 text-meta')}
            >
              <option value="">Default</option>
              <option value="on">On</option>
              <option value="off">Off</option>
            </select>
            <CaretIcon
              width={9}
              height={9}
              className="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 rotate-90 text-fg-muted"
            />
          </span>
        </div>
      ))}
      {!readOnly && (
        <TextInput
          mono
          aria-label="Add a tool"
          placeholder="Another tool"
          value={typed}
          spellCheck={false}
          onChange={(e) => setTyped(e.target.value)}
          onBlur={add}
          onKeyDown={(e) => {
            if (e.key !== 'Enter') return
            e.preventDefault()
            add()
          }}
          className="h-7 px-2 text-meta placeholder:font-sans"
        />
      )}
    </div>
  )
}
