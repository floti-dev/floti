import { useEffect, useRef, useState, type JSX, type ReactNode } from 'react'
import {
  focusedPanel,
  isPanel,
  marksOf,
  paneId,
  panelsOf,
  placePanel,
  tiledPanels,
  type Arrangement,
  type PaneEdge,
  type PanelRef
} from '@floti/core/types'
import {
  Button,
  cn,
  DropTarget,
  EmptyState,
  ExternalIcon,
  FOCUS_RING_ROOM,
  PaneGrid,
  PanelHeader,
  PanelIconView,
  panelName,
  type PanelHeaderProps,
  type PanelSubject,
  type ScreenPoint
} from '@floti/ui'
import { PanelSlot, type PanelBodies } from './panelBody'
import { movedToward } from './panelMoves'

/** What the window draws of one panel. */
export interface PanelView extends Pick<PanelHeaderProps, 'actions' | 'modes' | 'pages' | 'menu' | 'onRename'> {
  subject: PanelSubject
  body: ReactNode
}

export interface PanelAreaProps {
  arrangement: Arrangement
  /** What each panel shows, by its `paneId`: none while the window cannot say yet. */
  views: ReadonlyMap<string, PanelView>
  /** Where what they show is drawn. */
  bodies: PanelBodies
  /** The panels that are drawn in a window of their own, wherever else they have a place. */
  out: ReadonlySet<string>
  /** Brings a panel's own window to the front. */
  onShowWindow: (id: string) => void
  /** Puts a panel back from its own window. */
  onReturn: (id: string) => void
  /** Asks what to open beside the panel in focus. */
  onBeside: () => void
  /** Changes the arrangement. */
  change: (op: (arrangement: Arrangement) => Arrangement) => void
  onFocus: (id: string) => void
  onKeep: (id: string) => void
  onZoom: (id: string) => void
  /** Gives a panel a window of its own, where it was let go if it was dragged out. */
  onFloat: (id: string, at?: ScreenPoint) => void
  onClose: (id: string) => void
  onResize: (path: readonly number[], sizes: readonly number[]) => void
  onResizing: (resizing: boolean) => void
  onDragging: (dragging: boolean) => void
  /** Each panel's body as it comes and goes, by its `paneId`: what a terminal in it is sized by. */
  bodyRef: (id: string, body: HTMLElement | null) => void
  gap: number
  /** A session dragged in from the sidebar has a place here: what puts it beside a panel. */
  onDropIn?: ((carried: string, beside: string, edge: PaneEdge) => void) | undefined
}

/** The panels of an arrangement, each under its header, on a card each. */
export function PanelArea(props: PanelAreaProps): JSX.Element {
  const { arrangement, views, bodies, out, onShowWindow, onReturn, onBeside, change, onFocus, onKeep, onZoom, onFloat, onClose } = props
  const { onResize, onResizing, onDragging, bodyRef, gap, onDropIn } = props
  const [dragged, setDragged] = useState<string | null>(null)
  const area = useRef<HTMLDivElement>(null)
  const { tiled, zoomed } = arrangement
  const focused = focusedPanel(arrangement)
  const focusedId = focused === null ? null : paneId(focused)
  const isAlone = zoomed !== null || tiledPanels(arrangement).length === 1

  // The keyboard follows the focus out of another panel, and is never taken
  // from what is outside them. A terminal takes it by itself.
  useEffect(() => {
    if (focusedId === null) return
    const panel = area.current?.querySelector<HTMLElement>(`[data-panel="${CSS.escape(focusedId)}"]`)
    const active = document.activeElement
    if (panel == null || active === null || panel.contains(active)) return
    if (active === document.body || area.current?.contains(active) === true) panel.focus({ preventScroll: true })
  }, [focusedId])

  const draw = (ref: PanelRef, view: PanelView | undefined): JSX.Element | null => {
    const id = paneId(ref)
    const isFocused = id === focusedId
    const isOut = out.has(id)
    if (view === undefined) return null
    const { subject, body: _body, ...own } = view
    return (
      <section
        // One that takes another's place is drawn anew: nothing of the old one, its terminal least of all, keeps the keyboard.
        key={id}
        data-panel={id}
        data-panel-focused={isFocused || undefined}
        aria-label={panelName(subject)}
        aria-current={isFocused ? 'true' : undefined}
        tabIndex={-1}
        // Before anything in it sees the press, so that none of it has to know there are panels.
        onPointerDownCapture={isFocused ? undefined : () => onFocus(id)}
        className={cn('card relative flex min-h-0 min-w-0 flex-1 flex-col overflow-clip outline-none', FOCUS_RING_ROOM)}
      >
        <PanelHeader
          subject={subject}
          {...own}
          focused={isFocused}
          alone={isAlone}
          onKeep={marksOf(arrangement, id).spot ? () => onKeep(id) : undefined}
          onBeside={() => {
            onFocus(id)
            onBeside()
          }}
          onZoom={isAlone && zoomed === null ? undefined : () => onZoom(id)}
          zoomed={zoomed === id}
          onFloat={isOut ? undefined : (at) => onFloat(id, at)}
          onClose={() => onClose(id)}
          onMove={(edge) => {
            change((current) => movedToward(current, ref, edge))
            // It is drawn anew where it went, and the arrow may be pressed again.
            requestAnimationFrame(() =>
              area.current?.querySelector<HTMLElement>(`[data-panel="${CSS.escape(id)}"] [data-panel-grip]`)?.focus()
            )
          }}
          carries={id}
          onDragging={(dragging) => {
            setDragged(dragging ? id : null)
            onDragging(dragging)
          }}
        />
        <div ref={(element) => bodyRef(id, element)} className={cn('pane-body relative min-h-0 flex-1 overflow-clip', FOCUS_RING_ROOM)}>
          {isOut ? <InOwnWindow subject={subject} onShow={() => onShowWindow(id)} onReturn={() => onReturn(id)} /> : <PanelSlot id={id} bodies={bodies} />}
        </div>
        <DropTarget
          active={dragged === null ? onDropIn !== undefined : dragged !== id}
          does={dragged === null ? 'open' : 'move'}
          onDrop={(carried, at) => {
            if (dragged === null) {
              if (at !== 'whole') onDropIn?.(carried, id, at)
              return
            }
            const moved = panelsOf(arrangement).find((each) => paneId(each) === carried)
            if (moved !== undefined && at !== 'whole') change((current) => placePanel(current, moved, id, at))
          }}
        />
      </section>
    )
  }

  const tiles = tiled.groups.flatMap(({ id, tabs: [ref] }) => (ref !== undefined && isPanel(ref) ? [{ id, ref }] : []))
  const filling = zoomed === null ? undefined : tiles.find(({ ref }) => paneId(ref) === zoomed)
  const drawn = (filling === undefined ? tiles : [filling]).map(({ id, ref }) => ({ id, ref, view: views.get(paneId(ref)) }))

  return (
    <div ref={area} className="absolute inset-0">
      <PaneGrid
        root={tiled.root}
        maximized={filling?.id ?? null}
        gap={gap}
        names={new Map(drawn.flatMap(({ id, view }) => (view === undefined ? [] : [[id, view.subject.name]])))}
        panes={new Map(drawn.map(({ id, ref, view }) => [id, draw(ref, view)]))}
        onResize={onResize}
        onResizing={onResizing}
      />
    </div>
  )
}

export interface InOwnWindowProps {
  subject: PanelSubject
  onShow: () => void
  onReturn: () => void
}

/** What stands in the place of a panel that is in a window of its own. */
export function InOwnWindow({ subject, onShow, onReturn }: InOwnWindowProps): JSX.Element {
  return (
    <EmptyState
      icon={<PanelIconView icon={subject.icon} />}
      title="In its own window"
      actions={
        <>
          <Button kind="plain" icon={<ExternalIcon width={13} height={13} />} onClick={onShow}>
            Show
          </Button>
          <Button kind="plain" onClick={onReturn}>
            Return
          </Button>
        </>
      }
    />
  )
}
