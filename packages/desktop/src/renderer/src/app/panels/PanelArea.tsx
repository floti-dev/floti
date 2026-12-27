import { useEffect, useRef, useState, type JSX, type ReactNode } from 'react'
import {
  floatPanel,
  focusedPanel,
  isFloating,
  isPanel,
  marksOf,
  paneId,
  panelsOf,
  placePanel,
  standingPanels,
  type Arrangement,
  type PaneEdge,
  type PanelRef
} from '@floti/core/types'
import {
  cn,
  DropTarget,
  FOCUS_RING_ROOM,
  PaneGrid,
  PanelHeader,
  panelName,
  type BesideEntry,
  type BesideKind,
  type PanelHeaderProps,
  type PanelSubject
} from '@floti/ui'
import { createPanelBodies, PanelBody, PanelSlot } from './panelBody'
import { movedToward } from './panelMoves'
import { installPanelWindowCommand } from './panelWindowCommand'

/** What the window draws of one panel. */
export interface PanelView extends Pick<PanelHeaderProps, 'actions' | 'modes' | 'menu' | 'onRename'> {
  subject: PanelSubject
  body: ReactNode
}

export interface PanelAreaProps {
  arrangement: Arrangement
  /** What a panel shows, or null while the window cannot say yet. */
  viewOf: (ref: PanelRef, at: { focused: boolean; alone: boolean }) => PanelView | null
  /** What can be opened beside a panel. */
  besideOf: (ref: PanelRef) => readonly BesideEntry[]
  /** Opens one of those: `anchor` is the button it was asked from. */
  onBeside: (kind: BesideKind, anchor: HTMLElement) => void
  /** Changes the arrangement. */
  change: (op: (arrangement: Arrangement) => Arrangement) => void
  onFocus: (id: string) => void
  onKeep: (id: string) => void
  onZoom: (id: string) => void
  /** Lifts a panel over the others, or sets it back among them. */
  onFloat: (id: string) => void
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
  const { arrangement, viewOf, besideOf, onBeside, change, onFocus, onKeep, onZoom, onFloat, onClose } = props
  const { onResize, onResizing, onDragging, bodyRef, gap, onDropIn } = props
  const [dragged, setDragged] = useState<string | null>(null)
  const area = useRef<HTMLDivElement>(null)
  const [bodies] = useState(createPanelBodies)
  const { tiled, floating, zoomed } = arrangement
  const focused = focusedPanel(arrangement)
  const focusedId = focused === null ? null : paneId(focused)
  const isAlone = zoomed !== null || standingPanels(arrangement).length === 1

  // The keyboard follows the focus out of another panel, and is never taken
  // from what is outside them. A terminal takes it by itself.
  useEffect(() => {
    if (focusedId === null) return
    const panel = area.current?.querySelector<HTMLElement>(`[data-panel="${CSS.escape(focusedId)}"]`)
    const active = document.activeElement
    if (panel == null || active === null || panel.contains(active)) return
    if (active === document.body || area.current?.contains(active) === true) panel.focus({ preventScroll: true })
  }, [focusedId])

  const draw = (ref: PanelRef, view: PanelView | null): JSX.Element | null => {
    const id = paneId(ref)
    const isFocused = id === focusedId
    const floats = isFloating(arrangement, id)
    // Zoomed, it fills the area as a tiled one would.
    const isOver = floats && zoomed === null
    if (view === null) return null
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
        className={cn(
          'relative flex min-h-0 min-w-0 flex-1 flex-col overflow-clip outline-none',
          isOver ? 'rounded-popup border border-border bg-surface shadow-(--floti-shadow)' : 'card',
          // A web page is drawn by the system, square, over any corner.
          isOver && ref.kind === 'browser' && 'rounded-b-none',
          FOCUS_RING_ROOM
        )}
      >
        <PanelHeader
          subject={subject}
          {...own}
          focused={isFocused}
          alone={isAlone}
          onKeep={marksOf(arrangement, id).spot ? () => onKeep(id) : undefined}
          beside={{
            entries: besideOf(ref),
            onOpen: (kind) => {
              const header = area.current?.querySelector(`[data-panel="${CSS.escape(id)}"] [data-panel-header]`)
              const buttons = [...(header?.querySelectorAll<HTMLElement>('[aria-haspopup="menu"]') ?? [])]
              const anchor = buttons.find((button) => button.getClientRects().length > 0)
              if (anchor === undefined) return
              onFocus(id)
              onBeside(kind, anchor)
            }
          }}
          onZoom={isAlone && zoomed === null ? undefined : () => onZoom(id)}
          zoomed={zoomed === id}
          onFloat={floats || tiled.groups.length > 1 ? () => onFloat(id) : undefined}
          floating={floats}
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
          <PanelSlot id={id} bodies={bodies} />
        </div>
        <DropTarget
          // One that floats has no sides to stand on.
          active={!floats && (dragged === null ? onDropIn !== undefined : dragged !== id)}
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
  const all = [...tiles, ...floating]
  const filling = zoomed === null ? undefined : all.find(({ ref }) => paneId(ref) === zoomed)
  const drawn = (filling === undefined ? all : [filling]).map(({ id, ref }) => ({
    id,
    ref,
    view: viewOf(ref, { focused: paneId(ref) === focusedId, alone: isAlone })
  }))
  const bodied = drawn.flatMap(({ ref, view }) => (view === null ? [] : [{ id: paneId(ref), body: view.body }]))
  const kept = JSON.stringify(bodied.map(({ id }) => id))
  useEffect(() => bodies.keep(JSON.parse(kept) as string[]), [bodies, kept])
  useEffect(() => (import.meta.env.DEV ? installPanelWindowCommand(bodies) : undefined), [bodies])

  return (
    <div ref={area} className="absolute inset-0">
      <PaneGrid
        root={tiled.root}
        maximized={filling?.id ?? null}
        gap={gap}
        names={new Map(drawn.flatMap(({ id, view }) => (view === null ? [] : [[id, view.subject.name]])))}
        panes={new Map(drawn.map(({ id, ref, view }) => [id, draw(ref, view)]))}
        floating={floating.map(({ id, ref, at }) => ({ id, at, page: ref.kind === 'browser' ? (ref.page ?? null) : null }))}
        onFloated={(group, at) => {
          const moved = floating.find(({ id }) => id === group)
          if (moved !== undefined) change((current) => (isFloating(current, paneId(moved.ref)) ? floatPanel(current, paneId(moved.ref), at) : current))
        }}
        onResize={onResize}
        onResizing={onResizing}
      />
      {/* Beside the grid, so that a panel drawn anew in another place of it keeps what it shows. */}
      {bodied.map(({ id, body }) => (
        <PanelBody key={id} id={id} bodies={bodies} onPress={id === focusedId ? undefined : () => onFocus(id)}>
          {body}
        </PanelBody>
      ))}
    </div>
  )
}
