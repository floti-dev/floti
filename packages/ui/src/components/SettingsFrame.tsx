import { useCallback, useEffect, useId, useMemo, useRef, useState, type JSX, type KeyboardEvent, type ReactNode } from 'react'
import { cn } from '../lib/cn'
import { shortcutLabel } from '../lib/platform'
import { Button } from './Button'
import { Search } from './Field'
import type { HostChoice } from './HostSwitch'
import { IconButton } from './IconButton'
import { BackIcon, CloseIcon, GearIcon } from './icons'
import type { SettingsPaneProps } from './settings/data'
import { countByPage, matchSettings } from './settings/matching'
import { SettingsPlaceContext, type SettingsPlace } from './settings/place'
import { openResult, settingRows, SettingsSearch } from './settings/SettingsSearch'
import { SettingsSections, type SettingsSectionId, type SettingsSectionsProps } from './SettingsSections'

export interface SettingsFrameProps extends Omit<SettingsSectionsProps, 'found'> {
  /** What the pages are drawn from, which the search draws its results from too. */
  data: SettingsPaneProps
  /** The computers to pick from, while there is more than one. */
  choice?: HostChoice | undefined
  /** Closes Settings as a page over the panels, which then has a header. A panel has its own. */
  onClose?: (() => void) | undefined
  /** Settings is searched, or no longer: every page's values are then on screen. */
  onSearching?: ((searching: boolean) => void) | undefined
  /** Changes each time something outside Settings opens a page, which ends a search and puts away the list of pages. */
  opened?: number | undefined
  /** The page picked. */
  children: ReactNode
}

/** Puts the keyboard in the search of the Settings in `view`; false where there is none. */
export function focusSettingsSearch(view: Document): boolean {
  const field = view.querySelector<HTMLInputElement>('[data-settings-search]')
  field?.focus()
  field?.select()
  return field !== null
}

/** Settings whole: its search, its pages and the one picked, beside each other or, in a narrow panel, one at a time. */
export function SettingsFrame({ data, children, onSelect, choice, onClose, onSearching, opened = 0, current, speech }: SettingsFrameProps): JSX.Element {
  const [isListing, setIsListing] = useState(false)
  const [query, setQuery] = useState('')
  const [picked, setPicked] = useState<string | null>(null)
  // A page opened from anywhere is shown, whatever was typed or listed.
  const at = `${String(opened)} ${current}`
  const [seen, setSeen] = useState(at)
  if (seen !== at) {
    setSeen(at)
    setQuery('')
    setIsListing(false)
  }
  const isSearching = query.trim() !== ''
  const matches = useMemo(() => (isSearching ? matchSettings(settingRows(data), query) : []), [isSearching, data, query])
  const found = useMemo(() => (isSearching ? countByPage(matches) : undefined), [isSearching, matches])
  const rows = matches.flatMap((page) => page.rows)
  const selected = rows.find(({ id }) => id === picked) ?? rows[0] ?? null

  useEffect(() => {
    onSearching?.(isSearching)
  }, [isSearching, onSearching])
  useEffect(() => () => onSearching?.(false), [onSearching])

  const search = (next: string): void => {
    setQuery(next)
    setPicked(null)
    setIsListing(false)
  }
  /** The setting a page is being opened at. */
  const going = useRef<string | null>(null)
  const open = useCallback(
    (page: SettingsSectionId, place?: string): void => {
      going.current = place ?? null
      setQuery('')
      setIsListing(false)
      onSelect(page)
    },
    [onSelect]
  )
  const arrive = useCallback((id: string): boolean => {
    if (going.current !== id) return false
    going.current = null
    return true
  }, [])
  const place = useMemo<SettingsPlace>(() => ({ choice, onOpen: open, arrive }), [choice, open, arrive])

  const ids = useId()
  const idOf = (row: string): string => `${ids}-${row}`
  const field = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLDivElement>(null)
  /** The keys of the search, in its field and on a result's name. A control keeps its own. */
  const onKeyDown = (event: KeyboardEvent<HTMLElement>): void => {
    const inField = event.target === field.current
    if (!isSearching || event.nativeEvent.isComposing || !(inField || (event.target as HTMLElement).closest('[data-settings-result-name]') !== null)) return
    if (event.key === 'Escape') search('')
    else if (event.key === 'Enter' && inField && selected !== null) openResult(selected, open)
    else if ((event.key === 'ArrowDown' || event.key === 'ArrowUp') && selected !== null) {
      const next = rows[Math.min(rows.length - 1, Math.max(0, rows.indexOf(selected) + (event.key === 'ArrowDown' ? 1 : -1)))]!
      setPicked(next.id)
      list.current?.querySelector(`[id="${CSS.escape(idOf(next.id))}"]`)?.scrollIntoView({ block: 'nearest' })
    } else return
    event.preventDefault()
    event.stopPropagation()
    if (event.key !== 'Enter') field.current?.focus()
  }

  const searchField = (
    <Search
      ref={field}
      data-settings-search
      label="Search settings"
      value={query}
      onChange={search}
      clearLabel="Clear search"
      aria-activedescendant={selected === null ? undefined : idOf(selected.id)}
      className="h-[30px] max-w-[342px] flex-1"
      trailing={
        <span data-settings-search-count={isSearching ? rows.length : undefined} className="shrink-0 px-1 text-body text-fg-subtle tabular-nums">
          {isSearching ? rows.length : shortcutLabel('F')}
        </span>
      }
    />
  )
  return (
    <div className="@container flex h-full flex-col" onKeyDown={onKeyDown}>
      {onClose !== undefined ? (
        <header
          data-page-header
          className="flex h-[calc(var(--floti-strip)+6px)] shrink-0 items-center gap-2.5 border-b border-border pr-2 pl-4 text-fg"
        >
          <span className="flex shrink-0 items-center gap-2.5 @[640px]:w-[197px]">
            <GearIcon width={17} height={17} />
            <h1 className="text-heading">Settings</h1>
          </span>
          {searchField}
          <span className="ml-auto" />
          <IconButton label="Close Settings" title="Close" size="sm" onClick={onClose}>
            <CloseIcon width={17} height={17} />
          </IconButton>
        </header>
      ) : (
        <div className="flex shrink-0 border-b border-border px-2 py-2 @[640px]:pl-[223px]">{searchField}</div>
      )}
      <div className="flex min-h-0 flex-1">
        <div
          className={cn(
            'shrink-0 overflow-y-auto border-border @[640px]:block @[640px]:w-[195px] @[640px]:border-r',
            isListing ? 'w-full' : 'hidden'
          )}
        >
          <SettingsSections current={current} speech={speech} found={found} onSelect={(section) => open(section)} />
        </div>
        <div className={cn('min-w-0 flex-1 flex-col @[640px]:flex', isListing ? 'hidden' : 'flex')}>
          <div className="shrink-0 px-5 pt-2 @[640px]:hidden">
            <Button kind="quiet" size="sm" data-pane-back icon={<BackIcon width={14} height={14} />} onClick={() => setIsListing(true)}>
              Sections
            </Button>
          </div>
          <div className="min-h-0 flex-1">
            <SettingsPlaceContext.Provider value={place}>
              {isSearching ? (
                <SettingsSearch
                  data={data}
                  query={query}
                  matches={matches}
                  selected={selected?.id ?? null}
                  onSelect={setPicked}
                  listRef={list}
                  idOf={idOf}
                  onOpen={open}
                  onClear={() => {
                    search('')
                    field.current?.focus()
                  }}
                />
              ) : (
                children
              )}
            </SettingsPlaceContext.Provider>
          </div>
        </div>
      </div>
    </div>
  )
}
