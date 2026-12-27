import type { JSX } from 'react'
import { cn } from '../../lib/cn'
import { IconButton } from '../IconButton'
import { PlusIcon, SplitIcon } from '../icons'
import { rowClass } from '../ListRow'
import { countPanels, countSessions } from '../panels/GroupBar'
import { SectionLabel } from '../SectionLabel'
import type { SidebarGroup } from './types'

export interface GroupListProps {
  groups: readonly SidebarGroup[]
  onOpen: (host: string, id: string) => void
  /** Makes a group of what is on show; absent while that cannot be one. */
  onAdd?: (() => void) | undefined
}

/** The groups of the sidebar, each on one line. */
export function GroupList({ groups, onOpen, onAdd }: GroupListProps): JSX.Element {
  return (
    <section aria-label="Groups" data-sidebar-groups className="mb-3">
      <SectionLabel
        count={groups.length}
        trailing={
          onAdd !== undefined && (
            <IconButton size="xs" label="New group" onClick={onAdd}>
              <PlusIcon width={13} height={13} />
            </IconButton>
          )
        }
      >
        Groups
      </SectionLabel>
      <ul className="m-0 flex list-none flex-col p-0">
        {groups.map(({ host, id, name, computer, sessions, panels, needsYou, shown, away }) => {
          const word = needsYou ? 'needs you' : panels === undefined ? countSessions(sessions) : countPanels(panels)
          return (
            <li key={`${host} ${id}`}>
              <button
                type="button"
                data-group-row={id}
                title={name}
                aria-current={shown ? 'true' : undefined}
                aria-label={[name, word, computer].filter(Boolean).join(', ')}
                onClick={() => onOpen(host, id)}
                className={cn(rowClass('line', shown), away && 'opacity-50')}
              >
                <SplitIcon aria-hidden width={13} height={13} className="shrink-0 text-fg-muted" />
                <span className="min-w-0 shrink truncate text-fg">{name}</span>
                <span className="min-w-0 flex-1 shrink-[99] truncate text-meta text-fg-subtle">{computer}</span>
                <span className={cn('shrink-0 text-meta tabular-nums', needsYou ? 'text-warn' : 'text-fg-subtle')}>{word}</span>
              </button>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
