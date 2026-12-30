import { useState, type JSX } from 'react'
import { shortcutLabel } from '../../lib/platform'
import { cn } from '../../lib/cn'
import { EmptyState } from '../EmptyState'
import { Search } from '../Field'
import { PlusIcon, ServerIcon, TerminalIcon } from '../icons'
import { rowClass } from '../ListRow'
import { Menu, type MenuProps } from '../Menu'
import { GroupList, type GroupListProps } from './GroupList'
import { HostLine, PhaseLine, TryAgainButton, type HostLineProps, type HostPhase } from './HostLine'
import { matchingGroups, matchingSessions } from './matching'
import { SessionList, type DraggedSession, type OpenRowMenu, type SessionListProps } from './SessionList'

export interface SessionsSidebarProps extends Omit<SessionListProps, 'openMenu' | 'onTakeOut'> {
  groups: readonly GroupListProps['groups'][number][]
  onOpenGroup: GroupListProps['onOpen']
  onAddGroup: GroupListProps['onAdd']
  groupMenus: GroupListProps['menus']
  /** Takes a session out of the group its row stood under. */
  onTakeOut: (host: string, group: string, id: string) => void
  takesDragged: GroupListProps['takes']
  onDropIn: GroupListProps['onDropIn']
  /** How this PC's host stands. */
  local: { name: string; phase: HostPhase; onRelist: () => void }
  /** Why the sessions outside Floti could not be read on this PC, and what reads them again. Null once they are. */
  outsideUnread: { reason: string; onRetry: () => void } | null
  /** The other computers, in the order they were added. */
  hosts: readonly HostLineProps[]
  onAddHost: () => void
  onNewSession: () => void
}

/** What the Sessions view of the sidebar lists: the groups, the sessions, and the computers there is something to say of. */
export function SessionsSidebar(props: SessionsSidebarProps): JSX.Element {
  const { groups, onOpenGroup, onAddGroup, groupMenus, local, outsideUnread, hosts, onAddHost, onNewSession, sessions, onTakeOut, takesDragged, onDropIn, onHistory, onDragging, ...rest } = props
  const [query, setQuery] = useState('')
  const [menu, setMenu] = useState<Pick<MenuProps, 'label' | 'at' | 'entries' | 'onSelect'> | null>(null)
  /** The session whose row is dragged. */
  const [dragged, setDragged] = useState<DraggedSession | null>(null)
  const acts = {
    ...rest,
    onDragging: (session: DraggedSession | null) => {
      setDragged(session)
      onDragging(session)
    }
  }
  const isFiltering = query.trim() !== ''
  const [groupsShown, sessionsShown] = [matchingGroups(groups, query), matchingSessions(sessions, query)]
  const openMenu: OpenRowMenu = (event, opened) => {
    event.preventDefault()
    event.stopPropagation()
    setMenu({ ...opened, at: { x: event.clientX, y: event.clientY } })
  }
  const isLive = local.phase.kind === 'live'
  return (
    <>
      <div className="shrink-0 px-2 pb-1.5">
        <Search label="Find group or session" value={query} onChange={setQuery} size="sm" spellCheck={false} />
      </div>
      <nav
        aria-label="Groups and sessions"
        className="min-h-0 flex-1 overflow-y-auto px-2 pb-2"
        onContextMenu={(event) => {
          if (hosts.length > 0) return
          openMenu(event, {
            label: 'Sessions',
            entries: [{ kind: 'item', id: 'add-host', label: 'Add computer', icon: <ServerIcon width={13} height={13} /> }],
            onSelect: onAddHost
          })
        }}
      >
        {(!isFiltering || groupsShown.length > 0) && (
          <GroupList
            groups={groupsShown}
            onOpen={onOpenGroup}
            onAdd={onAddGroup}
            menus={groupMenus}
            openMenu={openMenu}
            acts={acts}
            takes={takesDragged}
            onDropIn={onDropIn}
          />
        )}
        <SessionList
          {...acts}
          onHistory={onHistory}
          onTakeOut={dragged?.group === undefined ? null : () => onTakeOut(dragged.host, dragged.group!, dragged.id)}
          openMenu={openMenu}
          sessions={sessionsShown}
        />
        <PhaseLine phase={local.phase} name={local.name} id="local" onRelist={local.onRelist} />
        {isFiltering && groupsShown.length + sessionsShown.length === 0 && (
          <p className="px-2 py-6 text-center text-secondary text-fg-subtle">No match.</p>
        )}
        {!isFiltering && isLive && outsideUnread === null && sessions.length + groups.length === 0 && (
          <EmptyState
            name="sessions-empty"
            size="list"
            icon={<TerminalIcon width={18} height={18} />}
            title="No sessions yet"
            action={{ label: 'New session', keys: shortcutLabel('N'), onClick: onNewSession, secondary: true }}
          />
        )}
        {hosts.map((host) => (
          <HostLine key={host.id} {...host} />
        ))}
        {hosts.length > 0 && (
          <button type="button" data-add-host onClick={onAddHost} className={cn(rowClass('line'), 'mt-1.5 text-fg-muted hover:text-fg')}>
            <PlusIcon width={14} height={14} />
            Add computer
          </button>
        )}
      </nav>
      {isLive && outsideUnread !== null && (
        <section aria-label="Outside Floti" data-outside-unread className="flex h-9 shrink-0 items-center gap-2 px-4 text-label text-fg-muted">
          <span className="min-w-0 truncate">Outside Floti</span>
          <span className="flex-1 text-warn" title={`Floti could not list the sessions outside it on this PC. ${outsideUnread.reason}`}>
            Unknown
          </span>
          <TryAgainButton onClick={outsideUnread.onRetry} />
        </section>
      )}
      {menu !== null && (
        <Menu {...menu} onDismiss={() => setMenu(null)} />
      )}
    </>
  )
}
