import { useRef, useState, type JSX, type KeyboardEvent, type ReactNode } from 'react'
import type { PaneEdge } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { IconButton } from '../IconButton'
import { CloseIcon, GripIcon, LayersIcon, MaximizeIcon, MoreIcon, PinIcon, SplitIcon, UnmaximizeIcon } from '../icons'
import { Menu, type MenuEntry } from '../Menu'
import { StateMark } from '../StateMark'
import { PanelIconView } from './PanelIconView'
import { besideRows, PanelMenu } from './PanelMenu'
import { spokenState, stateWord } from './panelState'
import { RenameField } from './RenameField'
import type { BesideEntry, BesideKind, PanelSubject } from './types'
import { usePanelDrag } from './usePanelDrag'

export interface PanelHeaderProps {
  subject: PanelSubject
  /** Its keyboard is here. */
  focused: boolean
  /** It is the only panel on show, or fills the arrangement: nothing has to say which one has the keyboard. */
  alone?: boolean | undefined
  /** The panel's own actions, before the ones every panel has (`PanelAction`). */
  actions?: ReactNode | undefined
  /** What only this kind of panel does, behind its three dots, before what every panel does. */
  menu?: { entries: readonly MenuEntry[]; onSelect: (id: string) => void } | undefined
  /** Gives what it shows another name, or its own back for null. Absent, it cannot be renamed. */
  onRename?: ((name: string | null) => void) | undefined
  /** Keeps it from being replaced by the next thing opened. Given only while it would be. */
  onKeep?: (() => void) | undefined
  /** What can be opened beside it; absent, nothing can. */
  beside?: { entries: readonly BesideEntry[]; onOpen: (kind: BesideKind) => void } | undefined
  /** Fills the arrangement with it, or (`zoomed`) gives the others their place back. Absent, there is nothing to fill. */
  onZoom?: (() => void) | undefined
  zoomed?: boolean | undefined
  /** Lifts it over the others, or (`floating`) puts it back among them. Absent, it cannot float. */
  onFloat?: (() => void) | undefined
  floating?: boolean | undefined
  onClose: () => void
  /** Moves it toward an edge: an arrow key on its handle. */
  onMove: (edge: PaneEdge) => void
  /** What a drag of it carries (`PANEL_MIME`). */
  carries: string
  onDragging: (dragging: boolean) => void
}

type OpenMenu = 'own' | 'beside' | 'more'

const RENAME = 'panel:rename'

const ARROWS: Partial<Record<string, PaneEdge>> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ArrowUp: 'top',
  ArrowDown: 'bottom'
}

/**
 * A panel's header: what it is, whose it is, and what can be done with it.
 *
 * It measures itself and not the window. In a narrow panel an action's label
 * goes first, and then what every panel has goes into one menu, but for the
 * cross.
 */
export function PanelHeader(props: PanelHeaderProps): JSX.Element {
  const { subject, focused, alone = false, actions, onKeep, beside, onZoom, zoomed = false, onFloat, floating = false } = props
  const { menu: own, onRename, onClose, onMove, carries, onDragging } = props
  const { name, icon, state, owner, facts, isPublic = false } = subject
  const { drag, ghost } = usePanelDrag(subject, carries, onDragging)
  const [menu, setMenu] = useState<{ of: OpenMenu; at: DOMRect } | null>(null)
  const [isRenaming, setIsRenaming] = useState(false)
  const ownRef = useRef<HTMLButtonElement>(null)
  const besideRef = useRef<HTMLButtonElement>(null)
  const moreRef = useRef<HTMLButtonElement>(null)
  const toggle = (of: OpenMenu, at: DOMRect): void => setMenu((open) => (open?.of === of ? null : { of, at }))

  const spoken = state === undefined ? null : spokenState(state)
  const line = [spoken, owner, ...facts].filter((part) => part !== null).join(' · ')
  const does = {
    keep: { label: 'Keep', run: onKeep, icon: <PinIcon width={14} height={14} /> },
    zoom: {
      label: zoomed ? 'Restore panels' : 'Zoom',
      run: onZoom,
      icon: zoomed ? <UnmaximizeIcon width={14} height={14} /> : <MaximizeIcon width={14} height={14} />
    },
    float: { label: floating ? 'Stop floating' : 'Float', run: onFloat, icon: <LayersIcon width={14} height={14} /> }
  }
  const ownRows: MenuEntry[] = [
    ...(onRename === undefined ? [] : [{ kind: 'item', id: RENAME, label: 'Rename' } as const]),
    ...(own?.entries ?? [])
  ]
  const common: MenuEntry[] = Object.entries(does).flatMap(([id, each]) =>
    each.run === undefined ? [] : [{ kind: 'item', id, label: each.label, icon: each.icon }]
  )
  const more = [...common, ...(common.length > 0 && ownRows.length > 0 ? [{ kind: 'separator', id: 'own' } as const] : []), ...ownRows]
  if (beside !== undefined) {
    if (more.length > 0) more.push({ kind: 'separator', id: 'rest' })
    more.push({ kind: 'heading', id: 'beside', label: 'Open beside' }, ...besideRows(beside.entries))
  }

  const choose = (id: string): void => {
    if (id === RENAME) setIsRenaming(true)
    else if (id === 'keep' || id === 'zoom' || id === 'float') does[id].run?.()
    else if (beside?.entries.some((entry) => entry.kind === id) === true) beside.onOpen(id as BesideKind)
    else own?.onSelect(id)
  }

  const onHandleKey = (event: KeyboardEvent): void => {
    const edge = ARROWS[event.key]
    if (edge === undefined || event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return
    event.preventDefault()
    onMove(edge)
  }

  return (
    <header
      data-panel-header
      data-focused={focused || undefined}
      className={cn(
        '@container relative shrink-0 border-b border-border text-fg-muted',
        focused && 'bg-fill-faint [&_button:not(:disabled)]:text-fg'
      )}
    >
      {focused && !alone && <span aria-hidden data-panel-mark className="absolute inset-y-[13px] left-0 w-[3px] rounded-r-mark bg-accent" />}
      <div className="flex h-[calc(var(--floti-strip)+12px)] items-center gap-1 pr-2 pl-2">
        <div {...(floating ? { 'data-float-handle': true } : drag)} className="flex min-w-0 flex-1 cursor-grab items-center self-stretch active:cursor-grabbing">
          <button
            type="button"
            data-panel-grip
            aria-label={`Move ${name}`}
            title="Drag, or press an arrow key, to move"
            onKeyDown={onHandleKey}
            className="grid h-7 w-5 shrink-0 cursor-grab place-items-center rounded-small text-fg-subtle hover:text-fg active:cursor-grabbing"
          >
            <GripIcon width={14} height={14} />
          </button>
          <span className={cn('mr-2.5 ml-1.5 shrink-0', focused && 'text-fg')}>
            <PanelIconView icon={icon} />
          </span>
          <div className="min-w-0">
            {isRenaming && onRename !== undefined ? (
              <RenameField
                what="session"
                initial={name}
                onDone={(next) => {
                  setIsRenaming(false)
                  if (next !== undefined) onRename(next)
                }}
              />
            ) : (
              <h2 title={name} onDoubleClick={onRename && (() => setIsRenaming(true))} className="truncate text-heading text-fg">
                {name}
              </h2>
            )}
            {(line !== '' || state !== undefined || isPublic) && (
              <p title={isPublic ? `Public · ${line}` : line} className="flex min-w-0 items-center gap-1.5 overflow-hidden text-secondary">
                {state !== undefined && <StateMark state={state} size={11} />}
                {state !== undefined && spoken === null && <span className="sr-only">{stateWord(state)}</span>}
                {isPublic && (
                  <span data-panel-public className="shrink-0 text-warn">
                    Public
                  </span>
                )}
                <span className="truncate">{line}</span>
              </p>
            )}
          </div>
        </div>
        {actions}
        {onKeep !== undefined && (
          <span className="hidden @[380px]:contents">
            <PanelAction label="Keep" icon={does.keep.icon} onPress={onKeep} />
          </span>
        )}
        <span className="hidden @[380px]:contents">
          {beside !== undefined && (
            <IconButton
              ref={besideRef}
              label="Open beside"
              size="sm"
              open={menu?.of === 'beside'}
              aria-haspopup="menu"
              onClick={(event) => toggle('beside', event.currentTarget.getBoundingClientRect())}
            >
              <SplitIcon width={14} height={14} />
            </IconButton>
          )}
          {onFloat !== undefined && (
            <IconButton label={does.float.label} size="sm" onClick={onFloat}>
              {does.float.icon}
            </IconButton>
          )}
          {onZoom !== undefined && (
            <IconButton label={does.zoom.label} size="sm" onClick={onZoom}>
              {does.zoom.icon}
            </IconButton>
          )}
          {ownRows.length > 0 && (
            <IconButton
              ref={ownRef}
              label="More"
              size="sm"
              open={menu?.of === 'own'}
              aria-haspopup="menu"
              onClick={(event) => toggle('own', event.currentTarget.getBoundingClientRect())}
            >
              <MoreIcon width={14} height={14} />
            </IconButton>
          )}
        </span>
        {more.length > 0 && (
          <span className="contents @[380px]:hidden">
            <IconButton
              ref={moreRef}
              label="More"
              size="sm"
              open={menu?.of === 'more'}
              aria-haspopup="menu"
              onClick={(event) => toggle('more', event.currentTarget.getBoundingClientRect())}
            >
              <MoreIcon width={14} height={14} />
            </IconButton>
          </span>
        )}
        <IconButton label={`Close ${name}`} title="Close panel" size="sm" onClick={onClose}>
          <CloseIcon width={14} height={14} />
        </IconButton>
      </div>
      {menu?.of === 'beside' && beside !== undefined && (
        <PanelMenu entries={beside.entries} at={{ below: menu.at }} anchorRef={besideRef} onOpen={beside.onOpen} onDismiss={() => setMenu(null)} />
      )}
      {(menu?.of === 'more' || menu?.of === 'own') && (
        <Menu
          label="More"
          at={{ below: menu.at }}
          anchorRef={menu.of === 'own' ? ownRef : moreRef}
          entries={menu.of === 'own' ? ownRows : more}
          onSelect={choose}
          onDismiss={() => setMenu(null)}
        />
      )}
      {ghost}
    </header>
  )
}

/** One of a panel's own actions, such as its other view. In a narrow panel only its icon is left. */
export function PanelAction({ label, icon, onPress }: { label: string; icon: ReactNode; onPress: () => void }): JSX.Element {
  return (
    <Button kind="quiet" size="sm" icon={icon} aria-label={label} title={label} className="font-medium" onClick={onPress}>
      <span className="hidden @[480px]:inline">{label}</span>
    </Button>
  )
}
