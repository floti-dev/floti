import { useEffect, useId, useMemo, useRef, useState, type JSX, type KeyboardEvent } from 'react'
import { cn } from '../../lib/cn'
import { ROW_SELECTED } from '../../lib/rows'
import { SearchIcon } from '../icons'
import { Marked } from '../Marked'
import { Overlay } from '../Overlay'
import { SectionLabel } from '../SectionLabel'
import { PanelIconView } from './PanelIconView'
import type { PanelIcon } from './types'

/** One thing the picker can open. */
export interface PickerItem {
  id: string
  name: string
  icon: PanelIcon
  /** What it is: "Session", "File". */
  kind: string
  /** Where it is: its project, its folder. */
  detail?: string | undefined
  /** The detail is machine data, a path or an address. */
  isPath?: boolean | undefined
  /** The letters of the name that were typed, by their places in it. */
  hits?: readonly number[] | undefined
  /** Why it cannot be opened now, or undefined when it can. */
  unavailable?: string | undefined
}

/** Items under one label, or under none. */
export interface PickerSection<Item extends PickerItem = PickerItem> {
  label: string | null
  items: readonly Item[]
}

export interface OpenPickerProps<Item extends PickerItem = PickerItem> {
  /** What it is for: "Open beside", "Add panel". */
  label: string
  /** What there is for what is typed, the best first. A new function whenever its answers may have changed. */
  find: (typed: string) => readonly PickerSection<Item>[]
  /** What it is still reading, said under what there is already, or null. */
  reading?: string | null | undefined
  onOpen: (item: Item) => void
  onDismiss: () => void
}

const NO_HITS: ReadonlySet<number> = new Set()

/** A press on a row leaves the keyboard in the field. */
const keepFocus = (event: { preventDefault: () => void }): void => event.preventDefault()

/** Opens anything beside a panel or in a group: typed for by name, what was used last first. */
export function OpenPicker<Item extends PickerItem>({ label, find, reading = null, onOpen, onDismiss }: OpenPickerProps<Item>): JSX.Element {
  const ids = useId()
  const listRef = useRef<HTMLDivElement>(null)
  const [typed, setTyped] = useState('')
  /** The row the arrows went to, by its id: it stays under them when more is read. Null is the first. */
  const [chosen, setChosen] = useState<string | null>(null)
  const sections = useMemo(() => find(typed).filter(({ items }) => items.length > 0), [find, typed])
  const items = useMemo(() => sections.flatMap((section) => section.items), [sections])
  const at = Math.max(0, chosen === null ? 0 : items.findIndex(({ id }) => id === chosen))
  const current = items[at]

  useEffect(() => {
    listRef.current?.querySelector(`[data-index="${String(at)}"]`)?.scrollIntoView({ block: 'nearest' })
  }, [at])

  const open = (item: Item | undefined): void => {
    if (item !== undefined && item.unavailable === undefined) onOpen(item)
  }
  const onKeyDown = (event: KeyboardEvent): void => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      const step = event.key === 'ArrowDown' ? 1 : -1
      setChosen(items[(at + step + items.length) % Math.max(1, items.length)]?.id ?? null)
    } else if (event.key === 'Enter' && !event.nativeEvent.isComposing) {
      event.preventDefault()
      open(current)
    }
  }

  return (
    <Overlay aria-label={label} align="top" className="max-w-[640px]" onDismiss={onDismiss} onKeyDown={onKeyDown}>
      <header className="flex h-[50px] shrink-0 items-center gap-2.5 border-b border-border px-4">
        <SearchIcon width={15} height={15} className="shrink-0 text-fg-muted" />
        <input
          autoFocus
          value={typed}
          onChange={(event) => {
            setTyped(event.target.value)
            setChosen(null)
          }}
          role="combobox"
          aria-label={label}
          aria-expanded="true"
          aria-controls={`${ids}-list`}
          aria-activedescendant={current === undefined ? undefined : `${ids}-${String(at)}`}
          aria-autocomplete="list"
          spellCheck={false}
          placeholder={label}
          className="min-w-0 flex-1 field-bare text-title font-normal focus:outline-none"
        />
      </header>
      <div
        ref={listRef}
        id={`${ids}-list`}
        role="listbox"
        aria-label="Results"
        tabIndex={-1}
        className="max-h-[420px] min-h-0 overflow-y-auto px-1.5 pt-1.5 pb-1.5 outline-none"
      >
        {sections.map((section) => (
          <div key={section.label ?? ''} role={section.label === null ? 'presentation' : 'group'} aria-label={section.label ?? undefined}>
            {section.label !== null && <SectionLabel className="px-2.5">{section.label}</SectionLabel>}
            {section.items.map((item) => {
              const index = items.indexOf(item)
              const isCurrent = index === at
              const isOff = item.unavailable !== undefined
              return (
                <div
                  key={item.id}
                  id={`${ids}-${String(index)}`}
                  data-index={index}
                  data-picker-item={item.id}
                  role="option"
                  aria-selected={isCurrent}
                  aria-disabled={isOff || undefined}
                  aria-label={[item.name, item.kind, item.detail].filter((part) => part !== undefined && part !== '').join(', ')}
                  title={item.unavailable ?? item.detail}
                  onMouseDown={keepFocus}
                  onMouseMove={isCurrent ? undefined : () => setChosen(item.id)}
                  onClick={() => open(item)}
                  className={cn(
                    'flex h-[34px] cursor-default items-center gap-2.5 rounded-raised px-2.5 transition-colors',
                    isCurrent ? ROW_SELECTED : 'hover:bg-fill-faint',
                    isOff && 'text-off'
                  )}
                >
                  <span className={cn('grid shrink-0 place-items-center', !isOff && 'text-fg-muted')}>
                    <PanelIconView icon={item.icon} size={14} />
                  </span>
                  <span className={cn('max-w-[60%] shrink-0 truncate text-body', !isOff && 'text-fg')}>
                    <Marked text={item.name} offset={0} hits={item.hits === undefined ? NO_HITS : new Set(item.hits)} />
                  </span>
                  <span className={cn('min-w-0 flex-1 truncate', item.isPath === true ? 'font-mono text-meta' : 'text-secondary', !isOff && 'text-fg-muted')}>
                    {item.detail}
                  </span>
                  <span className={cn('shrink-0 text-secondary', !isOff && (isCurrent ? 'text-fg-muted' : 'text-fg-subtle'))}>{item.kind}</span>
                </div>
              )
            })}
          </div>
        ))}
        {reading !== null ? (
          <p role="status" className="px-2.5 py-1.5 text-secondary text-fg-subtle">
            {reading}
          </p>
        ) : (
          items.length === 0 && <p className="px-2.5 py-1.5 text-secondary text-fg-muted">No results</p>
        )}
      </div>
    </Overlay>
  )
}
