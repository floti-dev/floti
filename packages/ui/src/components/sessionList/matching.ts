import type { SidebarGroup, SidebarSession } from './types'

const wordsOf = (query: string): string[] => query.trim().toLowerCase().split(/\s+/).filter(Boolean)

const has = (words: readonly string[], parts: ReadonlyArray<string | null | undefined>): boolean => {
  const text = parts.filter(Boolean).join(' ').toLowerCase()
  return words.every((word) => text.includes(word))
}

/** The rows that match what was typed: by name, project, computer, role or a child that asks. */
export function matchingSessions(rows: readonly SidebarSession[], query: string): readonly SidebarSession[] {
  const words = wordsOf(query)
  return rows.filter(({ name, project, computer, role, asks }) => has(words, [name, project, computer, role, ...asks.map(({ child }) => child)]))
}

/** The groups that match what was typed: by name or computer with all their sessions, else with those that match. */
export function matchingGroups(groups: readonly SidebarGroup[], query: string): readonly SidebarGroup[] {
  const words = wordsOf(query)
  return groups.flatMap((group) => {
    if (has(words, [group.name, group.computer])) return [group]
    const rows = matchingSessions(group.rows, query)
    return rows.length === 0 ? [] : [{ ...group, rows }]
  })
}
