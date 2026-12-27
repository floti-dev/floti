import type { JSX, PointerEvent as ReactPointerEvent, ReactNode } from 'react'
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from 'react'
import { isSplit, type PaneEdge, type PaneNode, type PaneRect } from '@floti/core/types'
import { cn } from '../lib/cn'
import { floatAt, type Floating } from '../lib/floating'
import { useOwnWindow } from '../lib/ownWindow'
import {
  dragShares,
  floatingAt,
  floatingBox,
  gridGeometry,
  minExtent,
  movedBox,
  pathKey,
  PANES_MOVED_EVENT,
  sashesOf,
  sizedBox,
  splitAt,
  withShares,
  type Box,
  type SashRef
} from '../lib/paneGeometry'

/** A pane over the others. */
export interface FloatingPane {
  /** Its group's id, which no other pane on screen has. */
  id: number
  at: PaneRect
  /** The web page drawn in it, which it does not cover. */
  page: number | null
}

export interface PaneGridProps {
  /** The arrangement (`PaneLayout.root`). */
  root: PaneNode
  /** The group given the whole area, or null for the arrangement. */
  maximized: number | null
  /** The gutter between panes in pixels - the `paneGap` setting. */
  gap: number
  /** Each pane on screen, drawn by the caller, by its group's id. */
  panes: ReadonlyMap<number, ReactNode>
  /** What each pane is called, by its group's id: a divider is named by the panes it parts. */
  names?: ReadonlyMap<number, string>
  /** A divider was let go, or double-clicked: the split at `path` now shares its room as `sizes`. */
  onResize: (path: readonly number[], sizes: readonly number[]) => void
  /** The panes over the others, the topmost last. */
  floating?: readonly FloatingPane[]
  /** A floating pane was let go: it was moved by what in it is marked `data-float-handle`, or sized by an edge. */
  onFloated?: (id: number, at: PaneRect) => void
  /** A divider or a floating pane was pressed (`true`), or its drag is over however it ended (`false`). */
  onResizing?: (resizing: boolean) => void
}

/** The line between two panes that stand on one plane: the least a gutter is. */
const LINE_PX = 1

/** A divider being dragged: where it started, and everything the drag is bounded by. */
interface Drag {
  sash: SashRef
  /** The pointer's coordinate along the split's axis when it was pressed. */
  from: number
  sizes: readonly number[]
  room: number
  mins: readonly number[]
  /** The shares the pointer has got to, or null for a press that has not moved. */
  moved: number[] | null
}

/** A floating pane being moved, or sized by `edges`. */
interface Lift {
  id: number
  edges: readonly PaneEdge[]
  from: { x: number; y: number }
  start: Box
  /** Where the pointer has got it to, or null for a press that has not moved. */
  now: Box | null
}

/** How far the pointer goes before a press on a header moves it, so that a click and a double click stay that. */
const SLOP_PX = 3
/** How far outside a floating pane its edges can be taken hold of, so no web page may be there. */
const FLOAT_REACH_PX = 8

const HANDLES: readonly { edges: readonly PaneEdge[]; className: string }[] = [
  { edges: ['left'], className: 'inset-y-0 -left-1.5 w-2 cursor-ew-resize' },
  { edges: ['right'], className: 'inset-y-0 -right-1.5 w-2 cursor-ew-resize' },
  { edges: ['top'], className: 'inset-x-0 -top-1.5 h-2 cursor-ns-resize' },
  { edges: ['bottom'], className: 'inset-x-0 -bottom-1.5 h-2 cursor-ns-resize' },
  { edges: ['left', 'top'], className: '-top-1.5 -left-1.5 size-3.5 cursor-nwse-resize' },
  { edges: ['right', 'bottom'], className: '-right-1.5 -bottom-1.5 size-3.5 cursor-nwse-resize' },
  { edges: ['right', 'top'], className: '-top-1.5 -right-1.5 size-3.5 cursor-nesw-resize' },
  { edges: ['left', 'bottom'], className: '-bottom-1.5 -left-1.5 size-3.5 cursor-nesw-resize' }
]

/** Over all that a pane draws over itself or its neighbour, inside the grid. */
const FLOAT_Z = 50

const NONE: readonly FloatingPane[] = []

/** The panes in a part of the tree, in reading order. */
const groupsIn = (node: PaneNode): number[] => (isSplit(node) ? node.children.flatMap(groupsIn) : [node.group])

/** A divider by what stands on each side of it, or undefined while nothing there has a name. */
function dividerName(root: PaneNode, { path, index }: SashRef, names: ReadonlyMap<number, string> = new Map()): string | undefined {
  const sides = [index, index + 1].map((side) => {
    const child = splitAt(root, path)?.children[side]
    return child === undefined ? '' : groupsIn(child).flatMap((id) => names.get(id) ?? []).join(', ')
  })
  return sides.includes('') ? undefined : `Between ${sides.join(' and ')}`
}

/** What a drag sets on the page while it runs; an empty string puts it back. */
function whileDragged({ body }: Document, set: { userSelect?: string; cursor?: string }): void {
  Object.assign(body.style, set)
}

function apply(element: HTMLElement | undefined, box: Box): void {
  if (element === undefined) return
  const { style } = element
  style.left = `${String(box.left)}px`
  style.top = `${String(box.top)}px`
  style.width = `${String(box.width)}px`
  style.height = `${String(box.height)}px`
}

/**
 * The panes, arranged by the tree: every pane absolutely placed in one box,
 * and a divider in each gutter.
 *
 * **Absolutely placed, rather than nested flex boxes, so a pane is never
 * remounted by a split.** In nested boxes, splitting a pane moves it under a
 * new parent element, and React can only do that by unmounting it - every
 * page in it losing its state, every terminal in it re-attached, a web page
 * re-measured from nothing. Here every pane is a child of the same box for its
 * whole life, keyed by its group's id and listed in id order (ids only grow, so
 * a new pane is appended and none is ever moved in the DOM); the tree decides
 * only where each one is drawn.
 *
 * **React never writes a position.** `place` computes every box from the tree
 * and writes it to the DOM - from a layout effect when the tree changes, from
 * a `ResizeObserver` when the window does, and from the pointer while a
 * divider is dragged - and commits the shares once, on release. The two-pane
 * divider this replaced learned that the hard way, three times. Setting state
 * on every `mousemove` was correct and stuttered: with the session history
 * open, a move reconciled 966 rows to produce the same 966 rows, once a frame.
 * Writing the style directly and committing on release measured 47.4ms down to
 * 0.1ms a move and was worse in the hand, because the style was also React's:
 * with a live session in a pane something re-renders constantly, and every
 * render pulled the pane back to the value React held. A property React never
 * renders has no second writer, and that is what a box's position is here.
 *
 * A pane that floats is one more of the same boxes, over the rest, so lifting
 * one draws nothing anew.
 */
export function PaneGrid(props: PaneGridProps): JSX.Element {
  const { root, maximized, gap: apart, panes, names, onResize, floating = NONE, onFloated, onResizing } = props
  // The line has room of its own: a browser's native view paints over
  // whatever is laid across it.
  const gap = Math.max(LINE_PX, apart)
  const boxRef = useRef<HTMLDivElement>(null)
  const paneElements = useRef(new Map<number, HTMLDivElement>())
  const sashElements = useRef(new Map<string, HTMLDivElement>())
  const drag = useRef<Drag | null>(null)
  const lift = useRef<Lift | null>(null)
  const covers = useRef(new Map<number, Floating>())
  const view = useOwnWindow()
  const resizing = useRef(onResizing)
  useLayoutEffect(() => {
    resizing.current = onResizing
  }, [onResizing])

  /** The drag is over, by release or because its divider went: everything it set, put back. */
  const finish = useCallback((): void => {
    if (drag.current === null && lift.current === null) return
    drag.current = null
    lift.current = null
    whileDragged(view.document, { userSelect: '', cursor: '' })
    resizing.current?.(false)
  }, [view])

  /*
   * The tree on screen, by what it is rather than by identity. The layout is
   * re-derived whenever anything it is reconciled against changes - a session
   * starting, the saved copy of the layout coming back from its own write -
   * and each time it is a new object describing the same panes. Keyed on
   * identity, every one of those would re-place every pane and drop a divider
   * out from under the pointer.
   */
  const shape = JSON.stringify(maximized === null ? root : { group: maximized })
  const shown = useMemo(() => JSON.parse(shape) as PaneNode, [shape])
  /** The tree as drawn: `shown`, except mid-drag, when the dragged split's shares are the pointer's. */
  const drawn = useRef(shown)

  // By what they are too, for the same reason.
  const over = JSON.stringify(maximized === null ? floating : [])
  const floats = useMemo(() => JSON.parse(over) as FloatingPane[], [over])

  const ids = useMemo(() => {
    return [...groupsIn(shown), ...floats.map(({ id }) => id)].sort((a, b) => a - b)
  }, [shown, floats])
  const sashes = useMemo(() => sashesOf(shown), [shown])

  const place = useCallback(() => {
    const box = boxRef.current
    if (box === null) return
    const geometry = gridGeometry(drawn.current, box.clientWidth, box.clientHeight, gap)
    for (const [id, rect] of geometry.panes) apply(paneElements.current.get(id), rect)
    for (const [key, rect] of geometry.sashes) apply(sashElements.current.get(key), rect)
    const room = { width: box.clientWidth, height: box.clientHeight }
    const origin = box.getBoundingClientRect()
    floats.forEach(({ id, at, page }, level) => {
      const rect = (lift.current?.id === id ? lift.current.now : null) ?? floatingBox(at, room)
      apply(paneElements.current.get(id), rect)
      const drawnAt = {
        x: origin.left + rect.left - FLOAT_REACH_PX,
        y: origin.top + rect.top - FLOAT_REACH_PX,
        width: rect.width + 2 * FLOAT_REACH_PX,
        height: rect.height + 2 * FLOAT_REACH_PX
      }
      const cover = covers.current.get(id)
      if (cover === undefined) covers.current.set(id, floatAt(drawnAt, { level, page, view }))
      else cover.move(drawnAt, level)
    })
    for (const [id, cover] of covers.current) {
      if (floats.some((each) => each.id === id)) continue
      cover.remove()
      covers.current.delete(id)
    }
    view.dispatchEvent(new view.Event(PANES_MOVED_EVENT))
  }, [gap, floats, view])

  useEffect(() => {
    const drawnOver = covers.current
    return () => {
      for (const cover of drawnOver.values()) cover.remove()
      drawnOver.clear()
    }
  }, [])

  // A tree that changed under a drag keeps the drag while the divider being
  // held is still there, and ends it when it is not.
  useLayoutEffect(() => {
    const held = drag.current
    const split = held === null ? null : splitAt(shown, held.sash.path)
    if (held !== null && split !== null && split.axis === held.sash.axis && split.children.length === held.sizes.length) {
      drawn.current = held.moved === null ? shown : withShares(shown, held.sash.path, held.moved)
    } else {
      // A floating pane is held whatever the tree under it does, while it is there.
      if (held !== null || (lift.current !== null && !ids.includes(lift.current.id))) finish()
      drawn.current = shown
    }
    place()
  }, [shown, ids, place, finish])

  useLayoutEffect(() => {
    const box = boxRef.current
    if (box === null) return undefined
    const observer = new view.ResizeObserver(() => place())
    observer.observe(box)
    return () => observer.disconnect()
  }, [place, view])

  const release = useCallback(() => {
    const divider = drag.current
    const lifted = lift.current
    const box = boxRef.current
    finish()
    // One write for the whole gesture, and none for a press that never moved.
    if (divider !== null && divider.moved !== null) onResize(divider.sash.path, divider.moved)
    if (lifted !== null && lifted.now !== null && box !== null) {
      onFloated?.(lifted.id, floatingAt(lifted.now, { width: box.clientWidth, height: box.clientHeight }))
    }
  }, [finish, onResize, onFloated])

  // Unmounted mid-drag: nothing else would ever say the drag is over.
  useEffect(
    () => () => {
      finish()
    },
    [finish]
  )

  useEffect(() => {
    const onMove = (event: PointerEvent): void => {
      const current = drag.current
      const lifted = lift.current
      if (current === null && lifted === null) return
      // A move with no button held is a release that happened outside the
      // window, where no `mouseup` is delivered. The panes stay where the
      // pointer left them, so that is where they are written down.
      if (event.buttons === 0) {
        release()
        return
      }
      if (lifted !== null) {
        const box = boxRef.current
        const [x, y] = [event.clientX - lifted.from.x, event.clientY - lifted.from.y]
        if (box === null || (lifted.now === null && Math.hypot(x, y) < SLOP_PX)) return
        if (lifted.now === null) {
          // Captured only now: the click of a press that stays is the header's own.
          paneElements.current.get(lifted.id)?.setPointerCapture(event.pointerId)
          whileDragged(view.document, { userSelect: 'none' })
          resizing.current?.(true)
        }
        const room = { width: box.clientWidth, height: box.clientHeight }
        lifted.now = lifted.edges.length === 0 ? movedBox(lifted.start, x, y, room) : sizedBox(lifted.start, lifted.edges, x, y, room)
        place()
        return
      }
      if (current === null) return
      const along = current.sash.axis === 'row' ? event.clientX : event.clientY
      const sizes = dragShares(current.sizes, current.sash.index, along - current.from, current.room, current.mins)
      current.moved = sizes
      drawn.current = withShares(drawn.current, current.sash.path, sizes)
      place()
    }
    view.addEventListener('pointermove', onMove)
    view.addEventListener('pointerup', release)
    view.addEventListener('pointercancel', release)
    return () => {
      view.removeEventListener('pointermove', onMove)
      view.removeEventListener('pointerup', release)
      view.removeEventListener('pointercancel', release)
    }
  }, [place, release, view])

  const startDrag = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>, sash: SashRef) => {
      const box = boxRef.current
      const split = splitAt(drawn.current, sash.path)
      if (box === null || split === null || event.button !== 0) return
      event.preventDefault()
      // Captured, so the moves over a plugin page - a frame in another process -
      // still come here; without it a divider dragged toward one stopped a step
      // in. A browser page is a native view that capture cannot reach, so it is
      // stood down instead, by whoever `onResizing` tells.
      event.currentTarget.setPointerCapture(event.pointerId)
      const geometry = gridGeometry(drawn.current, box.clientWidth, box.clientHeight, gap)
      drag.current = {
        sash,
        from: sash.axis === 'row' ? event.clientX : event.clientY,
        sizes: split.sizes,
        room: geometry.rooms.get(pathKey(sash.path)) ?? 0,
        mins: split.children.map((child) => minExtent(child, sash.axis, gap)),
        moved: null
      }
      // The pointer keeps the divider's cursor over whatever it crosses.
      whileDragged(view.document, { userSelect: 'none', cursor: sash.axis === 'row' ? 'col-resize' : 'row-resize' })
      resizing.current?.(true)
    },
    [gap, view]
  )

  /** A press on a floating pane: on an edge it sizes it, on its handle it moves it, and anywhere else it is the pane's. */
  const startLift = useCallback((event: ReactPointerEvent<HTMLElement>, { id, at }: FloatingPane, edges: readonly PaneEdge[]): void => {
    const box = boxRef.current
    if (box === null || event.button !== 0) return
    if (edges.length === 0) {
      const pressed = event.target as HTMLElement
      if (pressed.closest('[data-float-handle]') === null || pressed.closest('input') !== null) return
    } else {
      event.preventDefault()
      event.stopPropagation()
      whileDragged(view.document, { cursor: view.getComputedStyle(event.currentTarget).cursor })
    }
    const start = floatingBox(at, { width: box.clientWidth, height: box.clientHeight })
    lift.current = { id, edges, from: { x: event.clientX, y: event.clientY }, start, now: null }
  }, [view])

  /** Double-click: the split's room shared evenly, as VS Code's divider does. */
  const even = useCallback(
    (sash: SashRef) => {
      const split = splitAt(drawn.current, sash.path)
      if (split === null) return
      onResize(sash.path, split.children.map(() => 1 / split.children.length))
    },
    [onResize]
  )

  return (
    <div ref={boxRef} data-pane-grid className="absolute inset-0 isolate">
      {ids.map((id) => {
        const level = floats.findIndex((each) => each.id === id)
        const float = floats[level]
        return (
          <div
            key={id}
            data-pane-slot={id}
            ref={(element) => {
              if (element === null) paneElements.current.delete(id)
              else paneElements.current.set(id, element)
            }}
            data-pane-floating={float === undefined ? undefined : ''}
            className="absolute flex min-h-0 min-w-0"
            style={float === undefined ? undefined : { zIndex: FLOAT_Z + level }}
            onPointerDown={float === undefined ? undefined : (event) => startLift(event, float, [])}
          >
            {panes.get(id)}
            {float !== undefined &&
              HANDLES.map(({ edges, className }) => (
                <div
                  key={edges.join()}
                  aria-hidden
                  data-float-edge={edges.join(' ')}
                  onPointerDown={(event) => startLift(event, float, edges)}
                  className={cn('absolute', className)}
                />
              ))}
          </div>
        )
      })}
      {sashes.map((sash) => {
        const upright = sash.axis === 'row'
        return (
          <div
            key={sash.key}
            ref={(element) => {
              if (element === null) sashElements.current.delete(sash.key)
              else sashElements.current.set(sash.key, element)
            }}
            role="separator"
            aria-orientation={upright ? 'vertical' : 'horizontal'}
            aria-label={dividerName(shown, sash, names)}
            title="Drag to resize, double-click to share evenly"
            data-sash={sash.key}
            onPointerDown={(event) => startDrag(event, sash)}
            onDoubleClick={() => even(sash)}
            // The divider is the gutter, with a 3px grip under the pointer, or
            // with no gap the line that parts the panes. Accent on hover, a
            // 9px target either way.
            className={cn(
              "group absolute z-10 flex items-center justify-center before:absolute before:content-['']",
              upright
                ? 'cursor-col-resize before:inset-y-0 before:left-1/2 before:w-[9px] before:-translate-x-1/2'
                : 'cursor-row-resize before:inset-x-0 before:top-1/2 before:h-[9px] before:-translate-y-1/2'
            )}
          >
            <span
              className={cn(
                'shrink-0 transition-colors group-hover:bg-accent joined:bg-border apart:rounded-full',
                upright
                  ? 'joined:h-full joined:w-px apart:h-10 apart:w-[min(3px,var(--floti-gap))]'
                  : 'joined:h-px joined:w-full apart:h-[min(3px,var(--floti-gap))] apart:w-10'
              )}
            />
          </div>
        )
      })}
    </div>
  )
}
