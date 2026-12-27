import { useState, type JSX } from 'react'
import { isProjectPinned, type InstalledBackend, type Project } from '@floti/core/types'
import { baseName } from '../lib/launcher'
import { IconButton } from './IconButton'
import { BackendIcon, DocIcon, FolderIcon, PinIcon, TerminalIcon } from './icons'
import { Menu, type MenuAnchor } from './Menu'

/** What the launcher does with a project besides starting what its pickers say. */
export interface LauncherProjectActions {
  /** The pinned projects, by path. */
  pinned: readonly string[]
  onTogglePin: (path: string) => void
  /** Opens its page. */
  onOpen: (project: Project) => void
  /** Opens its files. */
  onFiles: (project: Project) => void
  /** Starts a session there as the host does by itself, on `backend` where one was picked. */
  onLaunch: (project: Project, backend?: string) => void
}

/** A row's actions take a press without taking the field's keyboard. */
const keepFocus = (event: { preventDefault: () => void }): void => event.preventDefault()

/** At the right of a project's row, while the pointer or the highlight is on it. */
export function ProjectActions({
  project,
  actions,
  backends,
  busy
}: {
  project: Project
  actions: LauncherProjectActions
  /** Its host's installed agent CLIs. */
  backends: readonly InstalledBackend[]
  busy: boolean
}): JSX.Element {
  const [menu, setMenu] = useState<MenuAnchor | null>(null)
  const isPinned = isProjectPinned(actions.pinned, project.path)
  const canChoose = backends.length > 1
  return (
    // What is pressed here is not a press on the row.
    <span className="flex shrink-0 items-center gap-0.5" onClick={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()} onMouseDown={keepFocus}>
      <IconButton
        size="xs"
        tabIndex={-1}
        label={`Start a session in ${project.name}`}
        aria-haspopup={canChoose ? 'menu' : undefined}
        disabled={busy}
        onClick={() => actions.onLaunch(project)}
        onContextMenu={(event) => {
          if (!canChoose) return
          event.preventDefault()
          setMenu({ x: event.clientX, y: event.clientY })
        }}
      >
        <TerminalIcon width={13} height={13} />
      </IconButton>
      <IconButton size="xs" tabIndex={-1} label={`Open ${project.name}`} title="Project page" onClick={() => actions.onOpen(project)}>
        <FolderIcon width={13} height={13} />
      </IconButton>
      <IconButton size="xs" tabIndex={-1} label={`Files of ${project.name}`} title="Files" onClick={() => actions.onFiles(project)}>
        <DocIcon width={13} height={13} />
      </IconButton>
      <PinToggle name={project.name} pinned={isPinned} onToggle={() => actions.onTogglePin(project.path)} />
      {menu !== null && (
        <Menu
          label={`Start a session in ${project.name}`}
          at={menu}
          entries={backends.map(({ id, name }) => ({ kind: 'item', id, label: `Start ${name}`, icon: <BackendIcon backend={id} width={13} height={13} /> }))}
          onSelect={(backend) => actions.onLaunch(project, backend)}
          onDismiss={() => setMenu(null)}
        />
      )}
    </span>
  )
}

function PinToggle({ name, pinned, onToggle }: { name: string; pinned: boolean; onToggle: () => void }): JSX.Element {
  return (
    <IconButton size="xs" tabIndex={-1} label={`${pinned ? 'Unpin' : 'Pin'} ${name}`} aria-pressed={pinned} className={pinned ? 'text-fg' : undefined} onClick={onToggle}>
      <PinIcon width={13} height={13} fill={pinned ? 'currentColor' : 'none'} />
    </IconButton>
  )
}

/** A pinned project whose folder is not there: nothing starts in it, and it can be unpinned. */
export function MissingPin({ path, onTogglePin }: { path: string; onTogglePin: (path: string) => void }): JSX.Element {
  const name = baseName(path)
  return (
    <div data-pin-missing={path} title={path} className="flex h-[38px] items-center gap-2.5 px-2.5 text-fg-subtle" onMouseDown={keepFocus}>
      <FolderIcon width={15} height={15} className="shrink-0" />
      <span className="min-w-0 truncate text-body">{name}</span>
      <span className="flex-1 text-meta">folder gone</span>
      <PinToggle name={name} pinned onToggle={() => onTogglePin(path)} />
    </div>
  )
}
