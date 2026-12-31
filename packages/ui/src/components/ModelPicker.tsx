import type { JSX, KeyboardEvent, RefObject } from 'react'
import { useContext, useEffect, useId, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import {
  FAVORITES,
  foldGroups,
  listedLocalModels,
  LOCAL_GROUP,
  needsLlamaCpp,
  isHostModel,
  modelList,
  modelName,
  modelRows,
  rowToStartOn,
  type ListedLocal,
  type ListedModels,
  type ModelChoice,
  type ModelGroup,
  type ModelList
} from '@floti/core/types'
import { cn } from '../lib/cn'
import { useOwnWindow } from '../lib/ownWindow'
import { POPUP_DROP, POPUP_MARGIN, usePopup } from '../lib/popup'
import { Search } from './Field'
import { CaretIcon } from './icons'
import { LocalModelsContext } from './LocalModelsContext'
import { ModelProvidersContext } from './ModelProvidersContext'
import { SectionLabel } from './SectionLabel'

interface PickerProps {
  id?: string | undefined
  /** Its name, where no label element gives it one. */
  label?: string | undefined
  /** The program whose models it offers, or null where the host has not said: then only Default and what is typed. */
  program: ListedModels | null
  /** 34 high in a form, 30 in a row of pickers, 28 in a table. */
  size?: 'md' | 'sm' | 'xs' | undefined
  disabled?: boolean | undefined
  invalid?: boolean | undefined
  className?: string | undefined
  'data-agent-model'?: string | undefined
}

export interface ModelPickerProps extends PickerProps {
  /** The chosen model's id, or null for the program's default. */
  value: string | null
  onChange: (model: string | null) => void
}

export interface ModelsPickerProps extends PickerProps {
  /** The chosen models' ids, in the order they were chosen; none leaves them to the program. */
  value: readonly string[]
  onChange: (models: string[]) => void
}

const SIZE = {
  md: 'h-[34px] pr-7 pl-2.5 text-[13px]',
  sm: 'h-[30px] pr-7 pl-[9px] text-[13px]',
  xs: 'h-7 pr-6 pl-2 text-meta'
} as const

/** What it opened with: where the field is, in a window of what size, and the letter that opened it. */
interface Opened {
  below: DOMRect
  viewport: { width: number; height: number }
  typed: string
}

/**
 * The one way to choose a model (DESIGN.md 4, "Model picker"): a field that
 * opens a list with the program's default, the favorites and each provider's
 * models, searched as it is typed in. `modelRows` and `foldGroups` in core say
 * what is listed and what of it folds, for the phone too.
 *
 * For a program a provider is connected in, the list ends with the way there
 * (`ModelProvidersContext`).
 *
 * The field is a combobox: the arrows, a letter, Space and Enter open it. A
 * form that sends itself on Enter may take that key first.
 */
export function ModelPicker({ value, onChange, ...rest }: ModelPickerProps): JSX.Element {
  const local = useContext(LocalModelsContext)
  return (
    <PickerField
      {...rest}
      local={local === null ? null : listedLocalModels(local.state)}
      chosen={value === null ? [] : [value]}
      several={false}
      {...(rest.program?.localModels === true && local !== null && { onOpen: local.onOpen })}
      onTake={(model) => {
        // Without llama.cpp a model of a file cannot run: its page is where that is fetched.
        const onSetUp = local !== null && model !== null && needsLlamaCpp(local.state, model) ? local.onSetUp : null
        if (onSetUp !== null && rest.program?.localModels === true && isHostModel(model, rest.program, local?.state.models)) onSetUp()
        else if (model !== value) onChange(model)
      }}
    />
  )
}

/**
 * The same picker for several models: a row is chosen and let go of with the
 * list staying open, and there is no Default to choose, only none.
 */
export function ModelsPicker({ value, onChange, ...rest }: ModelsPickerProps): JSX.Element {
  return (
    <PickerField
      {...rest}
      chosen={value}
      several
      onTake={(model) => {
        if (model === null) return
        onChange(value.includes(model) ? value.filter((each) => each !== model) : [...value, model])
      }}
    />
  )
}

function PickerField({
  id,
  label,
  program,
  local = null,
  chosen,
  several,
  onOpen,
  onTake,
  size = 'md',
  disabled = false,
  invalid = false,
  className,
  'data-agent-model': agentModel
}: PickerProps & {
  /** The host's local models; several at once are never chosen from them. */
  local?: ListedLocal | null
  chosen: readonly string[]
  several: boolean
  onOpen?: () => void
  onTake: (model: string | null) => void
}): JSX.Element {
  const view = useOwnWindow()
  const listId = useId()
  const fieldRef = useRef<HTMLButtonElement>(null)
  const [opened, setOpened] = useState<Opened | null>(null)
  const list = modelList(program, local)
  const providers = useContext(ModelProvidersContext)
  const connect = providers?.onConnect ?? null
  const connects = program?.connectsProviders === true ? program.id : undefined

  const open = (typed = ''): void => {
    const field = fieldRef.current
    if (field === null) return
    providers?.onOpen()
    onOpen?.()
    const viewport = { width: view.innerWidth, height: view.innerHeight }
    setOpened({ below: field.getBoundingClientRect(), viewport, typed })
  }
  const close = (): void => {
    setOpened(null)
    fieldRef.current?.focus({ preventScroll: true })
  }
  /**
   * A press elsewhere, or the window changing under the list. Another window
   * taking the keyboard, to copy a model's id say, leaves the list as it is:
   * it has the keyboard again when the user is back.
   */
  const leave = (): void => {
    const { document: within, innerWidth, innerHeight } = view
    const resized = opened?.viewport.width !== innerWidth || opened.viewport.height !== innerHeight
    if (!within.hasFocus() && !resized) return
    // A page in a frame that was pressed has the keyboard already; anything
    // else that was pressed takes it from the field after this.
    if (within.activeElement?.tagName === 'IFRAME') setOpened(null)
    else close()
  }

  return (
    <span className={cn('relative block', className)}>
      <button
        ref={fieldRef}
        type="button"
        id={id}
        role="combobox"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={opened !== null}
        aria-controls={opened === null ? undefined : listId}
        aria-invalid={invalid || undefined}
        disabled={disabled}
        value={chosen.join(', ')}
        title={chosen.length === 0 ? undefined : chosen.join('\n')}
        data-agent-model={agentModel}
        onClick={() => (opened === null ? open() : close())}
        onKeyDown={(event) => {
          if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            event.preventDefault()
            open()
          } else if (isLetter(event) && event.key !== ' ') {
            event.preventDefault()
            open(event.key)
          }
        }}
        className={cn('field block w-full min-w-0 truncate text-left focus:outline-none', SIZE[size])}
      >
        {chosen.length > 1 ? `${String(chosen.length)} models` : modelName(list, chosen[0] ?? null)}
      </button>
      <CaretIcon
        width={9}
        height={9}
        className="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 rotate-90 text-fg-muted"
      />
      {opened !== null && (
        <ModelPopup
          listId={listId}
          list={list}
          chosen={chosen}
          several={several}
          opened={opened}
          fieldRef={fieldRef}
          onChoose={(model) => {
            if (!several) close()
            onTake(model)
          }}
          onClose={close}
          onLeave={leave}
          onConnect={connect === null || connects === undefined ? null : () => connect(connects)}
        />
      )}
    </span>
  )
}

/** A key that writes something. */
function isLetter(event: KeyboardEvent): boolean {
  return event.key.length === 1 && !event.ctrlKey && !event.altKey && !event.metaKey
}

/** The last row of a list with no search: it brings the search up, to type a model the program does not list. */
const OTHER = 'other'
/** The row after every other, where a provider can be connected. */
const CONNECT = 'connect'

/** As tall as a list gets: one with a search, and a short one. */
const TALLEST = { searched: 380, short: 420 } as const

/**
 * The side of the field a list stands on, and the room it has there. The side
 * is settled once, by the list with nothing typed: what is found while typing
 * is shorter, and would send it from one side to the other. It hangs from the
 * edge at the field, so it stays against it at any height.
 */
type Side = { top: number; room: number } | { bottom: number; room: number }

function sideOf({ below, viewport }: Opened, fitsBelow: boolean): Side {
  const under = viewport.height - below.bottom - POPUP_DROP - POPUP_MARGIN
  const over = below.top - POPUP_DROP - POPUP_MARGIN
  return fitsBelow || under >= over
    ? { top: below.bottom + POPUP_DROP, room: under }
    : { bottom: viewport.height - below.top + POPUP_DROP, room: over }
}

/** A row: a model, a provider's to open and close, or one that does something else. */
type Row = { key: string; group: number } & (
  | { choice: ModelChoice }
  | { choice: null; label: string; fold?: { name: string; open: boolean; count: number } }
)

const providerKey = (name: string): string => `provider:${name}`

function ModelPopup({
  listId,
  list,
  chosen,
  several,
  opened,
  fieldRef,
  onChoose,
  onClose,
  onLeave,
  onConnect
}: {
  listId: string
  list: ModelList
  chosen: readonly string[]
  several: boolean
  opened: Opened
  fieldRef: RefObject<HTMLButtonElement | null>
  onChoose: (model: string | null) => void
  /** Closed by a key: the keyboard goes back to the field. */
  onClose: () => void
  /** A press elsewhere, or the window left or resized. */
  onLeave: () => void
  onConnect: (() => void) | null
}): JSX.Element {
  const view = useOwnWindow()
  const popupRef = useRef<HTMLDivElement>(null)
  const listRef = useRef<HTMLDivElement>(null)
  const searchRef = useRef<HTMLInputElement>(null)
  const [typed, setTyped] = useState(opened.typed)
  const [askedToSearch, setSearching] = useState(opened.typed !== '')
  const searching = askedToSearch || list.searchable
  /** The row the keys or the pointer moved to, until something else is typed. */
  const [moved, setMoved] = useState<string | null>(null)
  /** The providers opened and closed since it opened, and what was chosen as it did. */
  const [toggled, setToggled] = useState<ReadonlyMap<string, boolean>>(() => new Map())
  const [startedWith] = useState(chosen)
  const place = usePopup({ ref: popupRef, at: opened, anchorRef: fieldRef, onDismiss: onLeave })
  const placed = place !== null
  const [side, setSide] = useState<Side | null>(null)
  // A list that can open further needs the room of its tallest, not of what it shows now.
  const folds = foldGroups(list, list.groups, '', startedWith, toggled).some(({ open }) => open !== undefined)
  if (place !== null && side === null) {
    const under = opened.viewport.height - opened.below.bottom - POPUP_DROP - POPUP_MARGIN
    setSide(sideOf(opened, place.top >= opened.below.bottom && (!folds || under >= TALLEST.searched)))
  }

  // Measured with everything in it, for `sideOf`.
  const looked = placed ? typed : ''
  const value = several ? null : (chosen[0] ?? null)
  const found = several ? rowsForSeveral(modelRows(list, null, looked), chosen, looked) : modelRows(list, value, looked)
  const groups = foldGroups(list, found, looked, startedWith, toggled)
  const rows: Row[] = groups.flatMap(({ name, choices, open }, group) => {
    const models = choices.map((choice): Row => ({ key: keyOf(choice), group, choice }))
    if (open === undefined || name === null) return models
    const header: Row = { key: providerKey(name), group, choice: null, label: name, fold: { name, open, count: choices.length } }
    return open ? [header, ...models] : [header]
  })
  if (!searching) rows.push({ key: OTHER, group: groups.length, choice: null, label: 'Other…' })
  if (onConnect !== null) rows.push({ key: CONNECT, group: groups.length + 1, choice: null, label: 'Connect a provider' })
  // Enter starts on a row that is shown.
  const shown = groups.map((group) => (group.open === false ? { ...group, choices: [] } : group))
  const start = rowToStartOn(shown, value, looked)
  const active = Math.max(
    0,
    rows.findIndex(({ key }) => key === (moved ?? (start === null ? OTHER : keyOf(start))))
  )

  // Once it is placed: until then it is hidden, and what is hidden takes no focus.
  useEffect(() => {
    if (!placed) return
    const search = searchRef.current
    if (!searching || search === null) {
      listRef.current?.focus({ preventScroll: true })
      return
    }
    search.focus({ preventScroll: true })
    search.setSelectionRange(search.value.length, search.value.length)
  }, [placed, searching])

  useEffect(() => {
    if (!placed) return
    // The first row with what stands over it.
    if (active === 0) listRef.current?.scrollTo?.({ top: 0 })
    else view.document.getElementById(`${listId}-${String(active)}`)?.scrollIntoView?.({ block: 'nearest' })
  }, [active, typed, placed, listId, view])

  const take = (row: Row | undefined): void => {
    if (row === undefined) return
    if (row.key === CONNECT) {
      onClose()
      onConnect?.()
      return
    }
    if (row.choice === null && row.fold !== undefined) {
      toggle(row.fold.name, !row.fold.open)
      return
    }
    if (row.choice === null) {
      setMoved(null)
      setSearching(true)
      return
    }
    onChoose(row.choice.model)
    // What was typed has been taken: the list is whole again for the next.
    if (several && row.choice.typed) search('')
  }
  const toggle = (name: string, open: boolean): void => {
    setToggled((before) => new Map(before).set(name, open))
    setMoved(providerKey(name))
  }
  /** Right opens a provider's row and Left closes it; Left on one of its models goes to that row. */
  const fold = (key: 'ArrowLeft' | 'ArrowRight'): boolean => {
    const row = rows[active]
    if (row === undefined) return false
    if (row.choice === null) {
      if (row.fold === undefined) return false
      toggle(row.fold.name, key === 'ArrowRight')
      return true
    }
    const group = groups[row.group]
    if (key !== 'ArrowLeft' || group?.open === undefined || group.name === null) return false
    setMoved(providerKey(group.name))
    return true
  }
  const search = (text: string): void => {
    setTyped(text)
    setMoved(null)
  }

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    // The dialog it stands over has keys of its own: Escape, Enter and Tab.
    event.stopPropagation()
    const { key } = event
    const goTo = (at: number): void => {
      event.preventDefault()
      setMoved(rows[(at + rows.length) % rows.length]?.key ?? null)
    }
    if (key === 'Escape' || key === 'Tab') {
      event.preventDefault()
      onClose()
    } else if ((key === 'ArrowLeft' || key === 'ArrowRight') && typed === '') {
      // With nothing typed the search has no use for them.
      if (fold(key)) event.preventDefault()
    } else if (key === 'ArrowDown') goTo(active + 1)
    else if (key === 'ArrowUp') goTo(active - 1)
    else if (key === 'Enter' || (key === ' ' && !searching)) {
      event.preventDefault()
      take(rows[active])
    } else if (!searching && key === 'Home') goTo(0)
    else if (!searching && key === 'End') goTo(-1)
    else if (!searching && isLetter(event)) {
      event.preventDefault()
      setSearching(true)
      search(key)
    }
  }

  const activeId = rows.length === 0 ? undefined : `${listId}-${String(active)}`
  const rowsOf = (group: number): JSX.Element[] =>
    rows.flatMap((row, at) => {
      if (row.group !== group) return []
      const { choice } = row
      const on = at === active
      const folding = row.choice === null ? row.fold : undefined
      const picked =
        choice !== null && !choice.typed && (choice.model === null ? chosen.length === 0 : chosen.includes(choice.model))
      const inFavorites = groups[group]?.name === FAVORITES
      return [
        <div
          key={row.key}
          id={`${listId}-${String(at)}`}
          role="option"
          aria-selected={picked}
          data-model={choice?.model ?? undefined}
          title={choice?.model ?? undefined}
          onMouseMove={on ? undefined : () => setMoved(row.key)}
          onClick={() => take(row)}
          className={cn(
            'flex h-8 shrink-0 cursor-default items-center gap-2.5 rounded-raised px-2.5',
            folding === undefined ? 'text-body text-fg' : 'text-label text-fg-muted',
            picked ? (on ? 'bg-chosen-hover' : 'bg-chosen') : on && 'bg-fill'
          )}
        >
          <span className="min-w-0 flex-1 truncate">{row.choice === null ? row.label : row.choice.name}</span>
          {folding !== undefined && (
            <>
              <span className="shrink-0 text-meta text-fg-subtle tabular-nums">{folding.count}</span>
              <span className="sr-only">{folding.open ? ', open' : ', closed'}</span>
            </>
          )}
          {choice?.fit !== undefined && <span className="shrink-0 text-secondary text-fg-subtle">{choice.fit}</span>}
          {inFavorites && choice?.provider != null && (
            <span className="max-w-[45%] shrink-0 truncate text-secondary text-fg-subtle">{choice.provider}</span>
          )}
        </div>
      ]
    })

  return createPortal(
    <div
      ref={popupRef}
      data-model-popup
      onKeyDown={onKeyDown}
      // A press on anything but the search leaves the keyboard where it is.
      onMouseDown={(event) => {
        if (event.target !== searchRef.current) event.preventDefault()
      }}
      style={{
        left: place?.left ?? 0,
        ...(side === null ? { top: 0 } : 'top' in side ? { top: side.top } : { bottom: side.bottom }),
        maxHeight: Math.min(TALLEST[list.searchable ? 'searched' : 'short'], side?.room ?? opened.viewport.height - 2 * POPUP_MARGIN),
        minWidth: opened.below.width,
        visibility: placed ? undefined : 'hidden'
      }}
      className={cn(
        'popup fixed z-50 flex flex-col p-1.5 text-fg',
        list.searchable ? 'w-[320px]' : 'max-w-[360px]',
        searching && !list.searchable && 'w-[280px]'
      )}
    >
      {searching && (
        <Search
          ref={searchRef}
          size="sm"
          label="Search or type a model"
          value={typed}
          onChange={search}
          role="combobox"
          aria-expanded="true"
          aria-controls={listId}
          aria-activedescendant={activeId}
          aria-autocomplete="list"
          spellCheck={false}
          className="mb-1.5 shrink-0"
        />
      )}
      <div
        ref={listRef}
        id={listId}
        role="listbox"
        aria-label="Models"
        aria-multiselectable={several || undefined}
        aria-activedescendant={searching ? undefined : activeId}
        tabIndex={-1}
        className="min-h-0 flex-1 overflow-y-auto outline-none"
      >
        {groups.map(({ name, choices, open }, group) => (
          <div key={name ?? `rows-${String(group)}`} role={name === null ? 'presentation' : 'group'} aria-label={name ?? undefined}>
            {/* What was typed is no part of the group over it. */}
            {group > 0 && choices[0]?.typed === true && <div role="separator" className="mx-2.5 my-1.5 h-px bg-border" />}
            {/* One that folds is named by its row. */}
            {name !== null && open === undefined && <SectionLabel className="px-2.5">{name}</SectionLabel>}
            {rowsOf(group)}
          </div>
        ))}
        {rowsOf(groups.length)}
        {list.looking === true && typed.trim() === '' && (
          <div role="presentation">
            <SectionLabel className="px-2.5">{LOCAL_GROUP}</SectionLabel>
            <p className="m-0 flex h-8 items-center px-2.5 text-body text-fg-subtle">Looking…</p>
          </div>
        )}
        {onConnect !== null && (
          <div role="presentation">
            {/* It chooses no model, so it stands apart from the rows that do. */}
            <div role="separator" className="mx-2.5 my-1.5 h-px bg-border" />
            {rowsOf(groups.length + 1)}
          </div>
        )}
      </div>
    </div>,
    view.document.body
  )
}

/**
 * The rows without the program's default. With nothing typed, the chosen ones
 * the program does not list, a pattern say, come first, to be let go of.
 */
function rowsForSeveral(groups: readonly ModelGroup[], chosen: readonly string[], typed: string): readonly ModelGroup[] {
  const listed = groups.flatMap(({ choices }) => choices.map(({ model }) => model))
  const own = typed.trim() === '' ? chosen.filter((model) => !listed.includes(model)) : []
  return [
    { name: null, choices: own.map((model) => ({ model, name: model, provider: null, typed: false })) },
    ...groups.map(({ name, choices }) => ({ name, choices: choices.filter(({ model }) => model !== null) }))
  ].filter(({ choices }) => choices.length > 0)
}

const keyOf = ({ model, typed }: ModelChoice): string => (typed ? 'typed' : model === null ? 'default' : `model:${model}`)
