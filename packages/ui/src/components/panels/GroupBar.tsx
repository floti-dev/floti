import { useEffect, useRef, useState, type JSX } from 'react'
import type { PaneRect } from '@floti/core/types'
import { Button } from '../Button'
import { IconButton } from '../IconButton'
import { MoreIcon, PlusIcon } from '../icons'
import { Menu, type MenuAnchor } from '../Menu'
import { GroupIcon } from './GroupIcon'
import { chooseInGroupMenu, countSessions, GROUP_NAME_MAX, groupHolds, groupMenu, type EndedSession } from './groupWords'
import { PanelMenu } from './PanelMenu'
import { RenameField } from './RenameField'
import type { BesideEntry, BesideKind, PanelCapsule } from './types'


export interface GroupBarProps {
  name: string
  /** Where its panels stand. */
  layout: readonly PaneRect[]
  sessions: number
  /** How many panels are in it, said where it has no session. */
  panels: number
  /** Its sessions that ended, to resume. */
  ended: readonly EndedSession[]
  /** The panels set aside, where no session on show has them as its capsules. */
  aside?: { entries: readonly PanelCapsule[]; onOpen: (panel: string) => void } | undefined
  /** What can be added to it. */
  beside: { entries: readonly BesideEntry[]; onOpen: (kind: BesideKind, anchor: HTMLElement) => void }
  onRename: (name: string) => void
  onResume: (panel: number) => void
  onRemove: () => void
}

/** A group in the title bar: its name, and what is done with it as a whole. */
export function GroupBar({ name, layout, sessions, panels, ended, aside, beside, onRename, onResume, onRemove }: GroupBarProps): JSX.Element {
  const [isRenaming, setIsRenaming] = useState(false)
  const [menu, setMenu] = useState<{ of: 'add' | 'more' | 'aside'; at: MenuAnchor } | null>(null)
  const addRef = useRef<HTMLButtonElement>(null)
  const moreRef = useRef<HTMLButtonElement>(null)
  const asideRef = useRef<HTMLButtonElement>(null)
  const open = (of: 'add' | 'more' | 'aside', button: HTMLElement): void =>
    setMenu((was) => (was?.of === of ? null : { of, at: { below: button.getBoundingClientRect() } }))
  return (
    <div role="group" aria-label={`Group ${name}`} data-group-bar className="flex min-w-0 flex-1 items-center gap-2 text-fg-muted">
      <GroupIcon layout={layout} />
      {isRenaming ? (
        <span className="w-56">
          <RenameField
            what="group"
            initial={name}
            max={GROUP_NAME_MAX}
            onDone={(next) => {
              setIsRenaming(false)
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
          entries={groupMenu(ended)}
          onSelect={(id) => chooseInGroupMenu(id, { onRename: () => setIsRenaming(true), onResume, onRemove })}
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

/** Beside the name of what is on show, while sessions were put side by side there: keeps them as a group. */
export function KeepGroupBar({ sessions, naming, onNaming, onKeep }: KeepGroupBarProps): JSX.Element {
  const [name, setName] = useState('')
  const [isKeeping, setIsKeeping] = useState(false)
  const field = useRef<HTMLInputElement>(null)
  // On the next frame too: a panel that was just opened gives its terminal the keyboard by then.
  useEffect(() => {
    if (!naming) return
    field.current?.focus()
    const frame = requestAnimationFrame(() => field.current?.focus())
    return () => cancelAnimationFrame(frame)
  }, [naming])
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
      className="ml-auto flex shrink-0 items-center gap-2 text-fg-muted"
      onSubmit={(event) => {
        event.preventDefault()
        if (naming) keep()
        else onNaming(true)
      }}
    >
      <span className="hidden shrink-0 text-secondary @[460px]/title:inline">{countSessions(sessions)}</span>
      {naming && (
        <>
          <input
            ref={field}
            aria-label="Group name"
            placeholder="Group name"
            value={name}
            maxLength={GROUP_NAME_MAX}
            onChange={(event) => setName(event.target.value)}
            onKeyDown={(event) => {
              event.stopPropagation()
              if (event.key === 'Escape') leave()
            }}
            className="field h-7 w-44 min-w-0 rounded-small px-2 text-body text-fg outline-none"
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
