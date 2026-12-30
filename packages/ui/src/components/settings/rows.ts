import type { JSX } from 'react'
import { settingEntry, settingHint, type SettingKey } from '@floti/core/types'
import type { SettingsSectionId } from '../SettingsSections'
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
  /** The row with its control. Absent for what is too large for a row: a list of folders, the themes. */
  draw?: (data: SettingsPaneProps) => JSX.Element | null
}

/** Draws a page's rows by id. */
export const drawerOf =
  (rows: readonly SettingRow[], data: SettingsPaneProps) =>
  (id: string): JSX.Element | null =>
    rows.find((row) => row.id === id)?.draw?.(data) ?? null

/** What a fact reads when there is nothing to put in it. */
export const NOTHING = '-'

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
