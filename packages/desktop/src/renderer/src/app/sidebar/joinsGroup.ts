import type { SessionRecord } from '@floti/core/types'
import type { SidebarGroup, SidebarSession } from '@floti/ui'

export interface RowDragged {
  host: string
  kind: SidebarSession['kind']
  /** The session it is of, or undefined for a terminal, another panel, and what runs outside Floti. */
  record: Pick<SessionRecord, 'thread' | 'parentId'> | undefined
}

/**
 * Whether a row of the sidebar can be dropped on a group, which puts its
 * session in it: an agent's session that stands for itself, on the group's own
 * computer while that can be reached. `isIn` says that the group has it.
 */
export const canJoinGroup = ({ host, kind, record }: RowDragged, group: Pick<SidebarGroup, 'host' | 'loose' | 'away'>, isIn: boolean): boolean =>
  kind === 'agent' &&
  record?.thread !== undefined &&
  record.parentId == null &&
  group.host === host &&
  group.loose !== true &&
  !group.away &&
  !isIn
