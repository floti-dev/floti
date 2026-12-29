import { useState, type JSX } from 'react'
import { cn } from '../../lib/cn'
import { IconButton } from '../IconButton'
import { PlusIcon } from '../icons'
import { rowClass } from '../ListRow'
import type { MenuEntry } from '../Menu'
import { DropTarget } from '../panels/DropTarget'
import { GroupIcon } from '../panels/GroupIcon'
import { chooseInGroupMenu, GROUP_NAME_MAX, groupHolds, groupMenu } from '../panels/groupWords'
import { RenameField } from '../panels/RenameField'
import { SectionLabel } from '../SectionLabel'
import { SessionItem, type OpenRowMenu, type SessionActs } from './SessionList'
import type { SidebarGroup } from './types'

export interface GroupListProps {
  groups: readonly SidebarGroup[]
  onOpen: (host: string, id: string) => void
  /** Makes a group with this name. Absent while no computer can keep one. */
  onAdd?: ((name: string) => void) | undefined
  menus: {
    onRename: (host: string, id: string, name: string) => void
    onResume: (host: string, id: string, panel: number) => void
    onRemove: (host: string, id: string) => void
  }
  openMenu: OpenRowMenu
  /** What the rows of its sessions do. */
  acts: SessionActs
  /** Whether the session whose row is dragged can be put in this group. */
  takes: (host: string, id: string) => boolean
  /** Its row was let go over a group. */
  onDropIn: (host: string, id: string) => void
}

const OPEN: MenuEntry = { kind: 'item', id: 'open', label: 'Open' }

/** The groups of the sidebar, each with its sessions under its name, under a heading that is always there. */
export function GroupList({ groups, onOpen, onAdd, menus, openMenu, acts, takes, onDropIn }: GroupListProps): JSX.Element {
  /** The row whose name is being typed, by its key, or `new` for a group to be. */
  const [naming, setNaming] = useState<string | null>(null)
  return (
    <section aria-label="Groups" data-sidebar-groups className="mb-3">
      <SectionLabel
        count={groups.length}
        trailing={
          <IconButton size="xs" label="New group" disabled={onAdd === undefined} onClick={() => setNaming('new')}>
            <PlusIcon width={13} height={13} />
          </IconButton>
        }
      >
        Groups
      </SectionLabel>
      <ul className="m-0 flex list-none flex-col gap-1.5 p-0">
        {naming === 'new' && (
          <li className={rowClass('line')}>
            <GroupIcon layout={[]} />
            <RenameField
              what="group"
              label="Group name"
              initial=""
              max={GROUP_NAME_MAX}
              onDone={(name) => {
                setNaming(null)
                if (name != null) onAdd?.(name)
              }}
            />
          </li>
        )}
        {groups.map((group) => {
          const { host, id, name, computer, sessions, panels, rows, ended, layout, loose = false, needsYou, shown, away } = group
          const key = `${host} ${id}`
          const holds = groupHolds({ sessions, panels, ended: ended.length })
          const icon = (
            <span className="shrink-0 text-fg-muted">
              <GroupIcon layout={layout} />
            </span>
          )
          return (
            <li key={key} data-group={id} className={cn('relative rounded-small', shown && 'bg-fill-faint')}>
              <div
                onContextMenu={(event) =>
                openMenu(event, {
                  label: name,
                  entries: [OPEN, ...(loose ? [{ kind: 'item', id: 'remove', label: 'Remove group' } as const] : groupMenu(ended))],
                  onSelect: (item) =>
                    item === 'open'
                      ? onOpen(host, id)
                      : chooseInGroupMenu(item, {
                          onRename: () => setNaming(key),
                          onResume: (panel) => menus.onResume(host, id, panel),
                          onRemove: () => menus.onRemove(host, id)
                        })
                })
              }
            >
              {naming === key ? (
                <div className={rowClass('line')}>
                  {icon}
                  <RenameField
                    what="group"
                    initial={name}
                    max={GROUP_NAME_MAX}
                    onDone={(next) => {
                      setNaming(null)
                      if (next != null) menus.onRename(host, id, next)
                    }}
                  />
                </div>
              ) : (
                <button
                  type="button"
                  data-group-row={id}
                  title={name}
                  aria-current={shown ? 'true' : undefined}
                  aria-label={[name, needsYou ? 'needs you' : holds, computer].filter(Boolean).join(', ')}
                  onClick={() => onOpen(host, id)}
                  className={cn(rowClass('line'), away && 'opacity-50')}
                >
                  {icon}
                  <span className={cn('min-w-0 shrink truncate text-fg', shown && 'font-medium')}>{name}</span>
                  <span className="min-w-0 flex-1 shrink-[99] truncate text-meta text-fg-subtle">{computer}</span>
                  {rows.length === 0 && <span className="shrink-0 text-meta text-fg-subtle tabular-nums">{holds}</span>}
                </button>
              )}
              </div>
              {rows.length > 0 && (
                <ul aria-label={`Sessions of ${name}`} className="m-0 flex list-none flex-col p-0">
                  {rows.map((session) => (
                    <SessionItem key={session.id} session={session} group={id} openMenu={openMenu} {...acts} />
                  ))}
                </ul>
              )}
              {takes(host, id) && <DropTarget active does="move" empty says={`Add to ${name}`} onDrop={() => onDropIn(host, id)} />}
            </li>
          )
        })}
        {groups.length === 0 && naming === null && (
          <li className="flex h-line items-center px-2 text-secondary text-fg-subtle">Drag a session beside another</li>
        )}
      </ul>
    </section>
  )
}
