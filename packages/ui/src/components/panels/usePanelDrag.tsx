import { useState, type DragEvent, type JSX } from 'react'
import { createPortal } from 'react-dom'
import { useOwnWindow, type OwnWindow } from '../../lib/ownWindow'
import { GripIcon } from '../icons'
import { PanelIconView } from './PanelIconView'
import type { PanelSubject } from './types'

/** What a drag of a panel or a session carries: whatever its caller knows it by. */
export const PANEL_MIME = 'application/x-floti-panel'

/** On the screens, in the window's own pixels. */
export interface ScreenPoint {
  x: number
  y: number
}

export interface PanelDragProps {
  draggable: true
  onPointerDown: () => void
  onPointerUp: () => void
  onDragStart: (event: DragEvent<HTMLElement>) => void
}

/**
 * Makes something draggable as a panel: a panel's header, or a session in a
 * list. `ghost` is what follows the pointer, and has to be drawn by the caller
 * while the drag begins.
 */
export function usePanelDrag(
  subject: PanelSubject,
  carries: string,
  onDragging: (dragging: boolean) => void,
  /** It was let go outside the window, at this place on the screens. */
  onOut?: (at: ScreenPoint) => void
): { drag: PanelDragProps; ghost: JSX.Element | null; isDragged: boolean } {
  // Drawn from the press on: the browser takes its picture as the drag starts.
  const view = useOwnWindow()
  const [held, setHeld] = useState(false)
  const [isDragged, setIsDragged] = useState(false)
  const [node, setNode] = useState<HTMLElement | null>(null)
  return {
    drag: {
      draggable: true,
      onPointerDown: () => setHeld(true),
      onPointerUp: () => setHeld(false),
      onDragStart: (event) => {
        event.dataTransfer.setData(PANEL_MIME, carries)
        event.dataTransfer.effectAllowed = 'move'
        if (node !== null) event.dataTransfer.setDragImage(node, 12, 12)
        // Once the browser has the drag: it ends one whose start is covered as it
        // begins, as a tab is by its own panel's places to land. Its end is a
        // task as well, and comes after.
        setTimeout(() => {
          onDragging(true)
          setIsDragged(true)
        }, 0)
        whenDragEnds(view, (out) => {
          setHeld(false)
          setIsDragged(false)
          onDragging(false)
          if (out !== null) onOut?.(out)
        })
      }
    },
    isDragged,
    ghost: held ? createPortal(<PanelGhost subject={subject} nodeRef={setNode} />, view.document.body) : null
  }
}

/**
 * Calls `done` once the drag that has begun is over. Heard on the window: a
 * drop that moves a panel redraws it, and `dragend` reaches nothing from an
 * element that has gone. A press says so too, as a drag takes every other.
 * After the event, so that a drop is read before what it fell on goes. It says
 * where, when that was outside the window and nothing there took it.
 */
function whenDragEnds(view: OwnWindow, done: (out: ScreenPoint | null) => void): void {
  const listening = new AbortController()
  const end = (event: Event): void => {
    listening.abort()
    const out = event.type === 'dragend' ? droppedOutside(view, event as globalThis.DragEvent) : null
    setTimeout(() => done(out), 0)
  }
  for (const type of ['drop', 'dragend', 'pointerdown']) {
    view.addEventListener(type, end, { capture: true, signal: listening.signal })
  }
}

function droppedOutside(view: OwnWindow, { dataTransfer, screenX: x, screenY: y }: globalThis.DragEvent): ScreenPoint | null {
  const { screenX: left, screenY: top, outerWidth, outerHeight } = view
  const isInside = x >= left && x < left + outerWidth && y >= top && y < top + outerHeight
  return isInside || dataTransfer?.dropEffect !== 'none' ? null : { x, y }
}

/** A panel as it follows the pointer: out of sight, for the browser to take its picture. */
function PanelGhost({ subject, nodeRef }: { subject: PanelSubject; nodeRef: (node: HTMLElement | null) => void }): JSX.Element {
  const place = subject.owner ?? (subject.details ?? subject.facts).at(-1)
  return (
    <div
      ref={nodeRef}
      aria-hidden
      data-panel-ghost
      className="popup pointer-events-none fixed -top-[200px] left-0 flex h-11 max-w-[320px] items-center gap-2.5 px-4 text-fg shadow-none"
    >
      <GripIcon width={14} height={14} className="shrink-0 text-fg-muted" />
      <span className="shrink-0">
        <PanelIconView icon={subject.icon} />
      </span>
      <span className="min-w-0 truncate text-strong">{subject.name}</span>
      {place !== undefined && <span className="min-w-0 truncate text-secondary text-fg-muted">{place}</span>}
    </div>
  )
}
