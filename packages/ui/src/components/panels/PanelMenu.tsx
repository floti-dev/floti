import type { JSX, RefObject } from 'react'
import { Menu, type MenuAnchor } from '../Menu'
import type { MenuEntry } from '../Menu'
import { PanelIconView } from './PanelIconView'
import type { BesideEntry, BesideKind, PanelIcon } from './types'

const KIND: Record<BesideKind, { label: string; icon: PanelIcon }> = {
  file: { label: 'File', icon: { kind: 'file' } },
  page: { label: 'Web page', icon: { kind: 'page', picture: null } },
  artifact: { label: 'Artifact', icon: { kind: 'artifact' } },
  terminal: { label: 'Terminal', icon: { kind: 'terminal' } },
  session: { label: 'Session', icon: { kind: 'session', backend: null } }
}

/** What can be opened beside a panel, as rows of a menu. A kind is its own id. */
export function besideRows(entries: readonly BesideEntry[]): MenuEntry[] {
  return entries.map(({ kind, unavailable }) => ({
    kind: 'item',
    id: kind,
    label: KIND[kind].label,
    icon: <PanelIconView icon={KIND[kind].icon} size={14} />,
    disabled: unavailable !== undefined,
    title: unavailable
  }))
}

export interface PanelMenuProps {
  /** What its choices do, where that is not only to open beside the panel. */
  label?: string | undefined
  entries: readonly BesideEntry[]
  at: MenuAnchor
  anchorRef?: RefObject<HTMLElement | null> | undefined
  onOpen: (kind: BesideKind) => void
  onDismiss: () => void
}

/** The menu of what can be opened beside a panel. */
export function PanelMenu({ label = 'Open beside', entries, at, anchorRef, onOpen, onDismiss }: PanelMenuProps): JSX.Element {
  return (
    <Menu
      label={label}
      at={at}
      anchorRef={anchorRef}
      entries={[{ kind: 'heading', id: 'beside', label }, ...besideRows(entries)]}
      onSelect={(id) => {
        const entry = entries.find(({ kind }) => kind === id)
        if (entry !== undefined) onOpen(entry.kind)
      }}
      onDismiss={onDismiss}
    />
  )
}
