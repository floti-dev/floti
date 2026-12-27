import type { SidebarSession } from './types'

/** The rows that match what was typed: by name, project, computer, role or a child that asks. */
export function matchingSessions(rows: readonly SidebarSession[], query: string): readonly SidebarSession[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean)
  if (words.length === 0) return rows
  return rows.filter(({ name, project, computer, role, asks }) => {
    const text = [name, project, computer, role, ...asks.map(({ child }) => child)].filter(Boolean).join(' ').toLowerCase()
    return words.every((word) => text.includes(word))
  })
}
