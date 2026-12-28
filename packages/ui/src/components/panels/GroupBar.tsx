import { useRef, useState, type JSX } from 'react'
import type { PaneRect } from '@floti/core/types'
import { Button } from '../Button'
import { IconButton } from '../IconButton'
import { MoreIcon, PlusIcon } from '../icons'
import { Menu, type MenuAnchor } from '../Menu'
import { GroupIcon } from './GroupIcon'
import { chooseInGroupMenu, GROUP_NAME_MAX, groupHolds, groupMenu, type EndedSession } from './groupWords'
import { RenameField } from './RenameField'

export interface GroupBarProps {
  name: string
  /** Where its panels stand. */
  layout: readonly PaneRect[]
  sessions: number
  /** How many panels are in it, said where it has no session. */
  panels: number
  /** Its sessions that ended, to resume. */
  ended: readonly EndedSession[]
  /** It was just made, so its name is asked for. */
  naming?: boolean | undefined
  /** That is over, whatever the name is: by a key, or by a press elsewhere. */
  onNamed?: ((byKey: boolean) => void) | undefined
  /** Asks what to add to it. */
  onAdd: () => void
  onRename: (name: string) => void
  onResume: (panel: number) => void
  onRemove: () => void
}

/** A group in the title bar: its name, and what is done with it as a whole. */
export function GroupBar({ name, layout, sessions, panels, ended, naming = false, onNamed, onAdd, onRename, onResume, onRemove }: GroupBarProps): JSX.Element {
  const [isRenaming, setIsRenaming] = useState(false)
  const [menu, setMenu] = useState<MenuAnchor | null>(null)
  const moreRef = useRef<HTMLButtonElement>(null)
  const open = (button: HTMLElement): void => setMenu((was) => (was === null ? { below: button.getBoundingClientRect() } : null))
  return (
    <div role="group" aria-label={`Group ${name}`} data-group-bar className="flex min-w-0 flex-1 items-center gap-2 text-fg-muted">
      <GroupIcon layout={layout} />
      {isRenaming || naming ? (
        <span className="w-56">
          <RenameField
            what="group"
            initial={name}
            max={GROUP_NAME_MAX}
            holds={naming}
            onDone={(next, byKey) => {
              setIsRenaming(false)
              if (naming) onNamed?.(byKey)
              if (next != null) onRename(next)
            }}
          />
        </span>
      ) : (
        <h2 title={name} onDoubleClick={() => setIsRenaming(true)} className="app-no-drag min-w-0 truncate text-strong text-fg">
          {name}
        </h2>
      )}
      <span className="min-w-0 flex-1 truncate text-secondary">{groupHolds({ sessions, panels, ended: ended.length })}</span>
      <Button kind="quiet" size="sm" icon={<PlusIcon width={13} height={13} />} aria-haspopup="dialog" onClick={onAdd}>
        Add panel
      </Button>
      <IconButton ref={moreRef} label="Group menu" size="sm" open={menu !== null} aria-haspopup="menu" onClick={(event) => open(event.currentTarget)}>
        <MoreIcon width={14} height={14} />
      </IconButton>
      {menu !== null && (
        <Menu
          label="Group"
          at={menu}
          anchorRef={moreRef}
          entries={groupMenu(ended)}
          onSelect={(id) => chooseInGroupMenu(id, { onRename: () => setIsRenaming(true), onResume, onRemove })}
          onDismiss={() => setMenu(null)}
        />
      )}
    </div>
  )
}
