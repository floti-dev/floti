import type { JSX, ReactNode } from 'react'
import { settingEntry, settingHint, type SettingKey } from '@floti/core/types'
import { Row, RowPlace, UnknownValue } from '../SettingsKit'
import type { SettingsSectionId } from '../SettingsSections'
import { Switch } from '../Switch'
import type { SettingsPaneProps } from './data'

/**
 * One setting as Settings knows it. Its page draws it from here, and whatever
 * else finds settings does too, so none has its control twice.
 */
export interface SettingRow {
  id: string
  /** The settings it changes. */
  keys: readonly SettingKey[]
  page: SettingsSectionId
  /** The group of the page it is in. */
  group: string
  label: string
  /** The row with its control, or null while there is none. Absent for what is too large for a row: a list of folders, the themes. */
  draw?: (data: SettingsPaneProps) => JSX.Element | null
}

/** Draws a page's rows by id, each in its place. */
export const drawerOf =
  (rows: readonly SettingRow[], data: SettingsPaneProps) =>
  (id: string): JSX.Element | null => {
    const drawn = rows.find((row) => row.id === id)?.draw?.(data) ?? null
    return drawn && <RowPlace id={id}>{drawn}</RowPlace>
  }

/**
 * What a row calls its setting, and what it writes under it, from the
 * settings table a session reads them from too (`settingsTable` in core), so
 * the page and the floti-desktop tools cannot say different things.
 */
export const labelOf = (key: SettingKey): string => settingEntry(key).label
export const hintOf = settingHint

/** A `data-` attribute a driver reaches a control by, named at run time. */
export const dataHook = (name: string, value = ''): Record<`data-${string}`, string> => ({ [name]: value })

export const count = (n: number, noun: string): string => `${n.toLocaleString()} ${noun}${n === 1 ? '' : 's'}`

/** A setting that is on or off: its label, its line and its switch, or Unknown in the switch's place. */
export function SwitchRow({
  label,
  hint,
  on,
  mark,
  unknown = false,
  disabled,
  onChange
}: {
  label: string
  hint?: ReactNode | undefined
  on: boolean
  /** The hook a driver reads its value by. */
  mark: `data-${string}`
  unknown?: boolean | undefined
  disabled?: boolean | undefined
  onChange: (on: boolean) => void
}): JSX.Element {
  return (
    <Row label={label} hint={unknown ? undefined : hint}>
      {unknown ? (
        <UnknownValue />
      ) : (
        <span {...dataHook(mark, String(on))} className="flex">
          <Switch label={label} on={on} disabled={disabled} onChange={onChange} />
        </span>
      )}
    </Row>
  )
}
