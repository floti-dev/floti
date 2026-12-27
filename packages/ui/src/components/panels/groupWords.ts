import type { MenuEntry } from '../Menu'

/** A session of a group that ended, which can be resumed. */
export interface EndedSession {
  /** The id of its panel in the group. */
  panel: number
  name: string
  backend: string | null
}

/** The longest name a host takes. */
export const GROUP_NAME_MAX = 60

export const countSessions = (count: number): string => `${String(count)} ${count === 1 ? 'session' : 'sessions'}`

export const countPanels = (count: number): string => `${String(count)} ${count === 1 ? 'panel' : 'panels'}`

/** What a group has, in a few words: its sessions, or else its panels, or else those that ended. */
export function groupHolds({ sessions, panels, ended }: { sessions: number; panels: number; ended: number }): string {
  if (sessions > 0) return countSessions(sessions)
  if (panels > 0) return countPanels(panels)
  return ended > 0 ? `${String(ended)} ended` : 'empty'
}

const RESUME = 'resume:'

/** A group's own menu, over its panels and on its row alike. */
export const groupMenu = (ended: readonly EndedSession[]): MenuEntry[] => [
  { kind: 'item', id: 'rename', label: 'Rename' },
  ...(ended.length === 0
    ? []
    : [
        { kind: 'separator', id: 'ended-separator' } as const,
        { kind: 'heading', id: 'ended', label: 'Ended' } as const,
        ...ended.map(({ panel, name }): MenuEntry => ({ kind: 'item', id: `${RESUME}${String(panel)}`, label: `Resume ${name}` }))
      ]),
  { kind: 'separator', id: 'remove-separator' },
  { kind: 'item', id: 'remove', label: 'Remove group' }
]

export interface GroupMenuActs {
  onRename: () => void
  onResume: (panel: number) => void
  onRemove: () => void
}

/** Does what row `item` of `groupMenu` says. */
export function chooseInGroupMenu(item: string, { onRename, onResume, onRemove }: GroupMenuActs): void {
  if (item === 'rename') onRename()
  else if (item === 'remove') onRemove()
  else if (item.startsWith(RESUME)) onResume(Number(item.slice(RESUME.length)))
}
