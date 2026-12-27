import { useRef, useState, type JSX } from 'react'
import { Button } from '../Button'
import { IconButton } from '../IconButton'
import { MoreIcon, PlusIcon, SplitIcon } from '../icons'
import { Menu, type MenuAnchor } from '../Menu'
import { PanelMenu } from './PanelMenu'
import { RenameField } from './RenameField'
import type { BesideEntry, BesideKind, PanelCapsule } from './types'

const BAR = 'flex h-[43px] shrink-0 items-center gap-2.5 px-4 text-fg-muted joined:border-b joined:border-border'

export const countSessions = (count: number): string => `${String(count)} ${count === 1 ? 'session' : 'sessions'}`

export const countPanels = (count: number): string => `${String(count)} ${count === 1 ? 'panel' : 'panels'}`

export interface GroupBarProps {
  name: string
  sessions: number
  /** How many panels are in it, said in place of its sessions. */
  panels?: number | undefined
  /** The panels set aside, where no session on show has them as its capsules. */
  aside?: { entries: readonly PanelCapsule[]; onOpen: (panel: string) => void } | undefined
  /** What can be added to it. */
  beside: { entries: readonly BesideEntry[]; onOpen: (kind: BesideKind, anchor: HTMLElement) => void }
  /** Absent for the one that has its name from Floti. */
  onRename?: ((name: string) => void) | undefined
  onRemove: () => void
}

/** Over the panels of a group: its name, and what is done with it as a whole. */
export function GroupBar({ name, sessions, panels, aside, beside, onRename, onRemove }: GroupBarProps): JSX.Element {
  const [isRenaming, setIsRenaming] = useState(false)
  const [menu, setMenu] = useState<{ of: 'add' | 'more' | 'aside'; at: MenuAnchor } | null>(null)
  const addRef = useRef<HTMLButtonElement>(null)
  const moreRef = useRef<HTMLButtonElement>(null)
  const asideRef = useRef<HTMLButtonElement>(null)
  const open = (of: 'add' | 'more' | 'aside', button: HTMLElement): void =>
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
              if (next != null) onRename?.(next)
            }}
          />
        </span>
      ) : (
        <h2 title={name} onDoubleClick={onRename && (() => setIsRenaming(true))} className="min-w-0 truncate text-heading text-fg">
          {name}
        </h2>
      )}
      <span className="min-w-0 flex-1 truncate text-secondary">{panels === undefined ? countSessions(sessions) : countPanels(panels)}</span>
      {aside !== undefined && aside.entries.length > 0 && (
        <Button ref={asideRef} kind="quiet" size="sm" aria-haspopup="menu" onClick={(event) => open('aside', event.currentTarget)}>
          {aside.entries.length} more
        </Button>
      )}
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
      {menu?.of === 'aside' && aside !== undefined && (
        <Menu
          label="More panels"
          at={menu.at}
          anchorRef={asideRef}
          entries={aside.entries.map(({ panel, name, isPublic }) => ({
            kind: 'item',
            id: panel,
            label: name,
            ...(isPublic === true && { hint: 'Public', hintTone: 'warn', hintSans: true })
          }))}
          onSelect={aside.onOpen}
          onDismiss={() => setMenu(null)}
        />
      )}
      {menu?.of === 'more' && (
        <Menu
          label="Group"
          at={menu.at}
          anchorRef={moreRef}
          entries={[
            ...(onRename === undefined ? [] : [{ kind: 'item', id: 'rename', label: 'Rename' } as const]),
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
