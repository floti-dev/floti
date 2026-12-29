import { useRef, useState, type DragEvent, type JSX } from 'react'
import type { PaneEdge } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { isNode } from '../../lib/ownWindow'
import { PANE_MIN_HEIGHT, PANE_MIN_WIDTH } from '../../lib/paneGeometry'
import { SplitIcon } from '../icons'
import type { Landing } from './types'
import { PANEL_MIME } from './usePanelDrag'

/** The part of a panel a drop takes, and its line toward what stays. */
const PREVIEW: Record<Landing, string> = {
  left: 'top-0 right-1/2 bottom-0 left-0 border-r-2',
  right: 'top-0 right-0 bottom-0 left-1/2 border-l-2',
  top: 'top-0 right-0 bottom-1/2 left-0 border-b-2',
  bottom: 'top-1/2 right-0 bottom-0 left-0 border-t-2',
  tab: 'inset-x-0 top-0 border-b-2',
  whole: 'inset-0'
}

const WORDS: Record<'open' | 'move', Record<Landing, string>> = {
  open: { left: 'Open on the left', right: 'Open on the right', top: 'Open above', bottom: 'Open below', tab: 'Add as a tab', whole: 'Open here' },
  move: { left: 'Move to the left', right: 'Move to the right', top: 'Move above', bottom: 'Move below', tab: 'Add as a tab', whole: 'Move here' }
}

/** The edge nearest to (`x`, `y`), as shares of the panel, among those a drop may take; null when it may take none. */
export function nearestEdge(x: number, y: number, allows: (edge: PaneEdge) => boolean): PaneEdge | null {
  const edges: [PaneEdge, number][] = [
    ['left', x],
    ['right', 1 - x],
    ['top', y],
    ['bottom', 1 - y]
  ]
  return edges.filter(([edge]) => allows(edge)).sort((a, b) => a[1] - b[1])[0]?.[0] ?? null
}

export interface DropTargetProps {
  /** Something that can land here is being dragged. Otherwise this takes no pointer at all. */
  active: boolean
  /** Whether it is opened here, or moved from another place in the arrangement. */
  does: 'open' | 'move'
  /** There is nothing here yet, so it takes the whole place and not a side of it. */
  empty?: boolean | undefined
  /** What a drop does in a place that is no panel's, instead of where it lands: its words alone, on one line, cut where they are too long. */
  says?: string | undefined
  /** Whether a drop at an edge would change anything. One the panel is too small to share is refused already. */
  allows?: ((edge: PaneEdge) => boolean) | undefined
  /** On the panel's header it becomes a tab there. */
  joins?: boolean | undefined
  /** Dropped, with what the drag carries. */
  onDrop: (carried: string, at: Landing) => void
}

/** Where a dragged panel or session will land on the panel this covers. */
export function DropTarget({ active, does, empty = false, says, allows = () => true, joins = false, onDrop }: DropTargetProps): JSX.Element {
  const [landing, setLanding] = useState<Landing | null>(null)
  /** Whether it can be shared side by side and one over the other: measured as a drag comes in, not on each move. */
  const fits = useRef({ beside: true, over: true })
  /** How tall the header is that makes a tab of it. */
  const [header, setHeader] = useState(0)
  const carriesPanel = (event: DragEvent): boolean => event.dataTransfer.types.includes(PANEL_MIME)

  const landingAt = (event: DragEvent<HTMLElement>): Landing | null => {
    if (empty) return 'whole'
    const box = event.currentTarget.getBoundingClientRect()
    if (box.width === 0 || box.height === 0) return null
    if (joins && event.clientY - box.top < header) return 'tab'
    return nearestEdge((event.clientX - box.left) / box.width, (event.clientY - box.top) / box.height, (edge) =>
      (edge === 'left' || edge === 'right' ? fits.current.beside : fits.current.over) && allows(edge)
    )
  }

  const shown = active ? landing : null
  return (
    <div
      data-drop-target
      className={cn('absolute inset-0 z-30 overflow-clip rounded-card-in', active ? 'pointer-events-auto' : 'pointer-events-none')}
      onDragEnter={(event) => {
        if (!carriesPanel(event)) return
        const { width, height } = event.currentTarget.getBoundingClientRect()
        fits.current = { beside: width >= 2 * PANE_MIN_WIDTH, over: height >= 2 * PANE_MIN_HEIGHT }
        setHeader(event.currentTarget.parentElement?.querySelector('[data-panel-header]')?.getBoundingClientRect().height ?? 0)
      }}
      onDragOver={(event) => {
        if (!carriesPanel(event)) return
        const next = landingAt(event)
        setLanding(next)
        if (next === null) return
        event.preventDefault()
        event.dataTransfer.dropEffect = 'move'
      }}
      onDragLeave={(event) => {
        const { relatedTarget } = event
        if (!(isNode(relatedTarget) && event.currentTarget.contains(relatedTarget))) setLanding(null)
      }}
      onDrop={(event) => {
        if (!carriesPanel(event)) return
        event.preventDefault()
        // What was drawn is where it lands, rather than what is measured now.
        const carried = event.dataTransfer.getData(PANEL_MIME)
        setLanding(null)
        if (carried !== '' && landing !== null) onDrop(carried, landing)
      }}
    >
      <div role="status">
        {shown !== null && (
          <div
            data-drop-preview={shown}
            className={cn(
              'pointer-events-none absolute flex flex-col items-center justify-center gap-3 overflow-hidden border-accent bg-surface-raised p-3 text-center text-strong text-fg transition-[top,right,bottom,left] duration-100 ease-out motion-reduce:transition-none',
              PREVIEW[shown],
              (shown === 'tab' || says !== undefined) && 'flex-row p-0'
            )}
            style={shown === 'tab' ? { height: header } : undefined}
          >
            {shown !== 'tab' && says === undefined && (
              <SplitIcon width={28} height={28} strokeWidth={1.1} className={cn('shrink-0', (shown === 'top' || shown === 'bottom') && 'rotate-90')} />
            )}
            {says === undefined ? WORDS[does][shown] : <span className="min-w-0 truncate px-2">{says}</span>}
          </div>
        )}
      </div>
    </div>
  )
}
