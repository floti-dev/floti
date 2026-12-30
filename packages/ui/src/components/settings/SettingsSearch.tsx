import { useContext, useId, useMemo, type JSX, type RefObject } from 'react'
import { LOCAL_HOST_LABEL } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { HostSwitch } from '../HostSwitch'
import { PlugIcon } from '../icons'
import { ReachNotice, Row, SettingsSheet, UnknownValue } from '../SettingsKit'
import { pluginSection, settingsSection, type SettingsSectionId } from '../SettingsSections'
import { SPEECH_ROWS } from '../SpeechPage'
import { AGENTS_ROWS } from './AgentsPage'
import { APPEARANCE_ROWS } from './AppearancePage'
import { ARCHIVE_ROWS } from './ArchivePage'
import { BROWSER_ROWS } from './BrowserPage'
import { computerRows } from './ComputersPage'
import { hostOf, isUnknown, type SettingsPaneProps } from './data'
import { KEYBOARD_ROWS } from './KeyboardPage'
import { termsOf, type PageMatches } from './matching'
import { PERMISSIONS_ROWS } from './PermissionsPage'
import { SettingResultContext, SettingsPlaceContext, type SettingResult } from './place'
import { PROGRAMS_ROWS } from './ProgramsPage'
import type { SettingRow } from './rows'
import { SESSIONS_ROWS } from './SessionsPage'
import { SHARING_ROWS } from './SharingPage'
import { TERMINAL_ROWS } from './TerminalPage'
import { UPDATES_ROWS } from './UpdatesPage'
import { WORKSPACE_ROWS } from './WorkspacePage'

const SECRETS: SettingRow = {
  id: 'secrets',
  keys: [],
  page: 'plugins',
  group: 'Plugins',
  label: 'Secrets',
  names: ['credentials', 'API keys', 'tokens', 'passwords'],
  opens: 'secrets'
}

/** Every setting there is now, each as its page draws it. */
export function settingRows(data: SettingsPaneProps): SettingRow[] {
  const plugins = isUnknown(data) ? [] : (data.plugins ?? [])
  const rows: readonly SettingRow[] = [
    ...APPEARANCE_ROWS,
    ...KEYBOARD_ROWS,
    ...SPEECH_ROWS,
    ...TERMINAL_ROWS,
    ...BROWSER_ROWS,
    ...SESSIONS_ROWS,
    ...ARCHIVE_ROWS,
    ...AGENTS_ROWS,
    ...PERMISSIONS_ROWS,
    ...PROGRAMS_ROWS,
    ...WORKSPACE_ROWS,
    ...plugins.map(
      ({ path, name, enabled, error }): SettingRow => ({
        id: pluginSection(path),
        keys: [],
        page: 'plugins',
        group: 'Plugins',
        label: name,
        names: ['plugin'],
        icon: PlugIcon,
        opens: pluginSection(path),
        value: () => (!enabled ? 'Off' : error === null ? 'On' : 'Not loaded')
      })
    ),
    SECRETS,
    ...computerRows(data),
    ...SHARING_ROWS,
    ...UPDATES_ROWS
  ]
  // One that has a control and draws none has nothing to change on the picked computer.
  return rows.filter((row) => row.shown?.(data) !== false && (row.draw === undefined || row.draw(data) !== null))
}

export interface SettingsSearchProps {
  data: SettingsPaneProps
  query: string
  matches: readonly PageMatches[]
  /** The result the arrow keys are on. */
  selected: string | null
  onSelect: (row: string) => void
  /** Where the results are, for the keys to scroll. */
  listRef: RefObject<HTMLDivElement | null>
  /** The id of a result's element, which the field points at. */
  idOf: (row: string) => string
  onOpen: (page: SettingsSectionId, place?: string) => void
  onClear: () => void
}

/** Opens what a result leads to: its page, at its row, or the page it is the way to. */
export function openResult(row: SettingRow, onOpen: SettingsSearchProps['onOpen']): void {
  if (row.opens === undefined) onOpen(row.page, row.place ?? row.id)
  else onOpen(row.opens)
}

/** What was found, under the names of the pages it is on, each with the control its page has. */
export function SettingsSearch({ data, query, matches, selected, onSelect, listRef, idOf, onOpen, onClear }: SettingsSearchProps): JSX.Element {
  const { choice } = useContext(SettingsPlaceContext)
  const ids = useId()
  const terms = useMemo(() => termsOf(query), [query])
  const host = hostOf(data)
  // An update asked for elsewhere is its page's to start, once.
  const shown = useMemo<SettingsPaneProps>(() => ({ ...data, hostUpdateRequest: null, onShowSection: (section) => onOpen(section) }), [data, onOpen])
  const isAway = host.unknown?.kind === 'away' && matches.some(({ section }) => section.hosted === true || section.id === 'computers')
  return (
    <SettingsSheet
      data-settings-results
      title="Search results"
      aside={choice !== undefined && <HostSwitch surface="Settings" form="flat" {...choice} />}
    >
      {isAway && <ReachNotice name={host.name} />}
      {matches.length === 0 ? (
        <div data-settings-no-results className="flex min-h-[38px] flex-wrap items-center gap-x-4">
          <p role="status" className="text-body text-fg-muted">
            No matching settings
          </p>
          <Button onClick={onClear}>Clear search</Button>
        </div>
      ) : (
        <>
          <div ref={listRef}>
            {matches.map(({ section, rows }, at) => (
              <section key={section.id} data-settings-results-of={section.id} aria-labelledby={`${ids}-${section.id}`}>
                {at > 0 && <div aria-hidden className="island-rule my-[13px]" />}
                <h3 id={`${ids}-${section.id}`} className="flex min-h-7 items-center text-heading text-fg">
                  <button type="button" title={`Open ${section.label}`} data-settings-results-open={section.id} onClick={() => onOpen(section.id)} className="hover:underline">
                    {section.label}
                  </button>
                </h3>
                {rows.map((row) => (
                  <Result
                    // What is typed for one computer is not for another.
                    key={row.isOfPicked === false ? row.id : `${host.id} ${row.id}`}
                    id={idOf(row.id)}
                    data={shown}
                    row={row}
                    terms={terms}
                    selected={row.id === selected}
                    onSelect={() => onSelect(row.id)}
                    onOpen={() => openResult(row, onOpen)}
                  />
                ))}
              </section>
            ))}
          </div>
          <p aria-hidden className="mt-[22px] flex flex-wrap gap-x-[18px] text-secondary text-fg-muted">
            {[
              ['↑↓', 'Select'],
              ['Enter', 'Go to setting'],
              ['Esc', 'Clear search']
            ].map(([key, does]) => (
              <span key={key} className="flex gap-[5px]">
                <span className="text-fg">{key}</span>
                {does}
              </span>
            ))}
          </p>
        </>
      )}
    </SettingsSheet>
  )
}

/** One setting found: its row as its page draws it, or, for what is too large for one, its name and the way there. */
function Result({
  id,
  data,
  row,
  terms,
  selected,
  onSelect,
  onOpen
}: {
  id: string
  data: SettingsPaneProps
  row: SettingRow
  terms: readonly string[]
  selected: boolean
  onSelect: () => void
  onOpen: () => void
}): JSX.Element {
  const icon = row.icon ?? settingsSection(row.page).icon
  const computer = row.isThisPcs === true && hostOf(data).remote ? LOCAL_HOST_LABEL : undefined
  const result: SettingResult = { icon, terms, computer, onOpen }
  const value = row.value?.(data)
  return (
    <SettingResultContext.Provider value={result}>
      <div
        id={id}
        role="group"
        aria-label={row.label}
        data-settings-result={row.id}
        data-selected={selected ? '' : undefined}
        onFocus={onSelect}
        className={cn('-mx-2.5 rounded-raised px-2.5 py-px transition-colors', selected ? 'bg-chosen' : 'hover:bg-fill-faint')}
      >
        {row.draw === undefined ? (
          <Row label={row.label}>{value === null ? <UnknownValue /> : value !== undefined && <span className="text-body text-fg-muted">{value}</span>}</Row>
        ) : (
          row.draw(data)
        )}
      </div>
    </SettingResultContext.Provider>
  )
}
