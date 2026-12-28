import type { ServerShare, SessionRecord } from '@floti/core/types'
import { RENAME_ROW, type MenuEntry, type SidebarSession } from '@floti/ui'
import { TERMINAL_MENU } from '../plainTerminals'
import { SESSION_DETAILS, sessionMenu, TAKE_OUT } from '../sessionMenu'

/** What a row's menu has beside its panel's own. */
export type RowAct = 'open' | 'beside' | 'resume' | 'close' | typeof TAKE_OUT

const row = (id: RowAct | typeof RENAME_ROW | typeof SESSION_DETAILS, label: string): MenuEntry => ({ kind: 'item', id, label })

export interface RowFacts {
  kind: SidebarSession['kind']
  /** The session it is of, or undefined for a terminal, another panel, and what runs outside Floti. */
  record: SessionRecord | undefined
  /** The servers of the session, with their links. */
  servers: readonly ServerShare[]
  /** Whether it can stand beside what is on show. */
  canStandBeside: boolean
  /** Whether what ended can be resumed. */
  canResume: boolean
  /** Whether the row stands under a group. */
  inGroup?: boolean | undefined
}

/** What a right-click on a row of the sidebar offers: to open it, and what its panel's menu does. */
export function rowMenu({ kind, record, servers, canStandBeside, canResume, inGroup = false }: RowFacts): MenuEntry[] {
  // One outside Floti has no panel, so a press opens its Details too.
  if (kind === 'agent' && record === undefined) return [row(SESSION_DETAILS, 'Details')]
  const entries = [row('open', 'Open'), ...(canStandBeside ? [row('beside', 'Open beside')] : [])]
  if (record !== undefined) {
    entries.push(row(RENAME_ROW, 'Rename'), ...(inGroup ? [row(TAKE_OUT, 'Take out of group')] : []))
    if (record.status === 'running') return [...entries, ...sessionMenu(record, servers)]
    return [...entries, ...(canResume ? [row('resume', 'Resume')] : []), row(SESSION_DETAILS, 'Details'), row('close', 'Close')]
  }
  if (kind === 'terminal') return [...entries, ...TERMINAL_MENU]
  return kind === 'panel' ? [...entries, row('close', 'Close')] : entries
}
