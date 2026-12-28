import type { JSX, KeyboardEvent, RefObject } from 'react'
import { useEffect, useId, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import {
  FAVORITES,
  modelList,
  modelName,
  modelRows,
  rowToStartOn,
  type ListedModels,
  type ModelChoice,
  type ModelList
} from '@floti/core/types'
import { cn } from '../lib/cn'
import { useOwnWindow } from '../lib/ownWindow'
import { usePopup } from '../lib/popup'
import { Search } from './Field'
import { CaretIcon } from './icons'
import { SectionLabel } from './SectionLabel'

export interface ModelPickerProps {
  id?: string | undefined
  /** Its name, where no label element gives it one. */
  label?: string | undefined
  /** The program whose models it offers, or null where the host has not said: then only Default and what is typed. */
  program: ListedModels | null
  /** The chosen model's id, or null for the program's default. */
  value: string | null
  onChange: (model: string | null) => void
  /** 34 high in a form, 30 in a row of pickers, 28 in a table. */
  size?: 'md' | 'sm' | 'xs' | undefined
  disabled?: boolean | undefined
  invalid?: boolean | undefined
  className?: string | undefined
  'data-agent-model'?: string | undefined
}

const SIZE = {
  md: 'h-[34px] pr-7 pl-2.5 text-[13px]',
  sm: 'h-[30px] pr-7 pl-[9px] text-[13px]',
  xs: 'h-7 pr-6 pl-2 text-meta'
} as const

/** What it opened with: where the field is, and the letter that opened it. */
interface Opened {
  below: DOMRect
  typed: string
}

/**
 * The one way to choose a model (DESIGN.md 4, "Model picker"): a field that
 * opens a list with the program's default, the favorites and each provider's
 * models, searched as it is typed in. `modelRows` in core says what is
 * listed, for the phone too.
 *
 * The field is a combobox: the arrows, a letter, Space and Enter open it. A
 * form that sends itself on Enter may take that key first.
 */
export function ModelPicker({
  id,
  label,
  program,
  value,
  onChange,
  size = 'md',
  disabled = false,
  invalid = false,
  className,
  'data-agent-model': agentModel
}: ModelPickerProps): JSX.Element {
  const listId = useId()
  const fieldRef = useRef<HTMLButtonElement>(null)
  const [opened, setOpened] = useState<Opened | null>(null)
  const list = useMemo(() => modelList(program), [program])

  const open = (typed = ''): void => {
    const field = fieldRef.current
    if (field !== null) setOpened({ below: field.getBoundingClientRect(), typed })
  }
  const close = (): void => {
    setOpened(null)
    fieldRef.current?.focus({ preventScroll: true })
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
        value={value ?? ''}
        title={value ?? undefined}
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
        {modelName(list, value)}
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
          value={value}
          opened={opened}
          fieldRef={fieldRef}
          onChoose={(model) => {
            close()
            if (model !== value) onChange(model)
          }}
          onClose={close}
          onLeave={() => setOpened(null)}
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

type Row = { key: string; group: number } & ({ choice: ModelChoice } | { choice: null })

function ModelPopup({
  listId,
  list,
  value,
  opened,
  fieldRef,
  onChoose,
  onClose,
  onLeave
}: {
  listId: string
  list: ModelList
  value: string | null
  opened: Opened
  fieldRef: RefObject<HTMLButtonElement | null>
  onChoose: (model: string | null) => void
  /** Closed by a key: the keyboard goes back to the field. */
  onClose: () => void
  /** Closed by a press elsewhere, which has the keyboard now. */
  onLeave: () => void
}): JSX.Element {
  const view = useOwnWindow()
  const popupRef = useRef<HTMLDivElement>(null)
  const listRef = useRef<HTMLDivElement>(null)
  const searchRef = useRef<HTMLInputElement>(null)
  const [typed, setTyped] = useState(opened.typed)
  const [searching, setSearching] = useState(list.searchable || opened.typed !== '')
  /** The row the keys or the pointer moved to, until something else is typed. */
  const [moved, setMoved] = useState<string | null>(null)
  const place = usePopup({ ref: popupRef, at: opened, anchorRef: fieldRef, onDismiss: onLeave })
  const placed = place !== null

  const groups = modelRows(list, value, typed)
  const rows: Row[] = groups.flatMap(({ choices }, group) =>
    choices.map((choice): Row => ({ key: keyOf(choice), group, choice }))
  )
  if (!searching) rows.push({ key: OTHER, group: groups.length, choice: null })
  const start = rowToStartOn(groups, value, typed)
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
    if (row.choice === null) {
      setMoved(null)
      setSearching(true)
    } else onChoose(row.choice.model)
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
      const chosen = choice !== null && !choice.typed && choice.model === value
      const inFavorites = groups[group]?.name === FAVORITES
      return [
        <div
          key={row.key}
          id={`${listId}-${String(at)}`}
          role="option"
          aria-selected={chosen}
          data-model={choice?.model ?? undefined}
          title={choice?.model ?? undefined}
          // The pointer leaves the keyboard where it is.
          onMouseDown={(event) => event.preventDefault()}
          onMouseMove={on ? undefined : () => setMoved(row.key)}
          onClick={() => take(row)}
          className={cn(
            'flex h-8 cursor-default items-center gap-2.5 rounded-raised px-2.5 text-body text-fg',
            chosen ? (on ? 'bg-chosen-hover' : 'bg-chosen') : on && 'bg-fill'
          )}
        >
          <span className="min-w-0 flex-1 truncate">{choice?.name ?? 'Other…'}</span>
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
      style={{
        left: place?.left ?? 0,
        top: place?.top ?? 0,
        minWidth: opened.below.width,
        visibility: placed ? undefined : 'hidden'
      }}
      className={cn(
        'popup fixed z-50 flex flex-col p-1.5 text-fg',
        // As high whatever is found, so that the search stays where it is.
        list.searchable ? 'h-[min(380px,calc(100vh-16px))] w-[320px]' : 'max-h-[min(420px,calc(100vh-16px))] max-w-[360px]',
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
        aria-activedescendant={searching ? undefined : activeId}
        tabIndex={-1}
        className="min-h-0 flex-1 overflow-y-auto outline-none"
      >
        {groups.map(({ name, choices }, group) => (
          <div key={name ?? `rows-${String(group)}`} role={name === null ? 'presentation' : 'group'} aria-label={name ?? undefined}>
            {/* What was typed is no part of the group over it. */}
            {group > 0 && choices[0]?.typed === true && <div role="separator" className="mx-2.5 my-1.5 h-px bg-border" />}
            {name !== null && <SectionLabel className="px-2.5">{name}</SectionLabel>}
            {rowsOf(group)}
          </div>
        ))}
        {rowsOf(groups.length)}
      </div>
    </div>,
    view.document.body
  )
}

const keyOf = ({ model, typed }: ModelChoice): string => (typed ? 'typed' : model === null ? 'default' : `model:${model}`)
