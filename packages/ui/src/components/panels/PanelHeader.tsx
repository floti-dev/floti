import { Fragment, useRef, useState, type JSX, type KeyboardEvent, type ReactNode, type RefObject } from 'react'
import type { PaneEdge } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { Facts } from '../Facts'
import { IconButton } from '../IconButton'
import { BackIcon, CaretIcon, CloseIcon, ExternalIcon, ForwardIcon, GripIcon, MaximizeIcon, MinimizeIcon, MoreIcon, PinIcon, SplitIcon, UnmaximizeIcon } from '../icons'
import { Menu, type MenuEntry } from '../Menu'
import { Segmented } from '../Segmented'
import { StateMark } from '../StateMark'
import { PanelIconView } from './PanelIconView'
import { PanelTabs, type PanelTabRow } from './PanelTabs'
import { saidOnce, spokenState, stateWord } from './panelState'
import { RenameField } from './RenameField'
import type { PanelSubject } from './types'
import { isMac } from '../../lib/platform'
import { usePanelDrag, type PanelDragProps, type ScreenPoint } from './usePanelDrag'

/** Where what a panel's action opens hangs from, and how it is closed. */
export interface PanelPopup {
  at: DOMRect
  /** The button it was asked from: the action's own, or in the narrowest panel its menu's. */
  anchorRef: RefObject<HTMLButtonElement | null>
  onDismiss: () => void
}

/** One of a panel's own actions: it does something, or opens a popup. */
export type PanelAction = { id: string; label: string; icon: ReactNode } & ({ onPress: () => void } | { popup: (from: PanelPopup) => ReactNode })

/** The ways a panel can show its one thing: a file as its preview, its source or an editor. */
export interface PanelModes {
  /** What is being chosen. */
  label: string
  options: readonly { id: string; name: string }[]
  chosen: string
  onChoose: (id: string) => void
  /** Why one of them is not offered. */
  title?: string | undefined
}

/** What a panel's Back and Forward do, each absent where there is nowhere to go. */
export interface PanelTrail {
  onBack?: (() => void) | undefined
  onForward?: (() => void) | undefined
}

export interface PanelHeaderProps {
  subject: PanelSubject
  /** Its keyboard is here. */
  focused: boolean
  /** It is the only panel on show, or fills the arrangement: nothing has to say which one has the keyboard. */
  alone?: boolean | undefined
  /** The panel's own actions, before the ones every panel has. */
  actions?: readonly PanelAction[] | undefined
  modes?: PanelModes | undefined
  /** What is before its own actions and draws itself: the microphone of a terminal. */
  talk?: ReactNode | undefined
  /** The arrows before its icon. Absent for a panel whose contents nothing replaces. */
  trail?: PanelTrail | undefined
  /** What only this kind of panel does, behind its three dots, before what every panel does. */
  menu?: { entries: readonly MenuEntry[]; onSelect: (id: string) => void } | undefined
  /** Gives what it shows another name, or its own back for null. Absent, it cannot be renamed. */
  onRename?: ((name: string | null) => void) | undefined
  /** Keeps it from being replaced by the next thing opened. Given only while it would be. */
  onKeep?: (() => void) | undefined
  /** The things it holds, in a row under it from two on. */
  tabs?: PanelTabRow | undefined
  /** Asks what to open beside it; absent, nothing can. */
  onBeside?: (() => void) | undefined
  /** Puts it in the strip along the bottom. Absent while it is the only one standing. */
  onMinimize?: (() => void) | undefined
  /** Puts all the others there. */
  onMinimizeOthers?: (() => void) | undefined
  /** Fills the arrangement with it, or (`zoomed`) gives the others their place back. Absent, there is nothing to fill. */
  onZoom?: (() => void) | undefined
  zoomed?: boolean | undefined
  /** Gives it a window of its own, where it was dragged to, if it was. */
  onFloat?: ((at?: ScreenPoint) => void) | undefined
  onClose: () => void
  /** Moves it toward an edge: an arrow key on its handle. */
  onMove: (edge: PaneEdge) => void
  /** What a drag of it carries (`PANEL_MIME`). */
  carries: string
  onDragging: (dragging: boolean) => void
  /** Hears of one of its tabs being dragged, and not any more (null). */
  onDraggingTab?: ((id: string | null) => void) | undefined
  /** Gives a tab that was let go outside the window one of its own there. */
  onFloatTab?: ((id: string, at: ScreenPoint) => void) | undefined
}

/** The header of a panel in a window of its own, which is that window's title bar. */
export interface PanelWindowHeaderProps extends Pick<PanelHeaderProps, 'subject' | 'actions' | 'modes' | 'menu' | 'onRename' | 'tabs' | 'trail' | 'talk'> {
  /** Puts it back where it was. */
  onReturn: () => void
}

export const PanelWindowHeader = (props: PanelWindowHeaderProps): JSX.Element => <Header {...props} />

export function PanelHeader(props: PanelHeaderProps): JSX.Element {
  const { subject, carries, onDragging, onFloat } = props
  const { drag, ghost } = usePanelDrag(subject, carries, onDragging, onFloat)
  return <Header {...props} drag={drag} ghost={ghost} />
}

type HeaderProps = Pick<PanelHeaderProps, 'subject'> &
  Partial<PanelHeaderProps & PanelWindowHeaderProps> & { drag?: PanelDragProps; ghost?: ReactNode }

type OpenMenu = 'own' | 'more' | 'all' | 'modes'

const RENAME = 'panel:rename'
const MINIMIZE_OTHERS = 'panel:minimize-others'
const ACTION = 'panel:does:'
const MODE = 'panel:shows:'
const BACK = 'panel:back'
const FORWARD = 'panel:forward'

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
 * goes first, then what every panel has goes into one menu, but for Minimize
 * and the cross, and under its least width, as in a window taken in, its own actions too, and
 * the grip and the icon go: the name, the menu and the cross are left.
 */
function Header(props: HeaderProps): JSX.Element {
  const { subject, focused = false, alone = false, actions = [], onKeep, onBeside, onMinimize, onMinimizeOthers, onZoom, zoomed = false, onFloat, onReturn } = props
  const { modes, talk, trail, tabs, menu: own, onRename, onClose, onMove, onDraggingTab, onFloatTab, drag, ghost } = props
  const inWindow = onReturn !== undefined
  const { name, icon, state, owner, facts, details, isPublic = false } = subject
  const [menu, setMenu] = useState<{ of: OpenMenu; at: DOMRect } | null>(null)
  const [isRenaming, setIsRenaming] = useState(false)
  const ownRef = useRef<HTMLButtonElement>(null)
  const moreRef = useRef<HTMLButtonElement>(null)
  const allRef = useRef<HTMLButtonElement>(null)
  const modesRef = useRef<HTMLButtonElement>(null)
  const [popup, setPopup] = useState<{ of: string; at: DOMRect; anchorRef: RefObject<HTMLButtonElement | null> } | null>(null)
  const toggle = (of: OpenMenu, at: DOMRect): void => {
    setPopup(null)
    setMenu((open) => (open?.of === of ? null : { of, at }))
  }

  const spoken = state === undefined ? null : spokenState(state)
  const known = (parts: readonly (string | null)[]): string[] => saidOnce(name, parts.filter((part) => part !== null))
  // A session's header is its name and state. The rest is under the pointer.
  const line = known(details === undefined ? [spoken, owner, ...facts] : [spoken, ...facts])
  const about = details === undefined ? [] : known([owner, ...details])
  const title = about.length === 0 ? name : `${name}\n${about.join(', ')}`
  const does = {
    keep: { label: 'Keep', run: onKeep, icon: <PinIcon width={14} height={14} /> },
    beside: { label: 'Open beside', run: onBeside, icon: <SplitIcon width={14} height={14} /> },
    zoom: {
      label: zoomed ? 'Restore panels' : 'Zoom',
      run: onZoom,
      icon: zoomed ? <UnmaximizeIcon width={14} height={14} /> : <MaximizeIcon width={14} height={14} />
    },
    float: { label: 'Float', run: onFloat && (() => onFloat()), icon: <ExternalIcon width={14} height={14} /> }
  }
  const ownRows: MenuEntry[] = [
    ...(onRename === undefined ? [] : [{ kind: 'item', id: RENAME, label: 'Rename' } as const]),
    ...(own?.entries ?? [])
  ]
  const others: MenuEntry[] = onMinimizeOthers === undefined ? [] : [{ kind: 'item', id: MINIMIZE_OTHERS, label: 'Minimize others', icon: <MinimizeIcon width={14} height={14} /> }]
  const withOwn = (rows: MenuEntry[]): MenuEntry[] => [
    ...rows,
    ...(rows.length > 0 && ownRows.length > 0 ? [{ kind: 'separator', id: 'own' } as const] : []),
    ...ownRows
  ]
  const common: MenuEntry[] = Object.entries(does).flatMap(([id, each]) =>
    each.run === undefined ? [] : [{ kind: 'item', id, label: each.label, icon: each.icon }]
  )
  const more = withOwn([...common, ...others])
  const wide = withOwn(others)

  const modeRows: MenuEntry[] = (modes?.options ?? []).map((each) => ({
    kind: 'item',
    id: MODE + each.id,
    label: each.name,
    checked: each.id === modes?.chosen
  }))
  const trailRows: MenuEntry[] =
    trail === undefined
      ? []
      : [
          { kind: 'item', id: BACK, label: 'Back', disabled: trail.onBack === undefined },
          { kind: 'item', id: FORWARD, label: 'Forward', disabled: trail.onForward === undefined },
          { kind: 'separator', id: 'trail' }
        ]
  const all: MenuEntry[] = [
    ...trailRows,
    ...modeRows,
    ...(modeRows.length > 0 && actions.length > 0 ? [{ kind: 'separator', id: 'modes' } as const] : []),
    ...actions.map(({ id, label, icon }) => ({ kind: 'item', id: ACTION + id, label, icon }) as const),
    ...(more.length > 0 ? [{ kind: 'separator', id: 'actions' } as const] : []),
    ...more
  ]

  /** What is in the narrowest panel's one menu and in no wider one's. */
  const hasOwn = actions.length > 0 || modes !== undefined || trail !== undefined

  const act = (action: PanelAction, anchorRef: PanelPopup['anchorRef']): void => {
    if ('onPress' in action) action.onPress()
    else if (anchorRef.current !== null) {
      const at = anchorRef.current.getBoundingClientRect()
      setPopup((open) => (open?.of === action.id ? null : { of: action.id, at, anchorRef }))
    }
  }
  const choose = (id: string): void => {
    const action = actions.find((each) => ACTION + each.id === id)
    if (action !== undefined) act(action, allRef)
    else if (id.startsWith(MODE)) modes?.onChoose(id.slice(MODE.length))
    else if (id === BACK) trail?.onBack?.()
    else if (id === FORWARD) trail?.onForward?.()
    else if (id === RENAME) setIsRenaming(true)
    else if (id === MINIMIZE_OTHERS) onMinimizeOthers?.()
    else if (id === 'keep' || id === 'beside' || id === 'zoom' || id === 'float') does[id].run?.()
    else own?.onSelect(id)
  }

  const onHandleKey = (event: KeyboardEvent): void => {
    const edge = ARROWS[event.key]
    if (edge === undefined || event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return
    event.preventDefault()
    onMove?.(edge)
  }

  return (
    <header
      data-panel-header
      data-focused={focused || undefined}
      className={cn(
        'group/header @container relative shrink-0 text-fg-muted',
        inWindow ? 'app-drag' : 'rounded-t-card-in border-b border-border',
        focused && 'bg-fill-faint'
      )}
    >
      {focused && !alone && <span aria-hidden data-panel-mark className="absolute top-[13px] left-0 h-[calc(var(--floti-strip)-14px)] w-[3px] rounded-r-mark bg-accent" />}
      <div
        className={cn(
          'flex h-[calc(var(--floti-strip)+12px)] items-center gap-1',
          focused && '[&_button:not(:disabled)]:text-fg',
          // The system draws the window's buttons over it.
          !inWindow ? 'pr-2 pl-2' : isMac() ? 'pr-2 pl-20' : 'pr-36 pl-2'
        )}
      >
        <div {...drag} className={cn('flex min-w-0 flex-1 items-center self-stretch', !inWindow && 'cursor-grab active:cursor-grabbing')}>
          {!inWindow && (<button
            type="button"
            data-panel-grip
            aria-label={`Move ${name}`}
            title="Drag, or press an arrow key, to move"
            onKeyDown={onHandleKey}
            className="hidden h-7 w-5 shrink-0 cursor-grab place-items-center rounded-small text-fg-subtle hover:text-fg active:cursor-grabbing @[190px]:grid"
          >
            <GripIcon width={14} height={14} />
          </button>)}
          {trail !== undefined && (
            <span className="hidden shrink-0 items-center @[190px]:flex">
              <IconButton label="Back" size="sm" disabled={trail.onBack === undefined} onClick={trail.onBack}>
                <BackIcon width={14} height={14} />
              </IconButton>
              <IconButton label="Forward" size="sm" disabled={trail.onForward === undefined} onClick={trail.onForward}>
                <ForwardIcon width={14} height={14} />
              </IconButton>
            </span>
          )}
          <span className={cn('mr-2.5 ml-1.5 hidden shrink-0', inWindow && talk !== undefined ? '@[380px]:block' : '@[190px]:block', focused && 'text-fg')}>
            <PanelIconView icon={icon} />
          </span>
          <div title={details === undefined ? undefined : title} className={cn('min-w-0 @max-[190px]:pl-1.5', details !== undefined && 'flex items-center gap-2.5')}>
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
              <h2 title={title} onDoubleClick={onRename && (() => setIsRenaming(true))} className="truncate text-heading text-fg">
                {name}
              </h2>
            )}
            {(line.length > 0 || state !== undefined || isPublic) && (
              <p className="flex min-w-0 items-center gap-1.5 overflow-hidden text-secondary">
                {state !== undefined && <StateMark state={state} size={11} />}
                {state !== undefined && spoken === null && <span className="sr-only">{stateWord(state)}</span>}
                {isPublic && (
                  <span data-panel-public className="shrink-0 text-warn">
                    Public
                  </span>
                )}
                <Facts facts={line} title={details === undefined ? undefined : title} />
              </p>
            )}
          </div>
        </div>
        {talk}
        {modes !== undefined && (
          <>
            <Segmented
              size="sm"
              label={modes.label}
              title={modes.title}
              options={modes.options}
              chosen={modes.chosen}
              onChoose={modes.onChoose}
              className="mr-1 hidden @[480px]:flex"
            />
            <span className="hidden @[190px]:contents">
              <Button
                ref={modesRef}
                kind="quiet"
                size="sm"
                aria-label={modes.label}
                aria-haspopup="menu"
                aria-expanded={menu?.of === 'modes'}
                title={modes.title}
                className="shrink-0 @[480px]:hidden"
                onClick={(event) => toggle('modes', event.currentTarget.getBoundingClientRect())}
              >
                {modes.options.find(({ id }) => id === modes.chosen)?.name}
                <CaretIcon width={10} height={10} className="rotate-90" />
              </Button>
            </span>
          </>
        )}
        {actions.length > 0 && (
          <span className="hidden @[190px]:contents">
            {actions.map((action) => (
              <ActionButton key={action.id} action={action} isOpen={popup?.of === action.id} onAct={(anchorRef) => act(action, anchorRef)} />
            ))}
          </span>
        )}
        {onKeep !== undefined && (
          <span className="hidden @[380px]:contents">
            <ActionButton action={{ id: 'keep', label: 'Keep', icon: does.keep.icon, onPress: onKeep }} onAct={onKeep} />
          </span>
        )}
        <span className="hidden @[380px]:contents">
          {onBeside !== undefined && (
            <IconButton label={does.beside.label} size="sm" aria-haspopup="dialog" onClick={onBeside}>
              {does.beside.icon}
            </IconButton>
          )}
          {onFloat !== undefined && (
            <IconButton label={does.float.label} size="sm" onClick={() => onFloat()}>
              {does.float.icon}
            </IconButton>
          )}
        </span>
        {onMinimize !== undefined && (
          <IconButton label="Minimize" size="sm" onClick={onMinimize}>
            <MinimizeIcon width={14} height={14} />
          </IconButton>
        )}
        <span className="hidden @[380px]:contents">
          {onZoom !== undefined && (
            <IconButton label={does.zoom.label} size="sm" onClick={onZoom}>
              {does.zoom.icon}
            </IconButton>
          )}
          {wide.length > 0 && (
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
          <span className={cn('@[380px]:hidden', hasOwn ? 'hidden @[190px]:contents' : 'contents')}>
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
        {hasOwn && (
          <span className="contents @[190px]:hidden">
            <IconButton
              ref={allRef}
              label="Panel menu"
              size="sm"
              open={menu?.of === 'all'}
              aria-haspopup="menu"
              onClick={(event) => toggle('all', event.currentTarget.getBoundingClientRect())}
            >
              <MoreIcon width={14} height={14} />
            </IconButton>
          </span>
        )}
        {onClose !== undefined && (
          <IconButton label={`Close ${name}`} title="Close panel" size="sm" onClick={onClose}>
            <CloseIcon width={14} height={14} />
          </IconButton>
        )}
        {inWindow && (
          <Button kind="quiet" size="sm" onClick={onReturn} className="shrink-0 group-has-[[data-talk]]/header:@max-[380px]:hidden">
            Return
          </Button>
        )}
      </div>
      {tabs !== undefined && <PanelTabs {...tabs} onDragging={onDraggingTab} onFloat={onFloatTab} />}
      {menu?.of === 'modes' && modes !== undefined && (
        <Menu label={modes.label} at={{ below: menu.at }} anchorRef={modesRef} entries={modeRows} onSelect={choose} onDismiss={() => setMenu(null)} />
      )}
      {(menu?.of === 'more' || menu?.of === 'own' || menu?.of === 'all') && (
        <Menu
          label="More"
          at={{ below: menu.at }}
          anchorRef={menu.of === 'own' ? ownRef : menu.of === 'all' ? allRef : moreRef}
          entries={menu.of === 'own' ? wide : menu.of === 'all' ? all : more}
          onSelect={choose}
          onDismiss={() => setMenu(null)}
        />
      )}
      {actions.map((action) =>
        'popup' in action && popup?.of === action.id ? (
          <Fragment key={action.id}>{action.popup({ at: popup.at, anchorRef: popup.anchorRef, onDismiss: () => setPopup(null) })}</Fragment>
        ) : null
      )}
      {ghost}
    </header>
  )
}

interface ActionButtonProps {
  action: PanelAction
  /** What it opens is open. */
  isOpen?: boolean | undefined
  onAct: (anchorRef: PanelPopup['anchorRef']) => void
}

/** An action in the header. In a narrow panel only its icon is left. */
function ActionButton({ action, isOpen = false, onAct }: ActionButtonProps): JSX.Element {
  const { label, icon } = action
  const ref = useRef<HTMLButtonElement>(null)
  return (
    <Button
      ref={ref}
      kind="quiet"
      size="sm"
      icon={icon}
      aria-label={label}
      title={label}
      {...('popup' in action && { 'aria-haspopup': 'dialog', 'aria-expanded': isOpen })}
      className={cn('font-medium', isOpen && 'bg-chosen text-fg hover:bg-chosen-hover')}
      onClick={() => onAct(ref)}
    >
      <span className="hidden @[480px]:inline">{label}</span>
    </Button>
  )
}
