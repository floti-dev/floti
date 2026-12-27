import { useRef, useState, type JSX } from 'react'
import { Button } from '../Button'
import { IconButton } from '../IconButton'
import { MoreIcon, PlusIcon, SplitIcon } from '../icons'
import { Menu, type MenuAnchor } from '../Menu'
import { PanelMenu } from './PanelMenu'
import { RenameField } from './RenameField'
import type { BesideEntry, BesideKind } from './types'

const BAR = 'flex h-[43px] shrink-0 items-center gap-2.5 border-b border-border px-4 text-fg-muted'

export const countSessions = (count: number): string => `${String(count)} ${count === 1 ? 'session' : 'sessions'}`

export interface GroupBarProps {
  name: string
  sessions: number
  /** What can be added to it. */
  beside: { entries: readonly BesideEntry[]; onOpen: (kind: BesideKind, anchor: HTMLElement) => void }
  onRename: (name: string) => void
  onRemove: () => void
}

/** Over the panels of a group: its name, and what is done with it as a whole. */
export function GroupBar({ name, sessions, beside, onRename, onRemove }: GroupBarProps): JSX.Element {
  const [isRenaming, setIsRenaming] = useState(false)
  const [menu, setMenu] = useState<{ of: 'add' | 'more'; at: MenuAnchor } | null>(null)
  const addRef = useRef<HTMLButtonElement>(null)
  const moreRef = useRef<HTMLButtonElement>(null)
  const open = (of: 'add' | 'more', button: HTMLElement): void =>
    setMenu((was) => (was?.of === of ? null : { of, at: { below: button.getBoundingClientRect() } }))
  return (
    <div role="group" aria-label={`Group ${name}`} data-group-bar className={BAR}>
      <SplitIcon width={14} height={14} className="shrink-0" />
      {isRenaming ? (
        <span className="w-56">
          <RenameField
            what="group"
            initial={name}
            onDone={(next) => {
              setIsRenaming(false)
              if (next != null) onRename(next)
            }}
          />
        </span>
      ) : (
        <h2 title={name} onDoubleClick={() => setIsRenaming(true)} className="min-w-0 truncate text-heading text-fg">
          {name}
        </h2>
      )}
      <span className="min-w-0 flex-1 truncate text-secondary">{countSessions(sessions)}</span>
      <Button
        ref={addRef}
        kind="quiet"
        size="sm"
        icon={<PlusIcon width={13} height={13} />}
        aria-haspopup="menu"
        onClick={(event) => open('add', event.currentTarget)}
      >
        Add panel
      </Button>
      <IconButton ref={moreRef} label="Group menu" size="sm" open={menu?.of === 'more'} aria-haspopup="menu" onClick={(event) => open('more', event.currentTarget)}>
        <MoreIcon width={14} height={14} />
      </IconButton>
      {menu?.of === 'add' && (
        <PanelMenu
          entries={beside.entries}
          at={menu.at}
          anchorRef={addRef}
          onOpen={(kind) => addRef.current !== null && beside.onOpen(kind, addRef.current)}
          onDismiss={() => setMenu(null)}
        />
      )}
      {menu?.of === 'more' && (
        <Menu
          label="Group"
          at={menu.at}
          anchorRef={moreRef}
          entries={[
            { kind: 'item', id: 'rename', label: 'Rename' },
            { kind: 'item', id: 'remove', label: 'Remove group' }
          ]}
          onSelect={(id) => (id === 'rename' ? setIsRenaming(true) : onRemove())}
          onDismiss={() => setMenu(null)}
        />
      )}
    </div>
  )
}

export interface KeepGroupBarProps {
  sessions: number
  /** The name is being asked for. */
  naming: boolean
  onNaming: (naming: boolean) => void
  /** Makes the group. It answers false when it was not made, and the name stays. */
  onKeep: (name: string) => Promise<boolean>
}

/** The longest name a host takes. */
const NAME_MAX = 60

/** Over sessions that were put side by side: keeps them as a group. */
export function KeepGroupBar({ sessions, naming, onNaming, onKeep }: KeepGroupBarProps): JSX.Element {
  const [name, setName] = useState('')
  const [isKeeping, setIsKeeping] = useState(false)
  const leave = (): void => {
    setName('')
    onNaming(false)
  }
  const keep = (): void => {
    if (name.trim() === '' || isKeeping) return
    setIsKeeping(true)
    void onKeep(name.trim()).then((isKept) => {
      setIsKeeping(false)
      if (isKept) leave()
    })
  }
  return (
    <form
      aria-label="New group"
      data-group-bar
      className={BAR}
      onSubmit={(event) => {
        event.preventDefault()
        if (naming) keep()
        else onNaming(true)
      }}
    >
      <SplitIcon width={14} height={14} className="shrink-0" />
      <span className="min-w-0 flex-1 truncate text-secondary">{countSessions(sessions)}</span>
      {naming && (
        <>
          <input
            autoFocus
            aria-label="Group name"
            placeholder="Group name"
            value={name}
            maxLength={NAME_MAX}
            onChange={(event) => setName(event.target.value)}
            onKeyDown={(event) => {
              event.stopPropagation()
              if (event.key === 'Escape') leave()
            }}
            className="field h-7 w-56 min-w-0 rounded-small px-2 text-body text-fg outline-none"
          />
          <Button kind="quiet" size="sm" onClick={leave}>
            Cancel
          </Button>
        </>
      )}
      <Button type="submit" size="sm" kind={naming ? 'main' : 'quiet'} disabled={naming && (name.trim() === '' || isKeeping)}>
        Keep as group
      </Button>
    </form>
  )
}
