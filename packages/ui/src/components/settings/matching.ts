import { settingHint as hintOf } from '@floti/core/types'
import type { SettingRow } from './rows'
import { SETTINGS_SECTIONS, settingsPageOf, type SettingsSection, type SettingsSectionId } from '../SettingsSections'

/** The settings a search found on one page. */
export interface PageMatches {
  section: SettingsSection
  rows: SettingRow[]
}

export const termsOf = (query: string): string[] => query.toLowerCase().split(/\s+/).filter((term) => term !== '')

/** Shorter words than this are looked for in names alone: they start too much of what is written. */
const WHOLE_WORDS = 3

const startsWord = (text: string, term: string): boolean =>
  text
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .some((word) => word.startsWith(term))

/** Whether `row` itself is what `term` looks for: in what it is called, or a word of its line. */
function isFoundBy(row: SettingRow, term: string): boolean {
  if ([row.label, ...(row.names ?? [])].some((name) => name.toLowerCase().includes(term))) return true
  return term.length >= WHOLE_WORDS && row.keys.some((key) => startsWord(hintOf(key) ?? '', term))
}

/**
 * The settings `query` finds, by page in the sidebar's order. Every word typed
 * is in what a setting is called, was called or says under it; a page's name
 * can hold some of them, but not all. What a page's name, now or before,
 * starts with brings all the page has.
 */
export function matchSettings(rows: readonly SettingRow[], query: string): PageMatches[] {
  const terms = termsOf(query)
  if (terms.length === 0) return []
  const whole = terms.join(' ')
  return SETTINGS_SECTIONS.flatMap((section) => {
    const names = [section.label, ...(section.names ?? [])]
    const isNamed = whole.length >= WHOLE_WORDS && names.some((name) => name.toLowerCase().startsWith(whole))
    const found = rows.filter((row) => {
      if (row.page !== section.id) return false
      if (isNamed) return true
      const own = terms.filter((term) => isFoundBy(row, term))
      return own.length > 0 && terms.every((term) => own.includes(term) || names.some((name) => startsWord(name, term)))
    })
    return found.length === 0 ? [] : [{ section, rows: found }]
  })
}

/** How many were found on each page of the sidebar, its inner pages' among them. */
export function countByPage(matches: readonly PageMatches[]): Map<SettingsSectionId, number> {
  const counts = new Map<SettingsSectionId, number>()
  for (const { section, rows } of matches) {
    const page = settingsPageOf(section.id)
    counts.set(page, (counts.get(page) ?? 0) + rows.length)
  }
  return counts
}

/** `text` in parts, those that match a term set apart. */
export function matchedParts(text: string, terms: readonly string[]): { text: string; matched: boolean }[] {
  if (terms.length === 0) return [{ text, matched: false }]
  const any = new RegExp(`(${[...terms].sort((a, b) => b.length - a.length).map((term) => term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')})`, 'gi')
  return text
    .split(any)
    .map((part, at) => ({ text: part, matched: at % 2 === 1 }))
    .filter((part) => part.text !== '')
}
